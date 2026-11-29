//! vi-runtime.exe exports `D3D12SDKVersion` and `D3D12SDKPath` (main.rs): Windows'
//! Direct3D 12 reads them from the process's executable to load Microsoft's
//! newer runtime from `D3D12\` beside it. An executable exports nothing by
//! itself, so the linker is told to.
//!
//! Direct3D 12 reads `D3D12SDKVersion` when `d3d12.dll` is loaded. Imported the
//! usual way, it is loaded before `main` runs, so the version `main` sets from
//! the `D3D12` folder (or Windows' own, without one) came too late and every
//! start asked for 614. Loaded on its first use instead, it reads that version.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=VI_RUNTIME_ICON");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKVersion,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:D3D12SDKPath,DATA");
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:d3d12.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
        if let Some(icon) = env::var_os("VI_RUNTIME_ICON").filter(|path| !path.is_empty()) {
            embed_icon(PathBuf::from(icon));
        }
    }
}

fn embed_icon(icon: PathBuf) {
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=WindowsSdkVerBinPath");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo's output directory"));
    fs::copy(&icon, out.join("vi-runtime.ico")).unwrap_or_else(|error| {
        panic!("could not copy VI_RUNTIME_ICON {}: {error}", icon.display())
    });
    // Resource ID used by vi-gpu's window code.
    fs::write(out.join("vi-runtime.rc"), "101 ICON \"vi-runtime.ico\"\r\n")
        .expect("write the runtime icon resource script");
    let rc = resource_compiler();
    let status = Command::new(&rc)
        .current_dir(&out)
        .args(["/nologo", "/fo", "vi-runtime.res", "vi-runtime.rc"])
        .status()
        .unwrap_or_else(|error| panic!("could not run {} to embed VI_RUNTIME_ICON: {error}", rc.display()));
    assert!(status.success(), "the Windows resource compiler failed: {status}");
    println!("cargo:rustc-link-arg-bins={}", out.join("vi-runtime.res").display());
}

fn resource_compiler() -> PathBuf {
    if let Some(path) = env::var_os("RC").filter(|path| !path.is_empty()) {
        return PathBuf::from(path);
    }
    if let Some(path) = env::var_os("WindowsSdkVerBinPath")
        .map(|bin| PathBuf::from(bin).join("x64/rc.exe"))
        .filter(|path| path.is_file())
    {
        return path;
    }
    if let Some(root) = env::var_os("ProgramFiles(x86)") {
        let bin = PathBuf::from(root).join("Windows Kits/10/bin");
        if let Some(path) = fs::read_dir(bin).into_iter().flatten().flatten()
            .map(|version| version.path().join("x64/rc.exe"))
            .filter(|path| path.is_file())
            .max()
        {
            return path;
        }
    }
    PathBuf::from("rc.exe")
}
