"""Refresh binaries in the verified rc.5 runtime package."""
import hashlib, json, shutil
from pathlib import Path

root = Path('pkg/VI')
(root / 'engine-files.sha256.json').unlink()

for name in ['GTA-VI.exe', 'VI-Settings.exe']:
    shutil.copy2(Path('launcher') / name, root / name)
shutil.copy2('launcher/bin/VI-Runner.exe', root / 'bin/VI-Runner.exe')

# Retire the other engine from the extracted baseline before packaging.
shutil.rmtree(root / 'bin/engines/vodka')
(root / 'VERSION.txt').write_bytes(b'1.2.7.16-tequila-preview\n')
shutil.copyfile('README.md', root / 'README.md')
# No shader sources changed. Keep the verified baseline DXIL independent
# of the local SDK compiler so cached pipelines have the same input.
# Preserve the tested runtime. Engine rebuilds are separate CI artifacts.
expected = json.loads(Path("docs/rc5-identity.json").read_text())["executable_sha256"]
engine = "bin/engines/tequila/tequila.exe"
if hashlib.sha256((root / engine).read_bytes()).hexdigest() != expected[engine]:
    raise RuntimeError("Unexpected Tequila baseline")

files = [{'path': p.relative_to(root).as_posix(), 'size': p.stat().st_size,
          'sha256': hashlib.sha256(p.read_bytes()).hexdigest()}
         for p in sorted(root.rglob('*'), key=lambda p: p.parts) if p.is_file()]
(root / 'engine-files.sha256.json').write_bytes(json.dumps(files, indent=1).encode('utf-8'))
