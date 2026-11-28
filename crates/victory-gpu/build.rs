//! Fingerprints the shader translator, so that cached translations
//! (`src/shader_cache.rs`) last until the translator itself changes and not
//! only until the next build of anything.

use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn main() {
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let crates = here.join("..");
    let root = crates.join("..");
    // The translator, what it is built from, and the form entries are kept in.
    let mut all = vec![
        crates.join("victory-shader/Cargo.toml"),
        here.join("src/shader_cache.rs"),
        root.join("Cargo.lock"),
        root.join("rust-toolchain.toml"),
    ];
    let source = crates.join("victory-shader/src");
    println!("cargo:rerun-if-changed={}", source.display());
    files(&source, &mut all);
    all.sort();
    let mut hash = blake3::Hasher::new();
    for path in &all {
        println!("cargo:rerun-if-changed={}", path.display());
        // Names and line endings as they are in every checkout.
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let bytes: Vec<u8> = std::fs::read(path).unwrap_or_default().into_iter().filter(|&b| b != 13).collect();
        hash.update(name.as_bytes());
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(&bytes);
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-env=VICTORY_TRANSLATOR={}", hash.finalize().to_hex());
    agility_sdk_for_tests();
}

/// The Agility SDK loads only when the executable exports `D3D12SDKVersion` and
/// `D3D12SDKPath`; `apps/victory` does it for the binary, but a unit test is its
/// own executable and needs the same two symbols. Without them Windows 10 falls
/// back to the inbox `d3d12.dll` (shader model 6.5), which refuses a root
/// signature with a directly indexed heap (`0xC00`).
///
/// The path the SDK reads is relative to the executable, and `cargo test` puts
/// it in `target/<profile>/deps`, so the DLL is staged next to it there.
fn agility_sdk_for_tests() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    println!("cargo:rustc-link-arg-tests=/EXPORT:D3D12SDKVersion,DATA");
    println!("cargo:rustc-link-arg-tests=/EXPORT:D3D12SDKPath,DATA");

    let Ok(out) = std::env::var("OUT_DIR") else { return };
    // `out` is `target/<profile>/build/<crate>-<hash>/out`.
    let Some(profile) = Path::new(&out).ancestors().nth(3) else { return };
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let agility_dir = here.join("../../agility_d3d12");
    let source = agility_dir.join("D3D12Core.dll");
    if !source.is_file() {
        return;
    }
    let sdk_layers = agility_dir.join("d3d12SDKLayers.dll");
    let directory = profile.join("deps/D3D12");
    if std::fs::create_dir_all(&directory).is_err() {
        return;
    }
    println!("cargo:rerun-if-changed={}", source.display());
    let _ = std::fs::copy(&source, directory.join("D3D12Core.dll"));
    if sdk_layers.is_file() {
        let _ = std::fs::copy(&sdk_layers, directory.join("d3d12SDKLayers.dll"));
    }
    // Cargo 1.97+ places `--lib` unit test binaries under `OUT_DIR` as well.
    let out_d3d12 = Path::new(&out).join("D3D12");
    if std::fs::create_dir_all(&out_d3d12).is_ok() {
        let _ = std::fs::copy(&source, out_d3d12.join("D3D12Core.dll"));
        if sdk_layers.is_file() {
            let _ = std::fs::copy(&sdk_layers, out_d3d12.join("d3d12SDKLayers.dll"));
        }
    }
}
