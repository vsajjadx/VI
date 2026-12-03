"""Reconstruct the VI engine source and verify every file before writing it."""
import argparse
import hashlib
import io
import json
import ntpath
import tempfile
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath, PureWindowsPath


BASE_URL = "https://github.com/vsajjadx/VI/releases/download/v0.2.15.1/VI-Engine-Source.zip"
BASE_SHA256 = "dedf40a73c9b1710f278eca070ce5723089436a5cd3c805746a195829b915223"
ARCHIVE_LIMIT = 8 * 1024 * 1024
SOURCE_LIMIT = 24 * 1024 * 1024


def safe_name(name):
    p = PurePosixPath(name)
    reserved = getattr(ntpath, "isreserved", lambda part: PureWindowsPath(part).is_reserved())
    if (p.is_absolute() or p.as_posix() != name or not p.parts or
            any(part == ".." or "\\" in part or ":" in part for part in p.parts) or
            any(reserved(part) for part in p.parts)):
        raise ValueError(f"invalid source path {name!r}")
    return name


def original(base):
    if base:
        source = base.open("rb")
    else:
        source = urllib.request.urlopen(BASE_URL, timeout=60)
    with source:
        data = source.read(ARCHIVE_LIMIT + 1)
    if len(data) > ARCHIVE_LIMIT or hashlib.sha256(data).hexdigest() != BASE_SHA256:
        raise ValueError("the base archive differs from the published v0.2.15.1 engine source")
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        entries = [item for item in archive.infolist() if not item.is_dir()]
        if len(entries) != 314 or sum(item.file_size for item in entries) > SOURCE_LIMIT:
            raise ValueError("unexpected source archive inventory")
        return {safe_name(item.filename): archive.read(item) for item in entries}


def prepare(base, destination):
    destination = destination.resolve()
    if destination.exists():
        raise FileExistsError(f"choose a new output directory: {destination}")
    files = original(base)
    patch = json.loads(Path(__file__).with_name("changes.json").read_text(encoding="utf-8"))
    for name, changes in patch["edits"].items():
        safe_name(name)
        lines = files.get(name, b"").decode("utf-8").splitlines(keepends=True)
        last = len(lines)
        for start, end, replacement in reversed(changes):
            if not 0 <= start <= end <= last:
                raise ValueError(f"invalid change range in {name}")
            lines[start:end] = replacement
            last = start
        files[name] = "".join(lines).encode("utf-8")
    digest = hashlib.sha256()
    for name, data in sorted(files.items()):
        digest.update(name.encode("utf-8") + b"\0" + hashlib.sha256(data).digest())
    if len(files) != 316 or digest.hexdigest() != patch["tree_sha256"]:
        raise ValueError("reconstructed source failed verification")

    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as temp:
        output = Path(temp) / "engine"
        for name, data in files.items():
            path = output / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        output.rename(destination)
    print(f"{len(files)} verified files at {destination}\nSHA-256 tree {digest.hexdigest()}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", type=Path, help="already downloaded v0.2.15.1 engine source ZIP")
    parser.add_argument("--output", required=True, type=Path, help="new directory for the complete source")
    args = parser.parse_args()
    prepare(args.base, args.output)
