"""Assemble the VI Windows distribution from the recorded runtime inventory."""
import argparse
import hashlib
import json
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
IDENTITY = json.loads((ROOT / "SOURCE-IDENTITY.json").read_bytes())
SOURCE = ROOT / IDENTITY["source"]
VERSION = IDENTITY["version"]
INVENTORY = json.loads((ROOT / IDENTITY["installed_manifest"]).read_bytes())
PREFIX = "bin/engines/vi/"
NAME = f"VI-{VERSION}-Windows-x64.zip"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(obj):
    return (json.dumps(obj, indent=2) + "\n").encode()


def assemble(installation, output, built=None):
    payload = {}
    for item in INVENTORY:
        key = item["path"]
        parts = PurePosixPath(key).parts
        if not parts or key.startswith("/") or ".." in parts or ":" in key or "\\" in key or key in payload:
            raise ValueError(key)
        path = (installation / key).resolve()
        if not path.is_relative_to(installation):
            raise ValueError(key)
        if key in {"README.md", "VI-Optional-Addons.txt", PREFIX + "SOURCE.txt"}:
            continue  # Use the portable copies from this source snapshot.
        data = path.read_bytes()
        if len(data) != item["size"] or digest(data) != item["sha256"]:
            raise ValueError("Unexpected runtime file " + key)
        payload[key] = data
    for file in ("settings-schema.json", "settings-keys.json"):
        catalog = (SOURCE / "catalog" / file).read_bytes()
        if built:
            # A rebuilt launcher must ship with the settings it was built for.
            payload[PREFIX + file] = catalog
        elif payload[PREFIX + file] != catalog:
            raise ValueError(file)
    if built:
        for key in IDENTITY["executable_sha256"]:
            payload[key] = (built / key).read_bytes()
        for key in ("VI-Native.json", "engine-manifest.json"):
            doc = json.loads(payload[key])
            renderer = payload[PREFIX + "VI-RenderDX12.exe"]
            if key == "VI-Native.json":
                doc.update(engine_sha256=digest(renderer), engine_bytes=len(renderer))
            else:
                doc["engines"][0]["sha256"] = digest(renderer)
            payload[key] = encode(doc)
    else:
        for key, expected in IDENTITY["executable_sha256"].items():
            if digest(payload[key]) != expected:
                raise ValueError(key)
    payload[PREFIX + "SOURCE.txt"] = (
        f"VI {VERSION} for Windows x64, GPL-3.0-or-later\n"
        f"Source https://github.com/vsajjadx/VI/tree/v{VERSION}/{IDENTITY['source']}\n"
        "Based on Suspect Classic 3.0.0, commit 06d2d9e2. See NOTICE.md and LICENSE.\n"
    ).encode()
    payload["VI-First-Run.cmd"] = (SOURCE / "release/VI-First-Run.cmd").read_bytes()
    payload["README.md"] = (ROOT / IDENTITY.get("packaged_readme", "README.md")).read_text(encoding="utf8").encode()
    payload["VI-Optional-Addons.txt"] = (SOURCE / "release/VI-Optional-Addons.txt").read_bytes()
    entries = [dict(path=name, size=len(data), sha256=digest(data)) for name, data in sorted(payload.items())]
    payload["engine-files.sha256.json"] = encode(entries)
    payload["vi-package.json"] = encode([dict(path=i["path"], bytes=i["size"], sha256=i["sha256"]) for i in entries])
    output.mkdir(exist_ok=True, parents=True)
    archive = output / NAME
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=5) as z:
        for name, data in sorted(payload.items()):
            info = zipfile.ZipInfo("VI/" + name, (2026, 12, 30, 0, 0, 0))
            z.writestr(info, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=5)
    with zipfile.ZipFile(archive) as z:
        if len(z.namelist()) != len(payload):
            raise ValueError("Unexpected archive entry count")
        for path, data in payload.items():
            if z.read("VI/" + path) != data:
                raise ValueError(path)
    sha = digest(archive.read_bytes())
    (output / (NAME + ".sha256")).write_bytes(f"{sha}  {NAME}\n".encode())
    print(archive, len(payload), "files verified", sha)


if __name__ == "__main__":
    cli = argparse.ArgumentParser()
    cli.add_argument("runtime", type=Path)
    cli.add_argument("output", type=Path)
    cli.add_argument("--built", type=Path, help="Replace executables with a local rebuild")
    args = cli.parse_args()
    assemble(args.runtime.resolve(), args.output.resolve(), args.built)
