"""Refresh binaries in the verified rc.5 runtime package."""
import hashlib, json, shutil
from pathlib import Path

root = Path('pkg/VI')
(root / 'engine-files.sha256.json').unlink()

for name in ['GTA-VI.exe', 'VI-Settings.exe']:
    shutil.copy2(Path('launcher') / name, root / name)
shutil.copy2('launcher/bin/VI-Runner.exe', root / 'bin/VI-Runner.exe')

for engine in ['vodka', 'tequila']:
    built, target = Path('built') / engine, root / 'bin/engines' / engine
    shutil.copy2(built / f'{engine}.exe', target / f'{engine}.exe')
    shutil.rmtree(target / 'shader-replace')
    shutil.copytree(built / 'shader-replace', target / 'shader-replace')

files = [{'path': p.relative_to(root).as_posix(), 'size': p.stat().st_size,
          'sha256': hashlib.sha256(p.read_bytes()).hexdigest()}
         for p in sorted(root.rglob('*'), key=lambda p: p.parts) if p.is_file()]
(root / 'engine-files.sha256.json').write_bytes(json.dumps(files, indent=1).encode('utf-8'))
