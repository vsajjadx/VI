"""Stage only the audited GPL shader compiler source from the pinned upstream tree."""

import argparse
import io
from pathlib import Path, PurePosixPath
import re
import shutil
import subprocess
import zipfile


REV = "a7d321b149a42af233d7487b9656e1b61d27857b"
CRATE = PurePosixPath("crates/darner-shader")
TOOLS = Path(__file__).resolve().parent


def substitute(text, pattern, replacement):
    result, count = re.subn(pattern, replacement, text, count=1)
    if count != 1:
        raise ValueError(f"unrecognised compiler source near {pattern}")
    return result


def modify_emitter(path):
    code = path.read_text(encoding="utf-8")
    code = substitute(code, r"(?m)^mod water_tile_append;\n", "")
    code = substitute(code, r"(?ms)^    if lower::host_max_wave\(\) == 32 && c.digest == water_tile_append::CONTAINER_ID \{.*?^    \}\n", "")
    code = substitute(code, r"(?m)^    let mut native = crate::native_programs", "    let native = crate::native_programs")
    code = substitute(code, r"(?ms)^fn known_write_only_kernel\(.*?^\}", "fn known_write_only_kernel(_: [u8; 16]) -> bool { false }")
    code = substitute(code, r"(?ms)^fn wide_by_default\(.*?^\}", "fn wide_by_default(_: &[u8; 16], _: u32) -> bool { false }")
    code = substitute(code, r"(?ms)^        let water_portals = .*?&& threads == 64;", "        let water_portals = false;")
    code = substitute(code, r"(?ms)^        let defrag_off = .*?^                \];", "        let defrag = false;")
    code = substitute(code, r"(?ms)^    // `DARNER_FOLD_DUMP=.*?^    let p = crate::spill::build\(&f\)\?;", "    let p = crate::spill::build(&f)?;")
    code += """
/// translate a single console wave without program-specific patches.
pub fn translate_folded_compute(bytes: &[u8]) -> Result<HostShader, ShaderError> {
    let c = Container::parse(bytes)?;
    let code = c.part(FourCC::DXIL).or(c.part(FourCC::ACCC))
        .ok_or(ShaderError::Malformed("no native shader part"))?;
    let mut programs = crate::native_programs(code.data)?.into_iter().filter(|native| {
        native.stage == HwStage::Cs && native.wave64
            && matches!(native.io, crate::native::StageIo::Cs(cs)
                if cs.threads.iter().product::<u32>() == 64)
    });
    let native = programs.next().ok_or(ShaderError::Malformed("one console compute wave required"))?;
    if programs.next().is_some() {
        return Err(ShaderError::Malformed("ambiguous compute container"));
    }
    folded(&c, &native, false)
}
"""
    path.write_text(code, encoding="utf-8")


def modify_lowerer(path):
    code = path.read_text(encoding="utf-8")
    code = substitute(code, r"(?ms)^pub\(super\) fn lower_container\(.*?^\}",
                      "pub(super) fn lower_container(parts: &Parts, _: [u8; 16]) -> Result<Lowered, ShaderError> { lower(parts) }")
    path.write_text(code, encoding="utf-8")


def stage(upstream, output):
    if any((parent / marker).exists() for parent in (output, *output.parents)
           for marker in (".vi-root", ".victory-root", ".darner-root")):
        raise ValueError("the staged compiler must be outside the VI repository")
    data = subprocess.check_output(
        ["git", "-C", str(upstream), "archive", "--format=zip", REV, str(CRATE), "LICENSE", "CREDITS.md"]
    )
    output.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        for record in archive.infolist():
            name = PurePosixPath(record.filename)
            if record.is_dir() or name.suffix not in {".rs", ".toml", ".md"} and name.name != "LICENSE":
                continue
            if name.name in {"LICENSE", "CREDITS.md"}:
                path = output / name.name
            else:
                relative = name.relative_to(CRATE)
                if relative.parts[0] == "benches" or relative.name.endswith("_tests.rs") or relative.name == "water_tile_append.rs":
                    continue
                path = output / "upstream/darner-shader" / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(archive.read(record))

    donor_manifest = output / "upstream/darner-shader/Cargo.toml"
    cargo = donor_manifest.read_text(encoding="utf-8")
    cargo = substitute(cargo, r"(?ms)^\[\[bench\]\].*?(?=^\[)", "")
    donor_manifest.write_text(cargo, encoding="utf-8")

    emitter = output / "upstream/darner-shader/src/emit"
    modify_emitter(emitter / "mod.rs")
    modify_lowerer(emitter / "lower.rs")
    hex_table = re.compile(r"(?:0x[0-9a-f]{2}\s*,\s*){15}0x[0-9a-f]{2}", re.I)
    for path in (output / "upstream").rglob("*.rs"):
        # the validator alone contains Windows COM interface GUIDs.
        if path.name != "validator.rs" and hex_table.search(path.read_text(encoding="utf-8")):
            raise ValueError(f"unexpected source identifier table remains in {path.name}")

    shutil.copyfile(TOOLS / "Cargo.toml", output / "Cargo.toml")
    shutil.copytree(TOOLS / "src", output / "src", dirs_exist_ok=True)
    if (TOOLS / "Cargo.lock").exists():
        shutil.copyfile(TOOLS / "Cargo.lock", output / "Cargo.lock")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--upstream", type=Path, required=True, help="checkout with the pinned Darner commit")
    parser.add_argument("--output", type=Path, required=True, help="independent build directory")
    args = parser.parse_args()
    stage(args.upstream.resolve(strict=True), args.output.resolve())
