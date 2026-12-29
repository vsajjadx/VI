"""Assemble the two-engine offline package from the 1.2.7.15 offline package and new builds."""
import hashlib, json, os, shutil
from pathlib import Path

root = Path('pkg/VI')

# Current VI and everything only it used. bin/dlss, fsr and xess stay: the launcher checks them.
for rel in ['bin/VI-Engine.exe', 'bin/runtimes', 'bin/shader-replace', 'bin/streamline', 'bin/D3D12',
            'bin/engines/tequila/Tequila-Launcher.exe', 'VI-Native-Configure.cmd', 'VI-Native-Series-S.cmd',
            'VI-Native-Series-X.cmd', 'VI-Engine-Origin.json', 'vi-package.json', 'engine-files.sha256.json',
            'engine-manifest.json', 'STAGING-REPORT.json', 'runtime-verification.json', 'SOURCE-IDENTITY.json',
            'Validate-VI-OfflinePackage.ps1', 'VI-upstream-files.json', 'README-THREE-ENGINES.md', 'README.txt',
            'Vi-README.md', 'INSTALL.md', 'INSTALL-fa.md', 'BUILD.txt', 'RELEASE-NOTES.md', 'MENU-MIGRATION.json']:
    path = root / rel
    if path.is_dir(): shutil.rmtree(path)
    elif path.exists(): path.unlink()

for name in ['GTA-VI.exe', 'VI-Settings.exe']:
    shutil.copy2(Path('launcher') / name, root / name)
shutil.copy2('launcher/bin/VI-Runner.exe', root / 'bin/VI-Runner.exe')

for engine in ['vodka', 'tequila']:
    built, target, settings = Path('built') / engine, root / 'bin/engines' / engine, Path('rc1/bin/engines') / engine
    shutil.copy2(built / f'{engine}.exe', target / f'{engine}.exe')
    shutil.rmtree(target / 'shader-replace')
    shutil.copytree(built / 'shader-replace', target / 'shader-replace')
    shutil.copy2(settings / 'settings-keys.json', target / 'settings-keys.json')
    schema = json.loads((settings / 'settings-schema.json').read_text(encoding='utf-8-sig'))
    generator = next(s for s in schema['settings'] if s['key'] == 'frame_generator')
    if 'lemon' not in generator['choices']:
        generator['choices'].insert(generator['choices'].index('fsr') + 1, 'lemon')
    generation = next(s for s in schema['settings'] if s['key'] == 'frame_generation')
    if '6x' not in generation['choices']:
        generation['choices'].append('6x')
    (target / 'settings-schema.json').write_text(json.dumps(schema, indent=2), encoding='utf-8')

(root / 'VERSION.txt').write_text('1.2.7.16-rc.4\n', encoding='utf-8')
shutil.copy2('.github/release-rc4.md', root / 'README.md')

files = [{'path': p.relative_to(root).as_posix(), 'size': p.stat().st_size,
          'sha256': hashlib.sha256(p.read_bytes()).hexdigest()}
         for p in sorted(root.rglob('*')) if p.is_file()]
(root / 'engine-files.sha256.json').write_text(json.dumps(files, indent=1), encoding='utf-8')
