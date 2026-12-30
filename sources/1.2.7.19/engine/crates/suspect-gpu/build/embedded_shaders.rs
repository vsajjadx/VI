//! Compiles the programs the engine carries inside itself, in place of one of the title's (`src/shader_replace/probe_resolve.rs`).
//! They are not files of the replacements' folder, so they change neither its listing nor what is kept by it.
//!
//! Both sizes of the host's view heap are compiled, and a compile that does not start, fails or leaves no container
//! fails the build: an engine without one of them would run the title's program on some cards and say nothing.
//!
//! The compiler is dxc, found as `apps/suspect/build.rs` finds it, with the flags it gives the replacements.

use std::path::{Path, PathBuf};
use std::process::Command;

const SOURCES: &str = "src/shader_replace/probe_resolve";
const PROGRAM: &str = "34fb51b8a0312e82.compute.hlsl";

/// What is compiled: the name in `OUT_DIR` and the definitions. The last one is for the tests alone.
const VARIANTS: [(&str, &[&str]); 3] = [
    ("probe_resolve.heap-1000000.dxil", &["-DSUSPECT_VIEW_HEAP_SIZE=1000000u"]),
    ("probe_resolve.heap-2097152.dxil", &["-DSUSPECT_VIEW_HEAP_SIZE=2097152u"]),
    ("probe_resolve.any-wave.dxil", &["-DSUSPECT_VIEW_HEAP_SIZE=1000000u", "-DSUSPECT_ANY_WAVE"]),
];

pub fn build() {
    println!("cargo:rerun-if-changed=build/embedded_shaders.rs");
    println!("cargo:rerun-if-changed={SOURCES}/{PROGRAM}");
    println!("cargo:rerun-if-changed={SOURCES}/view_heap_layout.hlsli");
    println!("cargo:rerun-if-env-changed=DXC");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    let dxc = dxc();
    for (name, defines) in VARIANTS {
        if let Err(why) = compile(&dxc, &Path::new(SOURCES).join(PROGRAM), &out.join(name), defines) {
            panic!("the engine's own shaders: {name}: {why}");
        }
    }
}

fn compile(dxc: &Path, from: &Path, to: &Path, defines: &[&str]) -> Result<(), String> {
    // Written beside the output and renamed: a failed compile leaves no half container behind.
    let part = to.with_extension("dxil.part");
    let run = Command::new(dxc)
        .args(["-nologo", "-T", "cs_6_6", "-E", "main", "-HV", "2021", "-O3", "-Gis", "-Qstrip_reflect", "-Qstrip_debug"])
        .args(defines)
        .arg(from)
        .arg("-Fo")
        .arg(&part)
        .output()
        .map_err(|e| format!("dxc ({}) did not start: {e}; name the compiler in DXC", dxc.display()))?;
    if !run.status.success() {
        return Err(format!("{}:\n{}", from.display(), String::from_utf8_lossy(&run.stderr)));
    }
    let made = std::fs::read(&part).map_err(|e| format!("{}: {e}", part.display()))?;
    if !made.starts_with(b"DXBC") {
        return Err(format!("{} is no container", part.display()));
    }
    std::fs::rename(&part, to).map_err(|e| format!("{}: {e}", to.display()))
}

/// The one `DXC` names, else on a Windows host the newest of the Windows Kits, else `dxc` on the path.
fn dxc() -> PathBuf {
    if let Some(named) = std::env::var_os("DXC").filter(|d| !d.is_empty()) {
        return named.into();
    }
    if cfg!(windows) {
        let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
        let newest = std::fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|version| version.path().join("x64").join("dxc.exe"))
            .filter(|exe| exe.is_file())
            .max();
        if let Some(newest) = newest {
            return newest;
        }
    }
    "dxc".into()
}