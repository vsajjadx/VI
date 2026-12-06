from pathlib import Path, PurePosixPath
import hashlib, json, shutil, sys, zipfile

ZIP_SHA = "07b2714965ba22cd8380d6c37f1d84743de2919976a6185d3be79d4a0a95bfd2"
EXE_SHA = "8750a433b0a6b7b1a24f8a7018af4ca3f3584f69a8a2834fe90326324d1951de"
SOURCE_COMMIT = "05e5f00aa226cfe34a59321f898fce24e9fbbc67"
SOURCE_TREE = "c5ec5774e924a6b626b48b951087e17d743120cf"
NAME = "larp-v1.2.0-windows-FULL.zip"

def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def inventory(root):
    return {f.relative_to(root).as_posix(): {"bytes": f.stat().st_size, "sha256": sha(f)}
            for f in sorted(root.rglob("*")) if f.is_file()}

def package_root(folder):
    engines = [p for p in folder.rglob("larp.exe") if p.parent.name.lower() == "bin"]
    assert len(engines) == 1, engines
    root = engines[0].parent.parent
    for name in ("configure.cmd", "series-s.cmd", "series-x.cmd", "bin/larp.exe"):
        assert (root / name).is_file(), name
    for name in ("dlss", "fsr", "D3D12", "shader-replace"):
        assert any(p.is_file() for p in (root / "bin" / name).rglob("*")), name
    for name in ("nvngx_dlss.dll", "amd_fidelityfx_loader_dx12.dll",
                 "amd_fidelityfx_framegeneration_dx12.dll", "D3D12Core.dll"):
        assert any(p.is_file() for p in (root / "bin").rglob(name)), name
    assert not list(folder.rglob("game_scarlett_master.exe")), "unexpected game file"
    return root

def verify_official(out):
    archive = out / NAME
    assert archive.stat().st_size == 133344743
    assert sha(archive) == ZIP_SHA
    extracted = out / "official-tree"
    assert not extracted.exists()
    with zipfile.ZipFile(archive) as z:
        names = set()
        for item in z.infolist():
            name = item.filename
            p = PurePosixPath(name)
            assert not p.is_absolute() and ".." not in p.parts
            assert "\\" not in name and ":" not in name
            assert name.casefold() not in names, name
            names.add(name.casefold())
            assert (item.external_attr >> 16) & 0o170000 != 0o120000
        assert z.testzip() is None
        z.extractall(extracted)
    root = package_root(extracted)
    assert sha(root / "bin/larp.exe") == EXE_SHA
    dxil = list((root / "bin/shader-replace").rglob("*.dxil"))
    assert len(dxil) == 174, len(dxil)
    manifest = {"upstream_commit": SOURCE_COMMIT, "upstream_tree": SOURCE_TREE,
                "archive_sha256": ZIP_SHA, "engine_sha256": EXE_SHA,
                "files": inventory(extracted)}
    (out / "official-verification.json").write_text(json.dumps(manifest, indent=2))
    print("OFFICIAL_FULL_VERIFIED", len(manifest["files"]), "DXIL", len(dxil))

def package_build(out, source):
    original = out / "official-tree"
    original_root = package_root(original)
    assert sha(original_root / "bin/larp.exe") == EXE_SHA
    rebuilt = out / "rebuilt-tree"
    shutil.copytree(original, rebuilt)
    root = package_root(rebuilt)
    engine = source / "target/release/larp.exe"
    shaders = source / "target/shader-replace"
    assert engine.is_file() and engine.stat().st_size > 1000000
    assert shaders.is_dir()
    original_shaders = inventory(original_root / "bin/shader-replace")
    new_shaders = inventory(shaders)
    assert set(original_shaders) <= set(new_shaders), sorted(set(original_shaders)-set(new_shaders))
    assert len([n for n in new_shaders if n.endswith(".dxil")]) >= 174
    shutil.copy2(engine, root / "bin/larp.exe")
    shutil.copytree(shaders, root / "bin/shader-replace", dirs_exist_ok=True)
    before, after = inventory(original), inventory(rebuilt)
    assert set(before) <= set(after), "missing original runtime file"
    prefix = root.relative_to(rebuilt).as_posix()
    prefix = "" if prefix == "." else prefix + "/"
    for name, old in before.items():
        if name != prefix + "bin/larp.exe" and not name.startswith(prefix + "bin/shader-replace/"):
            assert after[name] == old, name
    archive = out / "VI-Larp-v1.2.0-Windows-FULL-Rebuilt.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=5) as z:
        for name in sorted(after):
            z.write(rebuilt / name, name)
    with zipfile.ZipFile(archive) as z:
        assert set(z.namelist()) == set(after)
        for name, record in after.items():
            assert hashlib.sha256(z.read(name)).hexdigest() == record["sha256"], name
    receipt = {"upstream_commit": SOURCE_COMMIT, "upstream_tree": SOURCE_TREE,
               "engine_sha256": sha(engine), "archive_sha256": sha(archive),
               "original_file_count": len(before), "rebuilt_file_count": len(after),
               "files": after, "gameplay_tested": False}
    (out / "rebuilt-verification.json").write_text(json.dumps(receipt, indent=2))
    print("SOURCE_BUILD_FULL_VERIFIED", len(after), "engine", receipt["engine_sha256"])

if __name__ == "__main__":
    mode, out = sys.argv[1], Path(sys.argv[2]).resolve()
    if mode == "official":
        verify_official(out)
    elif mode == "rebuilt":
        package_build(out, Path(sys.argv[3]).resolve())
    else:
        raise SystemExit("unknown mode")
