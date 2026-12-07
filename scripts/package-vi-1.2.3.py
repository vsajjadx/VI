"""Package the verified complete upstream runtime with the VI integration."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import shutil
import zipfile

UPSTREAM = "eb85fe362f24b4c7379e20e68ad657e33910d0b6"
ARCHIVE_HASH = "fe327978f17801c4fb8e0afb344db21d95fe9382c462578db70c8adf6fd37449"
ENGINE_HASH = "7f8b3a5d0e84d1d990cdd184ba95ffa207a73ffe53c0cfc7f81663567c301607"

def sha(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def inventory(root):
    return [{"path": p.relative_to(root).as_posix(), "bytes": p.stat().st_size,
             "sha256": sha(p)} for p in sorted(root.rglob("*")) if p.is_file()]

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--archive", required=True, type=Path)
    parser.add_argument("--engine", required=True, type=Path)
    parser.add_argument("--launchers", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    a = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    out = a.output
    assert not out.exists(), "Use a fresh output directory"
    assert sha(a.archive) == ARCHIVE_HASH, "Official archive checksum mismatch"
    mapping = {
        "bin/larp.exe": "bin/VI-Engine.exe",
        "bin/configure.ps1": "bin/VI-Native-Configure.ps1",
        "bin/launch.ps1": "bin/VI-Native-Launch.ps1",
        "configure.cmd": "VI-Native-Configure.cmd",
        "series-s.cmd": "VI-Native-Series-S.cmd",
        "series-x.cmd": "VI-Native-Series-X.cmd",
    }
    extracted = []
    with zipfile.ZipFile(a.archive) as z:
        assert z.testzip() is None
        for info in z.infolist():
            if info.is_dir():
                continue
            p = PurePosixPath(info.filename)
            assert not p.is_absolute() and ".." not in p.parts and ":" not in info.filename
            assert p.parts[0] == "Larp"
            rel = "/".join(p.parts[1:])
            dst = out / mapping.get(rel, rel)
            assert not dst.exists(), f"Duplicate file: {dst}"
            dst.parent.mkdir(parents=True, exist_ok=True)
            data = z.read(info)
            if rel == "bin/larp.exe":
                assert hashlib.sha256(data).hexdigest() == ENGINE_HASH
                data = a.engine.read_bytes()
            elif rel.endswith((".cmd", ".ps1", ".bat", ".txt", ".ini")):
                try:
                    t = data.decode("utf-8-sig")
                except UnicodeError:
                    t = data.decode("cp1252")
                # Source attribution, original URLs and internal compatibility keys stay intact.
                for src, dstname in sorted(mapping.items(), key=lambda e:-len(e[0])):
                    t = t.replace(src.replace("/", "\\"), dstname.replace("/", "\\"))
                    t = t.replace(PurePosixPath(src).name, PurePosixPath(dstname).name)
                t = t.replace('"Larp"','"VI"').replace("F10  settings menu","F11  native settings menu")
                t = t.replace("F10 -> Frame generator","F11 -> Frame generator")
                if rel == "bin/launch.ps1":
                    t = t.replace("$env:LARP_DATA_DIR = Join-Path $here 'data'",
                        "$env:LARP_DATA_DIR = Join-Path $here 'data'\n$env:LARP_VI_LIVE_FILE = Join-Path $env:LARP_DATA_DIR 'vi-live-settings.txt'\n$env:LARP_CONTROLS_INI = Join-Path $env:LARP_DATA_DIR 'vi-controls.ini'")
                data = t.encode("utf-8")
            dst.write_bytes(data)
            extracted.append({"upstream": rel, "vi": dst.relative_to(out).as_posix()})
    assert len(extracted) == 265, len(extracted)
    assert len(list((out/"bin/shader-replace").rglob("*.dxil"))) == 174
    for name in ("VI-Settings.exe", "GTA-VI.exe", "bin/VI-Runner.exe"):
        shutil.copy2(a.launchers/name,out/name)
    # Both profiles use the SAME launcher/runtime/settings. The complete native
    # script entry points remain available for independent diagnostic use.
    for name, line in (
        ("VI-Configure.cmd",'start "" "%~dp0VI-Settings.exe"'),
        ("VI-Series-S.cmd",'"%~dp0GTA-VI.exe" --series-s %*'),
        ("VI-Series-X.cmd",'"%~dp0GTA-VI.exe" --series-x %*'),
    ):
        (out/name).write_bytes(("@echo off\r\n"+line+"\r\n").encode("ascii"))
    shutil.copy2(root/"engine/LICENSE",out/"LICENSE.txt")
    for name in ("VI-Selected-Profile.ini", "VI-Optional-Addons.txt"):
        shutil.copy2(root/"launcher"/name, out/name)
    (out/"README.txt").write_text(
        "VI 1.2.3.2 - Complete Windows NVIDIA runtime\n"
        "GPL-3.0-or-later. Based on the complete official Larp v1.2.3 release.\n"
        "Original project: https://github.com/larpcity/larp\n"
        "Source: https://github.com/vsajjadx/VI/tree/vi-v1.2.3-full\n"
        "Upstream commit: "+UPSTREAM+"\n\n"
        "Open VI-Settings.exe to select your own game files and configure VI.\n"
        "GTA-VI.exe launches using the same settings. VI-Series-S/X.cmd override the profile.\n"
        "F1: VI live settings; F2: frame generation; F3/F6: mouse capture;\n"
        "F9: native performance overlay; F10: FPS; F11: full native settings.\n"
        "The original native script entry points remain under VI-Native-*.\n"
        "Use an isolated cache for this engine. First startup may compile shaders.\n"
        "Do not replace an older installation's saves or cache without a backup.\n"
        "No game files are included. User-supplied game data is required.\n"
        "All original runtime dependencies and replacement shaders are retained.\n"
        "Selected NVIDIA defaults: Series X, 1080p, DLAA, FSR 2x, Reflex Boost, uncapped (1000), 8 ms late pipeline wait, 5000 MB streaming.\n"
        "The selected graphics INI seeds fresh installations; existing settings and saves are preserved.\n"
        "The audited local Series X layout supports explicit 1920x1080 only.\n"
        "See VI-Optional-Addons.txt for third-party add-on licensing and compatibility limitations.\n"
        "Old experimental renderer and PSO patches have not been ported.\n",
        encoding="utf-8")
    (out/"BUILD.txt").write_text(
        "VI 1.2.3.2 / FULL Windows NVIDIA\n"
        "Upstream source: "+UPSTREAM+"\n"
        "Upstream archive SHA256: "+ARCHIVE_HASH+"\n"
        "VI-Engine.exe SHA256: "+sha(out/"bin/VI-Engine.exe")+"\n",encoding="utf-8")
    (out/"VI-upstream-files.json").write_text(json.dumps(extracted,indent=2),encoding="utf-8")
    # Mutable settings are deliberately excluded from runtime integrity checks.
    files=[f for f in inventory(out) if f["path"]!="options.ini"]
    (out/"vi-package.json").write_text(json.dumps(files,separators=(",",":")),encoding="utf-8")
    assert not any(p.name.lower()=="larp.exe" for p in out.rglob("*"))
    for entry in files:
        assert sha(out/entry["path"]) == entry["sha256"]
    print(f"PACKAGE_OK: {len(extracted)} upstream files; {len(files)} verified immutable files; 174 DXIL shaders")
    print("ENGINE_SHA256",sha(out/"bin/VI-Engine.exe"))

if __name__ == "__main__":
    main()
