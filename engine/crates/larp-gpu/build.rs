//! Compiles D3D12 Memory Allocator and the layer's two C functions over it (`d3d12ma/`), for
//! `src/texheap.rs`. Only a Windows target has D3D12.

use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=d3d12ma");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    lemon_search();
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        // Avoid MSVC 17.10+ constexpr std::mutex ABI break (0xc0000005 in MSVCP140.dll!_Mtx_lock
        // on machines with Visual C++ Redistributable < 14.40).
        .define("_DISABLE_CONSTEXPR_MUTEX_CONSTRUCTOR", None)
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .warnings(false)
        .compile("larp_d3d12ma");
}

// Keep FXC as the portable path. A signed DXIL search shader is embedded when
// the build has DXC, with no external compiler dependency at runtime.
fn lemon_search() {
    const SOURCE: &str = "src/lemon_fg.hlsl";
    println!("cargo:rerun-if-changed={SOURCE}");
    println!("cargo:rerun-if-env-changed=DXC");
    println!("cargo:rerun-if-env-changed=WindowsSdkVerBinPath");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR")).join("lemon-search.dxil");
    fs::write(&output, []).expect("initialize optional Lemon shader output");
    let compiler = env::var_os("DXC").map(PathBuf::from).or_else(|| {
        let path = PathBuf::from(env::var_os("WindowsSdkVerBinPath")?).join("x64/dxc.exe");
        path.is_file().then_some(path)
    }).unwrap_or_else(|| PathBuf::from("dxc"));
    let succeeded = Command::new(compiler)
        .args(["-T", "cs_6_0", "-E", "Search", "-O3", "-WX", "-Qstrip_reflect", "-Fo"])
        .arg(&output)
        .arg(SOURCE)
        .output()
        .is_ok_and(|result| result.status.success());
    if !succeeded {
        fs::write(output, []).expect("fall back to the portable Lemon search");
    }
}
