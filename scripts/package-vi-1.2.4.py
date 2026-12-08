"""Assemble a clean VI candidate from the verified 1.2.4 Windows release.

Use VI launchers exclusively. Do not copy upstream interactive configuration
scripts, game data, saves, machine-specific options, or third-party add-ons.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import shutil
import zipfile

UPSTREAM = "00af3db58c7dd218888584cac1f94c7232286f49"
ARCHIVE_HASH = "fedad17e1312dbd43ced5534c3f766c4b52fd7abc42a477ed6ff1cb60e022f67"
VERSION = "1.2.4.2"

def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--build", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--source", required=True)
    parser.add_argument("--sdl-archive", required=True, type=Path)
    a = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    out = a.output
    assert not out.exists(), "Use a fresh output directory"
    assert sha(a.archive) == ARCHIVE_HASH, "Official release archive hash mismatch"
    out.mkdir(parents=True)
    extracted = []
    skipped = []
    with zipfile.ZipFile(a.archive) as z:
        assert z.testzip() is None
        for info in z.infolist():
            if info.is_dir():
                continue
            p = PurePosixPath(info.filename)
            assert not p.is_absolute() and ".." not in p.parts and ":" not in info.filename
            assert p.parts[0] == "Larp"
            rel = "/".join(p.parts[1:])
            if not ((rel.startswith("bin/") and not rel.endswith(".ps1") and rel != "bin/larp.exe") or rel in ("LICENSE.txt","controls.example.ini")):
                skipped.append(rel)
                continue
            dst = out / rel
            assert not dst.exists(), f"Duplicate file {dst}"
            dst.parent.mkdir(parents=True,exist_ok=True)
            data = z.read(info)
            dst.write_bytes(data)
            extracted.append({"upstream":rel,"vi":rel,"sha256":hashlib.sha256(data).hexdigest()})
    assert len(list((out/"bin/shader-replace").rglob("*.dxil"))) == 174
    assert sha(a.sdl_archive)=="274a51d063f1e66dc4a529af80e52e5f9de382be3f045b84f0560d76b277f417"
    with zipfile.ZipFile(a.sdl_archive) as z:
        assert z.testzip() is None
        (out/"bin/SDL3.dll").write_bytes(z.read("SDL3.dll"))
        (out/"LICENSE-SDL3.txt").write_bytes(z.read("LICENSE.txt"))
    assert sha(out/"bin/SDL3.dll")=="6cffcf8abea2d0368ac7685e1e9bdf02a4f8d02bc33f623801f5898de70c9aa1"
    for name in ("VI-Settings.exe","GTA-VI.exe","bin/VI-Runner.exe","bin/VI-Engine.exe"):
        shutil.copy2(a.build/name,out/name)
    # Legacy entry points, if used, now open the same VI launcher/runtime.
    wrappers={
        "VI-Configure.cmd": 'start "" "%~dp0VI-Settings.exe"',
        "VI-Series-S.cmd": '"%~dp0GTA-VI.exe" --series-s %*',
        "VI-Series-X.cmd": '"%~dp0GTA-VI.exe" --series-x %*',
        "VI-Native-Configure.cmd": 'start "" "%~dp0VI-Settings.exe"',
        "VI-Native-Series-S.cmd": '"%~dp0GTA-VI.exe" --series-s %*',
        "VI-Native-Series-X.cmd": '"%~dp0GTA-VI.exe" --series-x %*',
    }
    for name,line in wrappers.items():
        (out/name).write_bytes(("@echo off\r\n"+line+"\r\n").encode("ascii"))
    for name in ("VI-Selected-Profile.ini","VI-Optional-Addons.txt"):
        shutil.copy2(root/"launcher"/name,out/name)
    for name in ("MENU-MIGRATION.json","QUALITY-PRESETS.json","F1-NATIVE-CONTROLS.json","PERFORMANCE-PORTS.md"):
        shutil.copy2(root/name,out/name)
    shutil.copy2(root/"engine/LICENSE",out/"LICENSE-VI-GPL-3.0.txt")
    (out/"README.txt").write_text(
        f"VI {VERSION} - integrated Windows NVIDIA candidate\n"
        "GPL-3.0-or-later; upstream LARP v1.2.4.\n"
        "Upstream: https://github.com/larpcity/larp/releases/tag/v1.2.4\n"
        f"Upstream commit: {UPSTREAM}\nVI source commit: {a.source}\n\n"
        "Use VI-Settings.exe or GTA-VI.exe. Both use the same settings.\n"
        "F1 is the only settings menu. F2 toggles frame generation.\n"
        "Vi Fg X2 (SDR, 2x; shadPS4 FSR 3.1.6-derived implementation) and hardware-supported native DLSS are the offered generators.\n"
        "All required application runtime DLLs are bundled; no runtime download workflow.\n"
        "F3/F6 toggle mouse capture; F9 is performance overlay; F10 is FPS.\n"
        "F11 and the upstream F10 settings popup are retired.\n"
        "Live settings remain in F1. Restart-only settings remain in VI Settings.\n"
        "Existing graphics keys are migrated to the 1.2.4 names.\n"
        "Keep the existing VI cache across upgrades; exact content keys and driver validation reject stale entries.\n"
        "Moving cache storage imports only local scoped PSO candidates and complete catalogs; no old readiness manifests.\n"
        "Do not replace save data. No game files or local add-ons are supplied.\n"
        "This candidate still requires real gameplay and lighting-regression tests.\n",
        encoding="utf-8")
    (out/"THIRD-PARTY-NOTICES.txt").write_text(
        "VI engine and source integration: GPL-3.0-or-later.\n"
        "Upstream source and copyright notices are preserved in the source archive.\n"
        "Microsoft DirectX, NVIDIA DLSS and AMD FidelityFX runtime files are\n"
        "unmodified files from the verified upstream Windows release; their own\n"
        "licenses and distribution terms apply independently of the source license.\n"
        "SDL 3.4.22 (zlib license): official libsdl-org/SDL release-3.4.22, see LICENSE-SDL3.txt.\n"
        "No third-party endorsement is implied.\n"
        "See the upstream release and source notices for provenance.\n",
        encoding="utf-8")
    (out/"BUILD.txt").write_text(
        f"VI {VERSION} / integrated candidate\nUpstream tag: v1.2.4\n"
        f"Upstream commit: {UPSTREAM}\nVI source commit: {a.source}\n"
        f"Upstream archive SHA256: {ARCHIVE_HASH}\n"
        f"Engine SHA256: {sha(out/'bin/VI-Engine.exe')}\n"
        "Status: compiled; real gameplay validation pending.\n",encoding="utf-8")
    (out/"VI-upstream-files.json").write_text(json.dumps({"included":extracted,"not_used":skipped},indent=2),encoding="utf-8")
    files=[{"path":p.relative_to(out).as_posix(),"bytes":p.stat().st_size,"sha256":sha(p)}
           for p in sorted(out.rglob("*")) if p.is_file()]
    (out/"vi-package.json").write_text(json.dumps(files,separators=(",",":")),encoding="utf-8")
    assert all(sha(out/x["path"]) == x["sha256"] for x in files)
    assert not any(p.name.lower() in ("larp.exe","game_scarlett_master.exe","xinput1_4.dll") for p in out.rglob("*"))
    print(f"PACKAGE_OK {len(files)} immutable files, {len(extracted)} unchanged upstream files, 174 DXIL shaders")
    print("ENGINE_SHA256", sha(out/"bin/VI-Engine.exe"))

if __name__ == "__main__":
    main()
