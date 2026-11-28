//! Builds the C++ AOT AVX1/x86-64 JIT & VEH fallback bridge (`cxx/isa_bridge.cpp`)
//! on Windows MSVC without adding external crate dependencies to `Cargo.lock`.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_vcvars64() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files\Microsoft Visual Studio\2022\Professional\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\Enterprise\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
        r"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    let vswhere = PathBuf::from(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    if vswhere.is_file()
        && let Ok(out) = Command::new(&vswhere)
            .args([
                "-latest",
                "-products",
                "*",
                "-requires",
                "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                "-property",
                "installationPath",
            ])
            .output()
        && out.status.success()
    {
        let root = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !root.is_empty() {
            let p = Path::new(&root).join(r"VC\Auxiliary\Build\vcvars64.bat");
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_os != "windows" || target_env != "msvc" {
        return;
    }

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let cxx_dir = manifest.join("cxx");
    for file in [
        "isa_bridge.cpp",
        "cpu_emulation.h",
        "bmi_emulation.h",
        "avx2_emulation.h",
        "isa_jit_patch.h",
        "clzero_patch.h",
    ] {
        println!("cargo:rerun-if-changed={}", cxx_dir.join(file).display());
    }
    println!("cargo:rerun-if-changed=build.rs");

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let src = cxx_dir.join("isa_bridge.cpp");
    let obj = out_dir.join("isa_bridge.obj");
    let lib = out_dir.join("victory_isa_bridge.lib");

    let ok = if env::var_os("VCToolsInstallDir").is_some() {
        Command::new("cl.exe")
            .args([
                "/nologo",
                "/c",
                "/O2",
                "/std:c++20",
                "/EHsc",
                "/MD",
                &format!("/I{}", cxx_dir.display()),
                &format!("/Fo{}", obj.display()),
                &src.to_string_lossy(),
            ])
            .status()
            .is_ok_and(|s| s.success())
            && Command::new("lib.exe")
                .args([
                    "/nologo",
                    &format!("/OUT:{}", lib.display()),
                    &obj.to_string_lossy(),
                ])
                .status()
                .is_ok_and(|s| s.success())
    } else {
        let vcvars = find_vcvars64().expect("MSVC vcvars64.bat not found for victory-loader isa_bridge");
        let cmdline = format!(
            "call \"{}\" >nul && cl.exe /nologo /c /O2 /std:c++20 /EHsc /MD /I\"{}\" /Fo\"{}\" \"{}\" && lib.exe /nologo /OUT:\"{}\" \"{}\"",
            vcvars.display(),
            cxx_dir.display(),
            obj.display(),
            src.display(),
            lib.display(),
            obj.display(),
        );
        Command::new("cmd.exe")
            .args(["/C", &cmdline])
            .status()
            .is_ok_and(|s| s.success())
    };

    assert!(ok, "failed to compile cxx/isa_bridge.cpp");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=victory_isa_bridge");
}
