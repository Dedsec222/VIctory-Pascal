# VIctory-Pascal

[![CI](https://github.com/robot00f/VIctory-Pascal/actions/workflows/ci.yml/badge.svg)](https://github.com/robot00f/VIctory-Pascal/actions/workflows/ci.yml)

A build of [VIctory-LITE](https://github.com/vix0e0e/VIctory-LITE) for **one
machine**:

| | |
| --- | --- |
| GPU | NVIDIA GeForce GTX 1050 Ti, 4 GB (Pascal, no hardware mesh shaders, no hardware barycentrics) |
| CPU | Intel Core i7-2600 (Sandy Bridge: AVX1 + SSE4.2, no AVX2/FMA3/BMI/F16C/MOVBE) |
| RAM | 16 GB |
| OS | Windows 10 Pro 22H2 (19045) |

**No other hardware is supported.** Other GPUs, other CPUs and other memory
sizes are untested here and no help will be given for them. If you have a
different machine, use [VIctory](https://github.com/Marvisak/VIctory) or
[VIctory-LITE](https://github.com/vix0e0e/VIctory-LITE) instead.

This repository contains no game files, keys or extracted assets. You need your
own legally obtained copy of the title. It is not affiliated with or endorsed by
the game's developer or publisher.

## What this build adds

- **CPU: ahead-of-time AVX1/SSE4.2 stubs** for the instructions the title uses
  and a Sandy Bridge lacks: AVX2, FMA3, BMI1, BMI2, F16C, MOVBE and the
  non-faulting LZCNT/TZCNT. The patcher walks the executable once before its
  code runs and leaves a `#UD` handler for what it cannot patch.
- **GPU: portable mesh expansion** for adapters without hardware mesh shaders:
  a compute stage writes packed primitives and vertices to a UAV, and a
  generated vertex shader pulls them (ported from
  [deVIant](https://github.com/DanShag/deVIant)).
- **GPU: barycentrics without hardware support**: `SV_Barycentrics` and
  `attributeAtVertex` are served through a synthesized geometry shader.
- **4 GB policy**: render scale, texture size caps, pool and staging limits, and
  residency behaviour tuned so the title does not spill several gigabytes into
  shared memory.
- A launcher, `Iniciar_VIctory_1050Ti.cmd`, with the environment this machine
  needs, and `tools/isa-census`, a standalone census that counts the
  instructions any pre-Haswell host must emulate.

## Build

Requirements: Rust (stable, MSVC toolchain), Visual Studio C++ Build Tools with
the Windows SDK, and the Direct3D 12 Agility SDK `D3D12Core.dll` (1.620.2).

```powershell
cargo build --release -p victory
```

The runtime exports `D3D12SDKVersion` and `D3D12SDKPath`, so the Agility SDK
must sit at `target\release\D3D12\D3D12Core.dll` next to the executable
(download `Microsoft.Direct3D.D3D12` 1.620.2 from NuGet; it is not committed
here).

## Run

```powershell
$env:VICTORY_GAME_DIR = 'D:\path\to\your\dump'
.\Iniciar_VIctory_1050Ti.cmd
```

Use a clean shell so old tuning variables do not change the run. Keep the title,
the shader cache and the saves outside this repository.

## State

Experimental. Menus and loading screens run at 30 fps, and the title enters
playable 3D story mode on the GTX 1050 Ti + i7-2600 with portable mesh
expansion and GS barycentric fallbacks active (`500+` expanded mesh pipelines,
dedicated VRAM steady around `2.8–3.0 GB / 3.3 GB`, 10+ minute sessions with
`VICTORY_TEXTURE_MAX_DIM=512` and `VICTORY_TEXTURE_MAX_DIM_AUX=256`). Story-mode
frame time is still far from playable (~2–5 fps), limited primarily by 16 GB
system RAM / WDDM shared memory pressure, four remaining wave64-only compute
shaders, and CPU submission overhead. Not ready for normal play.

Diagnostics (supported directly in `--release` or `--features diagnostics` when
`d3d12SDKLayers.dll` from `Microsoft.Direct3D.D3D12` 1.620.2 sits beside
`D3D12Core.dll` in `target\release\D3D12\`):

```powershell
cargo build --release --locked -p victory --features diagnostics
$env:VICTORY_D3D12_DEBUG = "1"
$env:VICTORY_D3D12_DRED = "light"
.\Iniciar_VIctory_1050Ti.cmd
```

## Credits and license

GPL-3.0. Base projects: VIctory (Marvisak) and VIctory-LITE (vix0e0e). Mesh
expansion ported from deVIant (DanShag); the AVX1 stub compiler comes from the
Leonida port (ubiquitarianism/leonida). See [NOTICE](NOTICE).
