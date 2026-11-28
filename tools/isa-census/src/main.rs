//! `isa-census <exe> [--json counts.json] [--sites sites.jsonl] [--delta-only]`
//!
//! Prints the CPUID-feature census of a title image, with the sites that a
//! Sandy Bridge / Ivy Bridge host must emulate marked. `--sites` writes one
//! JSON object per site so a run's patched-site log can be diffed against it.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

use isa_census::{census, Census};

/// Features this host lacks; the rest of the table is what it runs natively.
const DELTA: &[&str] = &[
    "AVX2",
    "AVX2 (broadcast from a register)",
    "FMA3",
    "BMI1",
    "BMI2",
    "F16C",
    "MOVBE",
    "LZCNT (no #UD, runs as BSR)",
    "TZCNT (no #UD, runs as BSF)",
    "CLZERO (AMD-only)",
    "MONITORX/MWAITX (AMD-only)",
    "ADX",
    "CLWB",
    "CLFLUSHOPT",
    "FSGSBASE",
    "RDRAND",
    "RDSEED",
    "PREFETCHW",
];

fn is_delta(name: &str) -> bool {
    DELTA.contains(&name)
}

fn rank(name: &str) -> usize {
    match name {
        "AVX2" => 0,
        "FMA3" => 1,
        "BMI1" => 2,
        "BMI2" => 3,
        "F16C" => 4,
        "MOVBE" => 5,
        "AVX2 (broadcast from a register)" => 6,
        "LZCNT (no #UD, runs as BSR)" => 7,
        "TZCNT (no #UD, runs as BSF)" => 8,
        "CLZERO (AMD-only)" => 9,
        "MONITORX/MWAITX (AMD-only)" => 10,
        _ if name.starts_with("AVX ") => 90,
        _ => 50,
    }
}

fn usage() -> &'static str {
    "usage: isa-census <exe> [--json <file>] [--sites <file>] [--delta-only]\n\
     \n\
     <exe> is the user's own title image. Only counts and RVAs are printed.\n\
     --json        write the counts as JSON\n\
     --sites       write one JSON object per site (RVA, length, feature)\n\
     --delta-only  hide the features this host has"
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("isa-census: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut image: Option<PathBuf> = None;
    let mut json: Option<PathBuf> = None;
    let mut sites: Option<PathBuf> = None;
    let mut delta_only = false;

    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "-h" | "--help" => {
                println!("{}", usage());
                return Ok(());
            }
            "--json" => json = Some(args.next().ok_or("--json needs a path")?.into()),
            "--sites" => sites = Some(args.next().ok_or("--sites needs a path")?.into()),
            "--delta-only" => delta_only = true,
            other if other.starts_with('-') => return Err(format!("unknown option {other}")),
            path => image = Some(path.into()),
        }
    }
    let image = image.ok_or_else(|| format!("no image given\n{}", usage()))?;

    let data = std::fs::read(&image).map_err(|error| format!("{}: {error}", image.display()))?;
    let counts = census(&data).map_err(|error| format!("{}: {error}", image.display()))?;

    print_report(&image, &counts, delta_only);

    if let Some(path) = json {
        std::fs::write(&path, counts_json(&counts))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    if let Some(path) = sites {
        std::fs::write(&path, sites_jsonl(&counts))
            .map_err(|error| format!("{}: {error}", path.display()))?;
    }
    Ok(())
}

fn print_report(image: &std::path::Path, counts: &Census, delta_only: bool) {
    println!("{}", image.display());
    println!(
        "  {} instructions, {} inside .pdata, image base {:#x}",
        counts.instructions, counts.in_pdata, counts.image_base
    );

    let mut names: Vec<&str> = counts.features.keys().copied().collect();
    names.sort_by_key(|name| (rank(name), *name));

    let mut delta_sites = 0u64;
    let mut delta_in_pdata = 0u64;
    for &name in &names {
        let sites = counts.features[name];
        if is_delta(name) {
            delta_sites += sites.total();
            delta_in_pdata += sites.in_pdata;
        }
    }

    println!();
    println!(
        "{:<44} {:>10} {:>10} {:>10}",
        "feature", "in .pdata", "outside", "total"
    );
    for &name in &names {
        if delta_only && !is_delta(name) {
            continue;
        }
        let sites = counts.features[name];
        let mark = if is_delta(name) { "*" } else { " " };
        println!(
            "{mark}{:<43} {:>10} {:>10} {:>10}",
            name,
            sites.in_pdata,
            sites.outside,
            sites.total()
        );
    }
    println!();
    println!(
        "* needs emulation on Sandy Bridge / Ivy Bridge: {} sites ({} in .pdata)",
        delta_sites, delta_in_pdata
    );
    println!("  rows can overlap: one instruction may need more than one feature");
    println!(
        "  the loader's patcher should reach the same {delta_sites} sites before the first frame"
    );
}

fn counts_json(counts: &Census) -> String {
    let mut out = String::with_capacity(1024);
    out.push_str("{\n");
    let _ = writeln!(out, "  \"instructions\": {},", counts.instructions);
    let _ = writeln!(out, "  \"in_pdata\": {},", counts.in_pdata);
    let _ = writeln!(out, "  \"image_base\": {},", counts.image_base);
    out.push_str("  \"features\": {\n");
    let mut first = true;
    let mut names: Vec<&str> = counts.features.keys().copied().collect();
    names.sort_by_key(|name| (rank(name), *name));
    for name in names {
        let sites = counts.features[name];
        if !first {
            out.push_str(",\n");
        }
        first = false;
        let _ = write!(
            out,
            "    \"{}\": {{ \"in_pdata\": {}, \"outside\": {}, \"delta\": {} }}",
            name,
            sites.in_pdata,
            sites.outside,
            is_delta(name)
        );
    }
    out.push_str("\n  }\n}\n");
    out
}

fn sites_jsonl(counts: &Census) -> String {
    let mut out = String::with_capacity(counts.sites.len() * 48);
    for site in &counts.sites {
        let _ = writeln!(
            out,
            "{{\"rva\":{}, \"len\":{}, \"feature\":\"{}\"}}",
            site.rva, site.len, site.feature
        );
    }
    out
}
