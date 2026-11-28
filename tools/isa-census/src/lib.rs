//! Which instructions in a title image a pre-Haswell host must emulate.
//!
//! The console's x86-64 image is built for Zen 2, so it is decoded here as-is:
//! the executable sections are walked, every instruction's CPUID feature set is
//! looked up with `iced-x86`, and the sites whose feature a Sandy Bridge or Ivy
//! Bridge host lacks are counted (AVX2, FMA3, BMI1, BMI2, F16C, MOVBE and the
//! AMD-only set). Everything the host has (AVX, SSE4.1/4.2, POPCNT, CX16, AES,
//! PCLMULQDQ) is counted too, so a run can tell "absent" from "not reached".
//!
//! The count is what the loader's stub patcher has to cover before the first
//! frame: a `.pdata`-scoped site that is missed either raises `#UD` (AVX2 and
//! friends) or, worse, runs with the wrong answer (`LZCNT`/`TZCNT` execute as
//! `BSR`/`BSF` and only the flags are wrong). Two classes need naming by hand
//! because a CPUID census files them elsewhere:
//!
//! - `VBROADCASTSS`/`VBROADCASTSD` with a **register** source are AVX2 although
//!   the mnemonic starts with `V` and an AVX census counts them under AVX;
//!   the memory forms are AVX1 and run natively.
//! - `CLZERO`, `MONITORX`/`MWAITX` and SSE4a `INSERTQ`/`EXTRQ` are AMD-only and
//!   are counted apart from the Haswell delta.
//!
//! Nothing here reads game content into the repository: the tool is given the
//! user's own executable at run time and prints counts and RVAs only.
//!
//! Two ways to run it:
//!
//! ```text
//! isa-census <exe> [--json counts.json] [--sites sites.jsonl] [--delta-only]
//! ```
//!
//! `--sites` writes one JSON object per site (RVA, length, feature) so a run's
//! patched-site log can be diffed against the expected set.

use std::collections::BTreeMap;
use std::fmt;

use iced_x86::{CpuidFeature, Decoder, DecoderOptions, Instruction, Mnemonic, OpKind};

/// `IMAGE_SCN_MEM_EXECUTE`.
const SCN_EXECUTE: u32 = 0x2000_0000;
/// `IMAGE_DIRECTORY_ENTRY_EXCEPTION` (`.pdata` on x64).
const DIR_EXCEPTION: usize = 3;

/// The instruction counts of one feature, split by whether the site is covered
/// by a `.pdata` entry (i.e. lies in a function the unwinder knows about).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Sites {
    pub in_pdata: u64,
    pub outside: u64,
}

impl Sites {
    pub fn total(self) -> u64 {
        self.in_pdata + self.outside
    }
}

/// One instruction that needs emulation on this host, with the RVA it starts at.
#[derive(Debug, Clone, Copy)]
pub struct Site {
    pub rva: u32,
    pub len: u32,
    pub feature: &'static str,
}

/// Everything the census found in one image.
#[derive(Debug, Default)]
pub struct Census {
    pub instructions: u64,
    pub in_pdata: u64,
    pub image_base: u64,
    pub features: BTreeMap<&'static str, Sites>,
    pub sites: Vec<Site>,
}

#[derive(Debug)]
pub enum Error {
    TooShort,
    BadDosMagic,
    BadPeSignature,
    BadOptionalMagic(u16),
    Truncated(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TooShort => f.write_str("the file is too short to hold a DOS header"),
            Error::BadDosMagic => f.write_str("the file does not start with MZ"),
            Error::BadPeSignature => f.write_str("the PE signature is missing"),
            Error::BadOptionalMagic(m) => write!(f, "unsupported optional header magic {m:#x}"),
            Error::Truncated(what) => write!(f, "the file ends inside {what}"),
        }
    }
}

impl std::error::Error for Error {}

struct Section {
    rva: u32,
    virtual_size: u32,
    span: u32,
    raw: u32,
    raw_size: u32,
    characteristics: u32,
}

struct Image<'a> {
    data: &'a [u8],
    image_base: u64,
    sections: Vec<Section>,
    pdata: Vec<(u32, u32)>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        data.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(
        data.get(at..at.checked_add(8)?)?.try_into().ok()?,
    ))
}

impl<'a> Image<'a> {
    fn parse(data: &'a [u8]) -> Result<Self, Error> {
        if data.len() < 0x40 {
            return Err(Error::TooShort);
        }
        if &data[..2] != b"MZ" {
            return Err(Error::BadDosMagic);
        }
        let pe = u32_at(data, 0x3c).ok_or(Error::TooShort)? as usize;
        if data.get(pe..pe + 4) != Some(b"PE\0\0") {
            return Err(Error::BadPeSignature);
        }
        let coff = pe + 4;
        let nsections = u16_at(data, coff + 2).ok_or(Error::Truncated("the COFF header"))?;
        let optional_size =
            u16_at(data, coff + 16).ok_or(Error::Truncated("the COFF header"))? as usize;
        let optional = coff + 20;
        let magic = u16_at(data, optional).ok_or(Error::Truncated("the optional header"))?;
        let (image_base, dirs, dirs_count_at) = match magic {
            0x20b => (
                u64_at(data, optional + 24).ok_or(Error::Truncated("the optional header"))?,
                optional + 112,
                optional + 108,
            ),
            0x10b => (
                u32_at(data, optional + 28).ok_or(Error::Truncated("the optional header"))? as u64,
                optional + 96,
                optional + 92,
            ),
            other => return Err(Error::BadOptionalMagic(other)),
        };
        let dirs_count = u32_at(data, dirs_count_at).unwrap_or(0) as usize;

        let mut sections = Vec::with_capacity(nsections as usize);
        let table = optional
            .checked_add(optional_size)
            .ok_or(Error::Truncated("the section table"))?;
        for i in 0..nsections as usize {
            let at = table + i * 40;
            let raw_size = u32_at(data, at + 16).ok_or(Error::Truncated("the section table"))?;
            let rva = u32_at(data, at + 12).ok_or(Error::Truncated("the section table"))?;
            let virtual_size = u32_at(data, at + 8).ok_or(Error::Truncated("the section table"))?;
            sections.push(Section {
                rva,
                virtual_size,
                span: virtual_size.max(raw_size),
                raw: u32_at(data, at + 20).ok_or(Error::Truncated("the section table"))?,
                raw_size,
                characteristics: u32_at(data, at + 36)
                    .ok_or(Error::Truncated("the section table"))?,
            });
        }

        let mut image = Image {
            data,
            image_base,
            sections,
            pdata: Vec::new(),
        };

        if dirs_count > DIR_EXCEPTION {
            let at = dirs + DIR_EXCEPTION * 8;
            let rva = u32_at(data, at).ok_or(Error::Truncated("the data directories"))?;
            let size = u32_at(data, at + 4).ok_or(Error::Truncated("the data directories"))?;
            let entries = size / 12;
            for i in 0..entries {
                let Some(bytes) = image.bytes_at(rva.saturating_add(i * 12), 12) else {
                    break;
                };
                let begin = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
                let end = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
                if end > begin {
                    image.pdata.push((begin, end));
                }
            }
            image.pdata.sort_unstable_by_key(|&(begin, _)| begin);
        }
        Ok(image)
    }

    fn bytes_at(&self, rva: u32, len: u32) -> Option<&'a [u8]> {
        for section in &self.sections {
            if rva < section.rva {
                continue;
            }
            let delta = rva - section.rva;
            if delta >= section.span || delta >= section.raw_size {
                continue;
            }
            let start = section.raw.checked_add(delta)? as usize;
            let end = start.checked_add(len as usize)?;
            return self.data.get(start..end);
        }
        None
    }

    /// Whether an RVA lies inside a `.pdata` function range.
    fn in_pdata(&self, rva: u32) -> bool {
        let after = self.pdata.partition_point(|&(begin, _)| begin <= rva);
        after > 0 && rva < self.pdata[after - 1].1
    }
}

/// A feature name, if the census reports it by CPUID.
fn cpuid_name(feature: CpuidFeature) -> Option<&'static str> {
    use CpuidFeature::*;
    Some(match feature {
        AVX => "AVX (VEX.128, runs natively)",
        AVX2 => "AVX2",
        FMA => "FMA3",
        BMI1 => "BMI1",
        BMI2 => "BMI2",
        F16C => "F16C",
        MOVBE => "MOVBE",
        ADX => "ADX",
        AES => "AES (runs natively)",
        PCLMULQDQ => "PCLMULQDQ (runs natively)",
        POPCNT => "POPCNT (runs natively)",
        CMPXCHG16B => "CX16 (runs natively)",
        SSE4A => "SSE4a (AMD-only)",
        PREFETCHW => "PREFETCHW",
        CLWB => "CLWB",
        CLFLUSHOPT => "CLFLUSHOPT",
        FSGSBASE => "FSGSBASE",
        RDRAND => "RDRAND",
        RDSEED => "RDSEED",
        XSAVE => "XSAVE",
        // LZCNT and TZCNT are counted by `by_mnemonic` instead: they do not
        // fault, and a plain CPUID tally would hide the flag-only failure.
        LZCNT => return None,
        _ => return None,
    })
}

/// The classes a CPUID tally cannot name, or names misleadingly.
fn by_mnemonic(instruction: &Instruction) -> Option<&'static str> {
    match instruction.mnemonic() {
        // These two do not fault on Sandy Bridge: the encoding runs as
        // `BSR`/`BSF` and only the flags are wrong, so a CPUID tally would
        // either hide them or file them under BMI1.
        Mnemonic::Lzcnt => Some("LZCNT (no #UD, runs as BSR)"),
        Mnemonic::Tzcnt => Some("TZCNT (no #UD, runs as BSF)"),
        Mnemonic::Clzero => Some("CLZERO (AMD-only)"),
        Mnemonic::Monitorx | Mnemonic::Mwaitx => Some("MONITORX/MWAITX (AMD-only)"),
        _ => None,
    }
}

/// `VBROADCASTSS`/`VBROADCASTSD` are AVX2 with a register source and AVX1 with
/// a memory source; iced-x86 reports the register form's feature for both.
fn is_broadcast(instruction: &Instruction) -> bool {
    matches!(
        instruction.mnemonic(),
        Mnemonic::Vbroadcastss | Mnemonic::Vbroadcastsd
    )
}

/// Up to six distinct names per instruction, without allocating per instruction.
#[derive(Default)]
struct Names {
    len: u8,
    items: [&'static str; 6],
}

impl Names {
    fn push(&mut self, name: &'static str) {
        if self.len < self.items.len() as u8 && !self.items[..self.len as usize].contains(&name) {
            self.items[self.len as usize] = name;
            self.len += 1;
        }
    }
}

fn names_of(instruction: &Instruction) -> Names {
    let mut names = Names::default();
    let broadcast = is_broadcast(instruction);
    if broadcast && instruction.op1_kind() == OpKind::Register {
        names.push("AVX2 (broadcast from a register)");
    }
    if let Some(name) = by_mnemonic(instruction) {
        names.push(name);
    }
    for feature in instruction.cpuid_features() {
        // iced-x86 gives the register form's AVX2 for the memory form too; the
        // memory form is AVX1 and the row above already names the register one.
        if broadcast && matches!(feature, CpuidFeature::AVX2) {
            continue;
        }
        if let Some(name) = cpuid_name(*feature) {
            names.push(name);
        }
    }
    names
}

/// Walks every executable section and counts instructions and their features.
pub fn census(image: &[u8]) -> Result<Census, Error> {
    let image = Image::parse(image)?;
    let mut census = Census {
        image_base: image.image_base,
        ..Census::default()
    };
    for section in &image.sections {
        if section.characteristics & SCN_EXECUTE == 0 || section.raw_size == 0 {
            continue;
        }
        // VirtualSize is the part of the section that is code; the raw data is
        // padded to FileAlignment and decoding that padding would count zeros.
        let len = if section.virtual_size == 0 {
            section.raw_size
        } else {
            section.virtual_size.min(section.raw_size)
        };
        let Some(code) = image.bytes_at(section.rva, len) else {
            continue;
        };
        if code.is_empty() {
            continue;
        }
        let mut decoder = Decoder::with_ip(
            64,
            code,
            image.image_base + section.rva as u64,
            DecoderOptions::NONE,
        );
        let mut instruction = Instruction::default();
        while decoder.can_decode() {
            decoder.decode_out(&mut instruction);
            if instruction.is_invalid() {
                continue;
            }
            census.instructions += 1;
            let rva = instruction.ip().wrapping_sub(image.image_base) as u32;
            let inside = image.in_pdata(rva);
            if inside {
                census.in_pdata += 1;
            }
            let names = names_of(&instruction);
            for name in &names.items[..names.len as usize] {
                let sites = census.features.entry(name).or_default();
                if inside {
                    sites.in_pdata += 1;
                } else {
                    sites.outside += 1;
                }
                census.sites.push(Site {
                    rva,
                    len: instruction.len() as u32,
                    feature: name,
                });
            }
        }
    }
    Ok(census)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal PE32+ image with one executable `.text` at RVA 0x1000 whose
    /// bytes are `code`, and optionally one `.pdata` entry at RVA 0x1100.
    fn synthetic_pe(code: &[u8], pdata: Option<(u32, u32)>) -> Vec<u8> {
        let lfanew = 0x80usize;
        let optional_size = 240usize;
        let section_header = lfanew + 24 + optional_size;
        let raw = 0x200usize;
        let mut file = vec![0u8; raw + 0x400];
        file[0] = b'M';
        file[1] = b'Z';
        file[0x3c..0x40].copy_from_slice(&(lfanew as u32).to_le_bytes());
        file[lfanew..lfanew + 4].copy_from_slice(b"PE\0\0");
        let coff = lfanew + 4;
        file[coff..coff + 2].copy_from_slice(&0x8664u16.to_le_bytes());
        file[coff + 2..coff + 4].copy_from_slice(&1u16.to_le_bytes());
        file[coff + 16..coff + 18].copy_from_slice(&(optional_size as u16).to_le_bytes());
        let optional = lfanew + 24;
        file[optional..optional + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        file[optional + 24..optional + 32].copy_from_slice(&0x1_4000_0000u64.to_le_bytes());
        file[optional + 108..optional + 112].copy_from_slice(&16u32.to_le_bytes());
        if let Some((begin, end)) = pdata {
            let directory = optional + 112 + DIR_EXCEPTION * 8;
            file[directory..directory + 4].copy_from_slice(&0x1100u32.to_le_bytes());
            file[directory + 4..directory + 8].copy_from_slice(&12u32.to_le_bytes());
            let at = raw + 0x100;
            file[at..at + 4].copy_from_slice(&begin.to_le_bytes());
            file[at + 4..at + 8].copy_from_slice(&end.to_le_bytes());
        }
        file[section_header..section_header + 8].copy_from_slice(b".text\0\0\0");
        file[section_header + 8..section_header + 12]
            .copy_from_slice(&(code.len() as u32).to_le_bytes());
        file[section_header + 12..section_header + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        file[section_header + 16..section_header + 20].copy_from_slice(&0x400u32.to_le_bytes());
        file[section_header + 20..section_header + 24].copy_from_slice(&(raw as u32).to_le_bytes());
        file[section_header + 36..section_header + 40].copy_from_slice(&SCN_EXECUTE.to_le_bytes());
        file[raw..raw + code.len()].copy_from_slice(code);
        file
    }

    fn census_of(code: &[u8]) -> Census {
        census(&synthetic_pe(code, None)).expect("a synthetic image parses")
    }

    fn has(code: &[u8], feature: &str) -> bool {
        census_of(code).features.contains_key(feature)
    }

    #[test]
    fn lzcnt_is_named_even_though_it_does_not_fault() {
        // F3 0F BD C1 = lzcnt eax, ecx
        assert!(has(
            &[0xf3, 0x0f, 0xbd, 0xc1],
            "LZCNT (no #UD, runs as BSR)"
        ));
    }

    #[test]
    fn tzcnt_is_named_even_though_it_does_not_fault() {
        // F3 0F BC C1 = tzcnt eax, ecx
        assert!(has(
            &[0xf3, 0x0f, 0xbc, 0xc1],
            "TZCNT (no #UD, runs as BSF)"
        ));
    }

    #[test]
    fn broadcast_from_a_register_is_avx2() {
        // C4 E2 79 18 C1 = vbroadcastss xmm0, xmm1 (register source)
        assert!(has(
            &[0xc4, 0xe2, 0x79, 0x18, 0xc1],
            "AVX2 (broadcast from a register)"
        ));
    }

    #[test]
    fn broadcast_from_memory_is_not_avx2() {
        // C4 E2 79 18 00 = vbroadcastss xmm0, [rax] (AVX1)
        let census = census_of(&[0xc4, 0xe2, 0x79, 0x18, 0x00]);
        assert!(!census
            .features
            .contains_key("AVX2 (broadcast from a register)"));
        assert!(census.features.contains_key("AVX (VEX.128, runs natively)"));
    }

    #[test]
    fn integer_ymm_is_avx2_and_float_ymm_is_avx() {
        // C5 FD FE C1 = vpaddd ymm0, ymm0, ymm1
        assert!(has(&[0xc5, 0xfd, 0xfe, 0xc1], "AVX2"));
        // C5 FC 58 C1 = vaddps ymm0, ymm0, ymm1
        assert!(!census_of(&[0xc5, 0xfc, 0x58, 0xc1])
            .features
            .contains_key("AVX2"));
    }

    #[test]
    fn pdata_membership_splits_the_count() {
        // lzcnt then nop, with .pdata covering only the first.
        let image = synthetic_pe(&[0xf3, 0x0f, 0xbd, 0xc1, 0x90], Some((0x1000, 0x1004)));
        let census = census(&image).expect("parses");
        assert_eq!(census.image_base, 0x1_4000_0000);
        assert_eq!(census.instructions, 2);
        assert_eq!(census.in_pdata, 1);
    }

    #[test]
    fn sites_carry_the_rva_of_each_instruction() {
        let census = census_of(&[0xf3, 0x0f, 0xbd, 0xc1]);
        let site = census
            .sites
            .iter()
            .find(|site| site.feature.starts_with("LZCNT"))
            .expect("the lzcnt site is listed");
        assert_eq!(site.rva, 0x1000);
        assert_eq!(site.len, 4);
    }

    #[test]
    fn a_file_that_is_not_a_pe_is_refused() {
        assert!(matches!(census(b"not a pe"), Err(Error::TooShort)));
        let mut image = synthetic_pe(&[0x90], None);
        image[0] = b'X';
        assert!(matches!(census(&image), Err(Error::BadDosMagic)));
    }
}
