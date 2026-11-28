// Bridge exposing AOT AVX1/SSE4.2/x86-64 JIT patching and VEH fallback for
// BMI1, BMI2, LZCNT, TZCNT, MOVBE, F16C, FMA3, AVX2, and CLZERO on pre-Haswell
// Intel CPUs (such as Intel Core i7-2600 Sandy Bridge) to Rust `victory-loader`.

#ifdef _WIN32
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>

#include <algorithm>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <utility>
#include <vector>

#include "avx2_emulation.h"
#include "bmi_emulation.h"
#include "clzero_patch.h"
#include "cpu_emulation.h"
#include "isa_jit_patch.h"

namespace {

struct SavedPerm {
    void* addr = nullptr;
    std::size_t size = 0;
    DWORD old_protect = 0;
};

}  // namespace

extern "C" void victory_isa_log_host_cpu() {
    static bool logged = false;
    if (logged) return;
    logged = true;
    const auto cpu = rt::cpu_emulation::detect_host();
    const auto bmi = rt::bmi_emulation::detect_host();
    const auto avx = rt::avx2_emulation::detect_host();
    if (!avx.avx2 || !avx.fma || !avx.f16c || !bmi.bmi1 || !bmi.bmi2 || !bmi.lzcnt || !bmi.movbe) {
        std::fprintf(stderr,
                     "[victory-isa] pre-AVX2 CPU mode active (AVX2=%d FMA3=%d F16C=%d BMI1=%d BMI2=%d LZCNT=%d MOVBE=%d CLZERO=%d)\n",
                     int(avx.avx2), int(avx.fma), int(avx.f16c), int(bmi.bmi1), int(bmi.bmi2), int(bmi.lzcnt),
                     int(bmi.movbe), int(cpu.clzero));
    }
}

extern "C" void victory_isa_patch_image(uint8_t* base, std::size_t image_size, const char* module_name) {
    if (!base || image_size < 0x1000) return;
    victory_isa_log_host_cpu();

    const auto cpu_host = rt::cpu_emulation::detect_host();
    const auto bmi_host = rt::bmi_emulation::detect_host();
    const auto avx_host = rt::avx2_emulation::detect_host();
    const bool needs_isa = !avx_host.avx2 || !avx_host.fma || !avx_host.f16c || !bmi_host.bmi1 || !bmi_host.bmi2 ||
                           !bmi_host.lzcnt || !bmi_host.movbe || !cpu_host.clzero || !cpu_host.monitorx ||
                           !cpu_host.clwb;
    if (!needs_isa) return;

    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(base);
    if (dos->e_magic != IMAGE_DOS_SIGNATURE || dos->e_lfanew <= 0 ||
        std::size_t(dos->e_lfanew) + sizeof(IMAGE_NT_HEADERS64) > image_size) {
        return;
    }
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS64*>(base + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE) return;

    std::vector<SavedPerm> saved_perms;
    std::vector<std::pair<uint8_t*, std::size_t>> clzero_secs;
    std::vector<std::pair<uint32_t, uint32_t>> exec_ranges;

    const IMAGE_SECTION_HEADER* cs = IMAGE_FIRST_SECTION(nt);
    for (unsigned i = 0; i < nt->FileHeader.NumberOfSections; ++i, ++cs) {
        if (!(cs->Characteristics & IMAGE_SCN_MEM_EXECUTE) || cs->VirtualAddress >= image_size) continue;
        const uint64_t raw_max = cs->Misc.VirtualSize ? cs->Misc.VirtualSize : cs->SizeOfRawData;
        const uint64_t clamp_sz = std::min<uint64_t>(raw_max, image_size - cs->VirtualAddress);
        const std::size_t sec_sz = rt::bmi_emulation::detail::readable_bytes(
            reinterpret_cast<uint64_t>(base) + cs->VirtualAddress, static_cast<std::size_t>(clamp_sz));
        if (!sec_sz) continue;

        uint8_t* sec_ptr = base + cs->VirtualAddress;
        std::size_t off = 0;
        while (off < sec_sz) {
            MEMORY_BASIC_INFORMATION mbi{};
            if (!VirtualQuery(sec_ptr + off, &mbi, sizeof(mbi)) || mbi.State != MEM_COMMIT) break;
            const uint64_t reg_end = reinterpret_cast<uint64_t>(mbi.BaseAddress) + mbi.RegionSize;
            const uint64_t cur_va = reinterpret_cast<uint64_t>(sec_ptr + off);
            const std::size_t chunk = std::min<std::size_t>(sec_sz - off, static_cast<std::size_t>(reg_end - cur_va));
            DWORD old_prot = 0;
            if (VirtualProtect(sec_ptr + off, chunk, PAGE_EXECUTE_READWRITE, &old_prot)) {
                saved_perms.push_back({sec_ptr + off, chunk, old_prot});
            }
            off += chunk;
        }
        clzero_secs.push_back({sec_ptr, sec_sz});
        exec_ranges.push_back({cs->VirtualAddress, static_cast<uint32_t>(sec_sz)});
    }

    const char* label = (module_name && *module_name) ? module_name : "module";

    if (!cpu_host.clzero && !clzero_secs.empty()) {
        const auto patched = rt::clzero_patch::patch(clzero_secs, reinterpret_cast<uint64_t>(base),
                                                     reinterpret_cast<uint64_t>(base) + image_size);
        if (patched.sites) {
            if (patched.stubs && patched.stub_bytes) {
                rt::isa_jit_patch::add_title_stub_range(
                    reinterpret_cast<uint64_t>(patched.stubs),
                    reinterpret_cast<uint64_t>(patched.stubs) + patched.stub_bytes);
            }
            std::fprintf(stderr, "[victory-isa] %s: %zu CLZERO loops patched to stubs at %p (%zu bytes)\n",
                         label, patched.sites, static_cast<void*>(patched.stubs), patched.stub_bytes);
        }
    }

    if (!avx_host.avx2 || !avx_host.fma || !avx_host.f16c || !bmi_host.bmi1 || !bmi_host.bmi2 || !bmi_host.movbe ||
        !cpu_host.monitorx || !cpu_host.clwb) {
        const auto isa = rt::isa_jit_patch::patch_image(base, static_cast<uint32_t>(image_size));
        if (isa.stubs && isa.stub_bytes) {
            rt::isa_jit_patch::add_title_stub_range(
                reinterpret_cast<uint64_t>(isa.stubs),
                reinterpret_cast<uint64_t>(isa.stubs) + isa.stub_bytes);
        }
        if (isa.inplace_sites || isa.bmi_stubs || isa.avx2_stubs || isa.fma3_stubs || isa.f16c_stubs) {
            std::fprintf(stderr,
                         "[victory-isa] %s: AOT AVX1/x64 JIT: %zu in-place, %zu BMI, %zu AVX2 (%zu fused 4B), %zu FMA3, %zu F16C stubs at %p (%zu KiB)\n",
                         label, isa.inplace_sites, isa.bmi_stubs, isa.avx2_stubs, isa.avx2_fused_4b,
                         isa.fma3_stubs, isa.f16c_stubs, static_cast<void*>(isa.stubs), (isa.stub_bytes + 1023u) / 1024u);
        }
    }

    if ((!bmi_host.bmi1 || !bmi_host.lzcnt) && rt::bmi_emulation::lzcnt_patch_enabled() && !exec_ranges.empty()) {
        const auto& exc = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_EXCEPTION];
        const RUNTIME_FUNCTION* pdata = nullptr;
        uint32_t pdata_count = 0;
        if (exc.VirtualAddress && exc.Size >= sizeof(RUNTIME_FUNCTION) && exc.VirtualAddress < image_size) {
            const uint64_t max_bytes = std::min<uint64_t>(exc.Size, image_size - exc.VirtualAddress);
            pdata_count = static_cast<uint32_t>(max_bytes / sizeof(RUNTIME_FUNCTION));
            pdata = reinterpret_cast<const RUNTIME_FUNCTION*>(base + exc.VirtualAddress);
        }
        const auto patched = rt::bmi_emulation::patch_image(
            base, static_cast<uint32_t>(image_size), exec_ranges, pdata, pdata_count,
            !bmi_host.bmi1, !bmi_host.lzcnt);
        if (patched.stubs && patched.stub_bytes) {
            rt::isa_jit_patch::add_title_stub_range(
                reinterpret_cast<uint64_t>(patched.stubs),
                reinterpret_cast<uint64_t>(patched.stubs) + patched.stub_bytes);
        }
        if (patched.tzcnt_sites || patched.lzcnt_sites) {
            std::fprintf(stderr,
                         "[victory-isa] %s: patched %zu TZCNT and %zu LZCNT sites (%zu stubs at %p, %zu #UD)\n",
                         label, patched.tzcnt_sites, patched.lzcnt_sites, patched.stub_sites,
                         static_cast<void*>(patched.stubs), patched.ud2_sites);
        }
    }

    for (const auto& s : saved_perms) {
        DWORD ignored = 0;
        VirtualProtect(s.addr, static_cast<SIZE_T>(s.size), s.old_protect, &ignored);
        FlushInstructionCache(GetCurrentProcess(), s.addr, static_cast<SIZE_T>(s.size));
    }
}

extern "C" int32_t victory_isa_emulate(void* raw_info) {
    if (!raw_info) return 0;
    auto* info = static_cast<EXCEPTION_POINTERS*>(raw_info);
    if (!info->ExceptionRecord || info->ExceptionRecord->ExceptionCode != STATUS_ILLEGAL_INSTRUCTION) {
        return 0;
    }
    const LONG r_bmi = rt::bmi_emulation::handler(info);
    if (r_bmi == EXCEPTION_CONTINUE_EXECUTION) {
        return -1;
    }
    if (info->ExceptionRecord->ExceptionCode != STATUS_ILLEGAL_INSTRUCTION) {
        return 0;
    }
    const LONG r_avx = rt::avx2_emulation::handler(info);
    if (r_avx == EXCEPTION_CONTINUE_EXECUTION) {
        return -1;
    }
    return 0;
}

extern "C" int32_t victory_isa_selftest_f16c() {
    uint8_t* code = static_cast<uint8_t*>(VirtualAlloc(nullptr, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE));
    if (!code) return -1;

    const rt::avx2_emulation::Host fake_no_f16c{false, false, false};

    // Build 4 callable functions in `code`:
    // fn0(const uint16_t* in8, float* out8): vmovups xmm2, [rcx]; vcvtph2ps ymm3, xmm2; vmovups [rdx], ymm3; vzeroupper; ret
    // fn1(const float* in8, uint16_t* out8): vmovups ymm4, [rcx]; vcvtps2ph xmm5, ymm4, 0 (RN); vmovups [rdx], xmm5; vzeroupper; ret
    // fn2(const float* in8, uint16_t* out8): vmovups ymm6, [rcx]; vcvtps2ph [rdx], ymm6, 3 (RZ mem); vzeroupper; ret
    // fn3(const uint16_t* in4, float* out4): vcvtph2ps xmm0, qword ptr [rcx]; vcvtps2ph [rdx], xmm0, 3; ret
    auto emit_fn = [&](std::size_t off, const uint8_t* insn, std::size_t ilen, bool load_rcx_ymm, uint8_t load_reg,
                       bool load_rcx_xmm, bool store_rdx_ymm, uint8_t store_reg, bool store_rdx_xmm) -> bool {
        std::vector<uint8_t> fn;
        if (load_rcx_ymm) {
            // vmovups ymm(load_reg), [rcx]
            rt::isa_jit_patch::detail::emit_vex3(fn, 1, load_reg, 0, 1, 0, 0, 1, 0, 0x10);
            fn.push_back(uint8_t(((load_reg & 7) << 3) | 1));
        } else if (load_rcx_xmm) {
            rt::isa_jit_patch::detail::emit_vex3(fn, 1, load_reg, 0, 1, 0, 0, 0, 0, 0x10);
            fn.push_back(uint8_t(((load_reg & 7) << 3) | 1));
        }
        const auto d = rt::avx2_emulation::decode(insn, ilen);
        const uint64_t stub_va = reinterpret_cast<uint64_t>(code + off);
        // Note: emit_avx2_fma_body expects stub_base_va == start of `fn` vector!
        if (!rt::isa_jit_patch::detail::emit_avx2_fma_body(fn, d, stub_va + fn.size(), stub_va, fake_no_f16c)) {
            return false;
        }
        if (store_rdx_ymm) {
            rt::isa_jit_patch::detail::emit_vex3(fn, 1, store_reg, 0, 2, 0, 0, 1, 0, 0x11);
            fn.push_back(uint8_t(((store_reg & 7) << 3) | 2));
        } else if (store_rdx_xmm) {
            rt::isa_jit_patch::detail::emit_vex3(fn, 1, store_reg, 0, 2, 0, 0, 0, 0, 0x11);
            fn.push_back(uint8_t(((store_reg & 7) << 3) | 2));
        }
        // vzeroupper (C5 F8 77) + ret (C3)
        fn.push_back(0xC5); fn.push_back(0xF8); fn.push_back(0x77);
        fn.push_back(0xC3);
        std::memcpy(code + off, fn.data(), fn.size());
        return true;
    };

    // 1) vcvtph2ps ymm3, xmm2: C4 E2 7D 13 DA
    const uint8_t i0[] = {0xC4, 0xE2, 0x7D, 0x13, 0xDA};
    // 2) vcvtps2ph xmm5, ymm4, 0x00 (RN): C4 E3 7D 1D E5 00
    const uint8_t i1[] = {0xC4, 0xE3, 0x7D, 0x1D, 0xE5, 0x00};
    // 3) vcvtps2ph [rdx], ymm6, 0x03 (RZ mem): C4 E3 7D 1D 32 03
    const uint8_t i2[] = {0xC4, 0xE3, 0x7D, 0x1D, 0x32, 0x03};
    // 4) vcvtph2ps xmm0, [rcx]: C4 E2 79 13 01
    const uint8_t i3[] = {0xC4, 0xE2, 0x79, 0x13, 0x01};

    if (!emit_fn(0,    i0, sizeof(i0), false, 2, true,  true,  3, false) ||
        !emit_fn(1024, i1, sizeof(i1), true,  4, false, false, 5, true)  ||
        !emit_fn(2048, i2, sizeof(i2), true,  6, false, false, 0, false) ||
        !emit_fn(3072, i3, sizeof(i3), false, 0, false, false, 0, true)) {
        VirtualFree(code, 0, MEM_RELEASE);
        return -2;
    }
    FlushInstructionCache(GetCurrentProcess(), code, 4096);

    using FnPh2Ps = void (*)(const uint16_t*, float*);
    using FnPs2Ph = void (*)(const float*, uint16_t*);
    const auto fn_ph2ps8 = reinterpret_cast<FnPh2Ps>(code + 0);
    const auto fn_ps2ph_rn = reinterpret_cast<FnPs2Ph>(code + 1024);
    const auto fn_ps2ph_rz = reinterpret_cast<FnPs2Ph>(code + 2048);
    const auto fn_ph2ps4 = reinterpret_cast<FnPh2Ps>(code + 3072);

    // Exhaustively test ALL 65,536 possible uint16_t half-floats!
    for (uint32_t base_h = 0; base_h < 65536; base_h += 8) {
        uint16_t in_h[8];
        float got_f[8]{}, got_f4[4]{};
        for (int k = 0; k < 8; ++k) in_h[k] = uint16_t(base_h + k);
        fn_ph2ps8(in_h, got_f);
        fn_ph2ps4(in_h, got_f4);
        for (int k = 0; k < 8; ++k) {
            const float want = rt::avx2_emulation::f16_to_f32(in_h[k]);
            uint32_t gb = 0, wb = 0;
            std::memcpy(&gb, &got_f[k], 4);
            std::memcpy(&wb, &want, 4);
            if (gb != wb) {
                VirtualFree(code, 0, MEM_RELEASE);
                return int32_t(0x10000 | in_h[k]);
            }
            if (k < 4) {
                uint32_t gb4 = 0;
                std::memcpy(&gb4, &got_f4[k], 4);
                if (gb4 != wb) {
                    VirtualFree(code, 0, MEM_RELEASE);
                    return int32_t(0x20000 | in_h[k]);
                }
            }
        }
        // Round-trip finite/Inf/NaN floats back through RN and RZ vcvtps2ph!
        uint16_t got_rn[8]{}, got_rz[8]{};
        fn_ps2ph_rn(got_f, got_rn);
        fn_ps2ph_rz(got_f, got_rz);
        for (int k = 0; k < 8; ++k) {
            const uint16_t want_rn = rt::avx2_emulation::f32_to_f16(got_f[k], 0);
            const uint16_t want_rz = rt::avx2_emulation::f32_to_f16(got_f[k], 3);
            if (got_rn[k] != want_rn || got_rz[k] != want_rz) {
                VirtualFree(code, 0, MEM_RELEASE);
                return int32_t(0x30000 | in_h[k]);
            }
        }
    }

    // Also test midway rounding ties, overflow, underflow, signed zero, Inf, and NaN on vcvtps2ph!
    const uint32_t edge_bits[8] = {
        0x00000000u, 0x80000000u, 0x33800000u, 0x33C00000u,
        0x477FE000u, 0x47800000u, 0x7F800000u, 0xFF801234u,
    };
    float edge_f[8];
    std::memcpy(edge_f, edge_bits, sizeof(edge_f));
    uint16_t got_rn[8]{}, got_rz[8]{};
    fn_ps2ph_rn(edge_f, got_rn);
    fn_ps2ph_rz(edge_f, got_rz);
    for (int k = 0; k < 8; ++k) {
        if (got_rn[k] != rt::avx2_emulation::f32_to_f16(edge_f[k], 0) ||
            got_rz[k] != rt::avx2_emulation::f32_to_f16(edge_f[k], 3)) {
            VirtualFree(code, 0, MEM_RELEASE);
            return int32_t(0x40000 | k);
        }
    }

    VirtualFree(code, 0, MEM_RELEASE);
    return 0;
}
#endif
