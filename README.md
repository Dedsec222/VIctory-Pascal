# VIctory-Pascal

[![CI](https://github.com/robot00f/VIctory-Pascal/actions/workflows/ci.yml/badge.svg)](https://github.com/robot00f/VIctory-Pascal/actions/workflows/ci.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/License-GPL--3.0--or--later-blue.svg)](LICENSE)

Experimental compatibility layer, ahead-of-time x86-64 ISA translator, and Direct3D 12 shader runtime for running Xbox Series (Scarlett / GDK) executables natively on Windows 10 — built on top of [VIctory-LITE](https://github.com/vix0e0e/VIctory-LITE) and [VIctory](https://github.com/Marvisak/VIctory) for **one specific legacy machine**:

| Component | Target Hardware | Architectural Missing Features Emulated Here |
|---|---|---|
| **GPU** | NVIDIA GeForce **GTX 1050 Ti (4 GB GDDR5)** — Pascal (`GP107`, SM 6.1 hardware) | No hardware Mesh Shaders (`ms_6_6`), no hardware `SV_Barycentrics` / `attributeAtVertex`, 4 GB VRAM budget |
| **CPU** | Intel **Core i7-2600** (4C / 8T @ 3.40 GHz) — Sandy Bridge | AVX1 + SSE4.2 only; lacks **AVX2, FMA3, F16C, BMI1, BMI2, LZCNT, MOVBE, CLZERO, SSE4a** |
| **Memory** | **16 GB DDR3** + SSD pagefile / shader cache | Tight physical RAM & WDDM shared GPU memory envelope |
| **OS / API** | **Windows 10 Pro 22H2** (`19045`) + Direct3D 12 Agility SDK `1.620.2` | Inbox Windows 10 `d3d12.dll` lacks SM 6.6 directly-indexed heaps (`0xC00`) |

> **Scope notice:** **No other hardware is supported.** Other GPUs, CPUs, and memory configurations are untested here and no support is provided for them. If your PC has AVX2 and hardware Mesh Shaders (`GTX 16xx` / `RTX 20xx+` / `RX 6000+` / `Arc`), use [VIctory](https://github.com/Marvisak/VIctory), [DoubleGhosty/cool_fox](https://github.com/DoubleGhosty/cool_fox), [fxceless/victory-fork](https://github.com/fxceless/victory-fork), or [VIctory-LITE](https://github.com/vix0e0e/VIctory-LITE) instead.
>
> **Legal notice:** This repository contains **no** copyrighted game code, keys, assets, or executables. Everything is translated at runtime from files the user legally owns and supplies outside this repository. Not affiliated with or endorsed by any game developer or publisher. Licensed under **GPL-3.0-or-later** (see [LICENSE](LICENSE), [NOTICE](NOTICE), and [docs/asset-policy.md](docs/asset-policy.md)).

---

## Status (2026-11-28)

**Experimental — boots, reaches playable 3D story mode, not at playable frame rates yet.**
All measurements below were captured on the target machine (`GTX 1050 Ti 4 GB + Core i7-2600 + 16 GB DDR3`, Series S profile, `VICTORY_RENDER_SCALE=0.4`, `VICTORY_TEXTURE_MAX_DIM=512` / `AUX=256`).

| Stage | State on GTX 1050 Ti + i7-2600 |
|---|---|
| **Boot, profile & menus** | Works at **30.0 fps** (`33.3 ms/frame`); native artwork and UI uncapped |
| **Opening cutscene & title cards** | Plays in order with audio, subtitles, and balanced indirect lighting (no feedback whiteout) |
| **Story mode (indoor gameplay)** | **Renders and plays:** character skin/hair/clothing, walls, furniture, warm window light, HUD prompts, and controller/KBM input |
| **Frame rate in 3D world** | **2.0–5.0 fps** (`200–450 ms/frame`); GPU ~97% busy when unthrottled, limited by 16 GB RAM / WDDM shared memory paging and CPU submission overhead |
| **Dedicated VRAM (4 GB card)** | Steady at **`2.80–2.98 GB / 3.32 GB`** with ~`290–300 MB` free in the 4 MiB texture pool |
| **Stability** | **10–21 minute continuous sessions** with `0` GPU hangs, `0` `nvlddmkm` TDRs, and `0` command-list close failures |

### Subsystem Breakdown

| Subsystem | Today | Open Work |
|---|---|---|
| **CPU: Pre-AVX2 AOT JIT & VEH** | Static PE scanner patches **391,000+** post-Sandy Bridge instruction sites into native AVX1/SSE4.2 trampolines before entry (`30,977` in-place, `63,604` BMI1/2, `79,592` AVX2 incl. `7,467` 4-byte `0xC5` fusions, `204,276` FMA3, `3,303` branchless IEEE-754 `F16C`, `10,130` `TZCNT`/`LZCNT`, `10` `CLZERO` loops); zero-`VirtualQuery` `#UD` VEH handles unpatched sites | Minor residual `#UD` sites in tight blocks (<5 bytes without fusion neighbors) |
| **GPU: Portable Mesh Expansion** | Console `ms_6_6` mesh shaders recompile to compute shaders writing packed vertices/primitives into a `UAV` ring + generated vertex shaders (`508` expanded mesh pipelines built in-game, `0` refusals, ~`21,000` groups/frame) | Reduce per-frame indirect clamp / dispatch overhead on 4-core CPUs |
| **GPU: Barycentrics on Pascal** | `SV_Barycentrics` and `attributeAtVertex` lowered through an automatically synthesized geometry shader (`193` `bary_gs=true` pipelines active in story mode) | Geometry shader amplification cost on Pascal (`GP107`) |
| **GPU: Shaders & Wave32** | DXIL translation cached on SSD (`VME1`); almost all graphics, mesh, and compute programs compile under wave32 | **6** `wave64` compute shaders lack two-half `groupshared` wave32 lowering ([#3](https://github.com/robot00f/VIctory-Pascal/issues/3)) |
| **Memory & 4 GB Residency** | 128 MiB world-target BC mip-cap trigger (`512` / `256`), 4 MiB pool blocks, single-bounce ambient gather (`VICTORY_AMBIENT_ONCE=1`), placed-descriptor leak fix (`VICTORY_PLACED_NORMAL=1`), D3D12 barrier coalescing (`VICTORY_JOIN_BARRIERS=1`), 45 skipped RT/`bvh_skinning` pipelines, and idle RAM/VRAM trims (`VIctory-LITE v5/v5.1`) | Monitor residual WDDM `shared_mb` growth on 16 GB DDR3 ([#2](https://github.com/robot00f/VIctory-Pascal/issues/2)) and remove `86.1 ms/frame` `card_steps` settle stalls ([#1](https://github.com/robot00f/VIctory-Pascal/issues/1)) |
| **Telemetry & Diagnostics** | Direct unwrapped UTF-8 file logging (`VICTORY_LOG_FILE`), truthful `GetDeviceRemovedReason` exit codes, Agility SDK `d3d12SDKLayers.dll` + DRED loader on Windows 10, non-fatal `HostList::close()` recovery | – |

---

## Key Architecture & Technical Additions

### 1. Pre-AVX2 Ahead-of-Time x86-64 Stub Compiler (`crates/victory-loader/cxx/`)
Xbox Series titles are compiled for Zen 2 (`x86-64-v3` + AMD extensions) and fault immediately on Sandy Bridge / Ivy Bridge CPUs. At image load time (`victory-loader`), `isa_jit_patch.h` decodes `.text` sections and rewrites unsupported instructions ahead of time:
- **Cross-instruction 4-byte VEX fusion (`LEONIDA_ISA_FUSE_4B`):** fuses 4-byte `0xC5` AVX2 instructions with adjacent instructions so 5-byte `JMP rel32` trampolines can be placed without falling back to kernel `#UD` exceptions (eliminates multi-minute archive unpacking stalls).
- **100% AOT `F16C` (`vcvtph2ps` / `vcvtps2ph`):** pure AVX1/SSE4.1 branchless IEEE-754 half-precision conversion stubs supporting rounding modes `RN`, `RZ`, and `MXCSR` across 128-bit and 256-bit register/memory forms (verified bit-exact across all `65,536` `uint16_t` half-floats in unit tests).
- **Fast-path `#UD` Vectored Exception Handler (`crash.rs`):** routes `EXCEPTION_ILLEGAL_INSTRUCTION` directly to `victory_isa_emulate` before `console_insn::emulate`, avoiding `17` `VirtualQuery` syscalls per unpatched instruction.
- **Standalone ISA Census (`tools/isa-census`):** offline CLI analyzer that scans any PE executable/DLL and reports exact instruction counts by extension (`AVX2`, `FMA3`, `BMI1`, `BMI2`, `F16C`, `MOVBE`, `LZCNT`, `TZCNT`) and `.pdata` coverage.

### 2. Portable Mesh Shader Expansion & Pascal Barycentric GS (`crates/victory-shader`, `crates/victory-gpu`)
Pascal (`GP107`) supports Shader Model 6.6 bindless heaps (`D3D12_RESOURCE_BINDING_TIER_3`) under the Microsoft Direct3D 12 Agility SDK (`1.620.2`), but has `MeshShaderTier = NOT_SUPPORTED` and `BarycentricsSupported = FALSE`:
- **Compute + Vertex Mesh Expansion (`mesh_expand.rs`, ported from [deVIant](https://github.com/DanShag/deVIant)):** lowers each console mesh shader into a compute shader writing expanded triangle indices and vertex attributes into a shared `UAV` scratch buffer (`VICTORY_MESH_EXPANSION_MB=48`), paired with a synthesized vertex shader and hardware-batched `ExecuteIndirect` records (`VICTORY_MESH_BATCH=1`).
- **Synthesized Barycentric Geometry Shader (`bary_gs.rs`):** when a pixel shader reads `SV_Barycentrics` or `attributeAtVertex`, the pipeline builder injects a triangle geometry shader that forwards per-vertex attributes and barycentric weights so pixel shaders execute without hardware barycentrics.

### 3. 4 GB VRAM & Lighting Tuning (`lowspec.rs`, `resource.rs`, `ambient.rs`)
- **Scaled-World Mip-Cap Trigger:** lowers `world_targets_active()` to `128 MiB` when `VICTORY_LOW_SPEC=1` so 2K/4K BC world textures cap cleanly at `512px` (`256px` for BC4/BC5 normal/mask maps) even at reduced render scales, while keeping 1080p menus and UI sharp.
- **Single-Bounce Indirect Light (`VICTORY_AMBIENT_ONCE=1`):** prevents screen-space ambient gather feedback loops from blowing out outdoor/windowed scenes into solid white when ray-traced bounce lighting (`VICTORY_BVH_MISS=1`) is disabled.

---

## How to Build & Run

### Requirements
1. **OS:** Windows 10 **2004+** (`22H2` tested) or Windows 11 x64.
2. **Toolchain:** Rust (`stable`, `x86_64-pc-windows-msvc`, pinned in `rust-toolchain.toml`) and **Visual Studio 2022 C++ Build Tools** (with Windows 10/11 SDK).
3. **Direct3D 12 Agility SDK (`1.620.2`):** required on Windows 10 because inbox `System32\d3d12.dll` rejects SM 6.6 directly-indexed root signatures (`0x80070057`).
4. **Pagefile:** on **16 GB RAM**, configure a **24–32 GB pagefile on an SSD** (`Task Manager → Performance → Memory → Committed`).

### 1. Clone & Build from Source

```powershell
git clone https://github.com/robot00f/VIctory-Pascal.git
cd VIctory-Pascal
cargo xtask install-hooks
cargo build --release --locked -p victory
```

### 2. Stage the Direct3D 12 Agility SDK (`1.620.2`)

Download [`Microsoft.Direct3D.D3D12` `1.620.2`](https://www.nuget.org/packages/Microsoft.Direct3D.D3D12/1.620.2) from NuGet (rename the `.nupkg` to `.zip` or extract it) and copy the x64 DLLs next to `victory.exe`:

```text
target\release\D3D12\D3D12Core.dll        (required)
target\release\D3D12\d3d12SDKLayers.dll   (optional, for VICTORY_D3D12_DEBUG=1)
```

*(Note: `victory.exe` exports `D3D12SDKVersion = 620` and `D3D12SDKPath = ".\D3D12\"`. Never commit proprietary Microsoft DLLs to the repository.)*

### 3. Launch

Double-click **`Iniciar_VIctory_1050Ti.cmd`** or run it from a clean PowerShell / Command Prompt:

```powershell
$env:VICTORY_GAME_DIR = 'D:\Path\To\Your\Dump'
.\Iniciar_VIctory_1050Ti.cmd
```

- On first launch without `VICTORY_GAME_DIR`, the launcher prompts you to drag-and-drop your dump folder and saves it locally in `.victory-game-dir.txt` (gitignored).
- Each session writes a clean, unwrapped UTF-8 log to `logs\victory_<YYYYMMDD_HHMMSS>.log`.
- **Cold shader cache:** the first run translates thousands of console shaders and builds expanded mesh pipelines on the fly. To pre-translate shaders ahead of time:

```powershell
.\target\release\victory.exe shaders "D:\Path\To\Your\Dump"
```

### Controls (XInput Controller & Keyboard Fallback)

XInput controllers work natively. With `VICTORY_KBM_GTA=1` (enabled in `Iniciar_VIctory_1050Ti.cmd`) or when no controller is connected, the keyboard maps to the pad while the window has focus:

| Keys | Controller Mapping |
|---|---|
| `W` `A` `S` `D` / `I` `J` `K` `L` (or Mouse) | Left Stick / Right Stick |
| `Arrow Keys` | D-Pad |
| `Enter`, `Backspace`, `X`, `Y` | `A`, `B`, `X`, `Y` |
| `Q` / `E`, `Z` / `C` | `LB` / `RB`, `LT` / `RT` |
| `F` / `H` | `L3` / `R3` (Stick Clicks) |
| `Esc`, `Tab` | `Menu`, `View` |
| `F2` | Toggle top-right VIctory telemetry HUD |

---

## Key Environment Switches (`Iniciar_VIctory_1050Ti.cmd`)

Every `VICTORY_...` variable is documented where it is read in the codebase. The table below lists the switches specific to Pascal, pre-AVX2 CPUs, and 4 GB VRAM:

| Variable | Value in Launcher | Effect |
|---|---|---|
| `VICTORY_SKIP_CPU_CHECK` | `1` | Bypasses the startup AVX2 check so Sandy Bridge / Ivy Bridge CPUs run via the AOT AVX1/SSE4.2 translator |
| `VICTORY_LOW_SPEC` | `1` | Enables 4 GB VRAM / 16 GB RAM thresholds (128 MiB world-target mip-cap activation) |
| `VICTORY_MESH_EXPANSION` | `1` | Translates `ms_6_6` mesh shaders into Compute + Vertex shaders (+ synthesized `bary_gs` when needed) |
| `VICTORY_MESH_EXPANSION_MB` | `48` | Shared `UAV` scratch buffer size (in MiB) per ring slot for expanded mesh geometry |
| `VICTORY_MESH_BATCH` | `1` | Batches expanded mesh compute dispatches before transitioning the scratch buffer to `SRV` for rasterization |
| `VICTORY_DISPLAY_MODE` | `1920x1080` | Virtual console output mode (keeps Plane 1 menus/HUD sharp) |
| `VICTORY_WINDOW_MAX` | `1280x720` | Bounds the desktop window size without altering swap-chain plane proportions |
| `VICTORY_RENDER_SCALE` | `0.4` | Internal 3D render scale (`768x432`, exact multiple of 16/4; avoid `0.35` = `378px`, which breaks block alignment) |
| `VICTORY_TEXTURE_MAX_DIM` | `512` | Power-of-two cap for streamed BC1/BC3/BC7 3D world textures (`256` via `_AUX` for BC4/BC5 maps; avoid non-PoT `384`/`192`) |
| `VICTORY_CARD_BUFFERS_MB` | `128` | Caps device-local copies of title buffers on 4 GB cards |
| `VICTORY_POOL_BLOCK_MB` | `4` | Uses 4 MiB texture pool blocks to minimize VRAM fragmentation |
| `VICTORY_THIN` / `VICTORY_THIN_THREADS` | `1` / `3` | Offloads command-list recording from title threads onto 3 worker threads tuned for 4C/8T CPUs |
| `VICTORY_AMBIENT_ONCE` | `1` | Restricts screen-space indirect ambient gather (`VICTORY_AMBIENT=0.65`) to one pass per frame |
| `VICTORY_LOG_FILE` | `logs\victory_*.log` | Writes unwrapped UTF-8 `tracing` and crash output directly from Rust without console pipe truncation |

---

## CLI Commands & Diagnostics

### Command-Line Tools

```text
victory inspect <exe|dll> [--imports] [--exports]
victory census [paths...] [--missing] [--strict]
victory shader-info [paths...] [--verbose] [--disasm]
victory translate [paths...] [--validate] [--pipelines] [--list] [--jobs N]
victory shaders [paths...] [--jobs N]
victory run <exe> [--execute] [--console series-x|series-s]

cargo run --release --manifest-path tools/isa-census/Cargo.toml -- <exe|dll>
```

### D3D12 Debug Layer & DRED Crash Tracing

Both `--release` and `--features diagnostics` builds support activating the Agility SDK debug layer (`d3d12SDKLayers.dll`) and DRED breadcrumbs via environment variables (off by default in the launcher because CPU validation adds 50–70% recording overhead):

```powershell
cargo build --release --locked -p victory --features diagnostics
$env:VICTORY_D3D12_DEBUG = '1'
$env:VICTORY_D3D12_DRED  = 'light'   # 'light' = breadcrumbs + page faults; '1' = full per-op markers
.\Iniciar_VIctory_1050Ti.cmd
```

Unhandled title/host exceptions and GPU device removals are appended to both `VICTORY_LOG_FILE` and `%VICTORY_DATA_DIR%\<title_id>\crashes.log`. For additional upstream switches (`VICTORY_CAPTURE`, `VICTORY_GPU_TIMING`, `VICTORY_TRACE_SHADERS`, `VICTORY_RECORD`), see [docs/README-fxceless.md](docs/README-fxceless.md) and [docs/replay.md](docs/replay.md).

---

## Credits & Upstream

This repository is a derivative work built on top of the open-source VIctory ecosystem:

- **[VIctory](https://github.com/Marvisak/VIctory)** by **Marvisak** and contributors — core PE loader, Xbox HLE runtime services, Direct3D 12 backend, and GCN/RDNA-to-DXIL shader recompiler.
- **[VIctory-LITE](https://github.com/vix0e0e/VIctory-LITE)** by **vix0e0e** — 4 GB VRAM & 16 GB RAM residency architecture (through `v5.1`), BC world mip capping, 4 MiB pool blocks, CAS sharpening, placed-descriptor normalization (`VICTORY_PLACED_NORMAL`), D3D12 barrier coalescing (`VICTORY_JOIN_BARRIERS`), idle RAM/VRAM trims, dynamic Agility SDK loading, and non-RT skip lists (incorporating work from `codec-d/cool_fox`, [DoubleGhosty/cool_fox](https://github.com/DoubleGhosty/cool_fox), [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA), `Dathinel/victory-4gb`, [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX), [crossducking/RAZDA4A-XEN](https://github.com/crossducking/RAZDA4A-XEN), [fxceless/victory-fork](https://github.com/fxceless/victory-fork), [DexNom/VIctory](https://github.com/DexNom/VIctory), [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD), and [myokex/victory-amd](https://github.com/myokex/victory-amd)).
- **[deVIant](https://github.com/DanShag/deVIant)** by **DanShag** — portable Compute + Vertex mesh shader expansion (`mesh_expand.rs`) and indirect mesh batching architecture.
- **[leonida](https://github.com/ubiquitarianism/leonida)** by **ubiquitarianism** — ahead-of-time AVX1/SSE4.2 stub compiler foundation (`isa_jit_patch.h`, `avx2_emulation.h`, `bmi_emulation.h`, `cpu_emulation.h`), extended here with full IEEE-754 `F16C` AOT codegen and 4-byte `0xC5` VEX fusion.
- **[OptiJuegos / OptiJogos](https://x.com/OptiJogos/status/2126468075889508485)** (`OptiSix` / `VICTORY OPTIFANA FIXES`) — adaptive low-end residency and worker policy (`crates/victory-gpu/src/lowspec.rs`, `VICTORY_LOW_SPEC=1`).

See [NOTICE](NOTICE) for full attribution details.

---

## License

Licensed under the **GNU General Public License v3.0 or later** (`GPL-3.0-or-later`). See [LICENSE](LICENSE) and [docs/asset-policy.md](docs/asset-policy.md).
