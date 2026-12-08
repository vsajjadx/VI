//! Compiles D3D12 Memory Allocator and the layer's two C functions over it (`d3d12ma/`), for
//! `src/texheap.rs`. Only a Windows target has D3D12.

fn main() {
    println!("cargo:rerun-if-changed=d3d12ma");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    ambient_shaders();
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include("d3d12ma")
        .file("d3d12ma/D3D12MemAlloc.cpp")
        .file("d3d12ma/shim.cpp")
        .warnings(false)
        .compile("larp_d3d12ma");
}


fn ambient_shaders() {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    println!("cargo:rerun-if-changed=src/vi_ambient.hlsl");
    println!("cargo:rerun-if-env-changed=DXC");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let compiler = std::env::var_os("DXC").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| {
        let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let mut found: Vec<_> = std::fs::read_dir(kits).into_iter().flatten().flatten()
            .map(|e| e.path().join("x64").join("dxc.exe")).filter(|p| p.is_file()).collect();
        found.sort();
        found.pop().unwrap_or_else(|| PathBuf::from("dxc"))
    });
    for (define, entry) in [("INIT", "init"), ("KEEP", "keep"), ("KEEP", "mean"),
        ("PLACE", "place"), ("GATHER", "gather"), ("RAISE", "raise")] {
        let dest = out.join(format!("vi_ambient_{entry}.dxil"));
        let result = Command::new(&compiler).args(["-nologo", "-T", "cs_6_0", "-E", entry,
            "-D", define, "-HV", "2021", "-O3", "-Qstrip_reflect", "-Qstrip_debug",
            "src/vi_ambient.hlsl", "-Fo"]).arg(&dest).output().expect("DXC for VI ambient lighting");
        assert!(result.status.success(), "VI ambient {entry}: {}", String::from_utf8_lossy(&result.stderr));
    }
}
