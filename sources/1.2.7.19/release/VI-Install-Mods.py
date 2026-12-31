"""Install verified optional VI add-ons from their authors' own archives.

No game content, saves, music, or third-party mod binaries are distributed by VI.
Run explicitly, only with the game closed. Python 3.11+.
"""
import argparse, hashlib, io, json, os, re, shutil, tempfile, urllib.request, zipfile
from pathlib import Path, PurePosixPath
from contextlib import ExitStack
HERE = Path(__file__).resolve().parent
AUDIO = {'.mp3','.wav','.ogg','.flac','.bank','.opus','.m4a','.aac','.wem','.xma','.awc'}
def sha(data): return hashlib.sha256(data).hexdigest()
def filehash(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def safe(root, rel):
    p=(root/rel).resolve()
    if not p.is_relative_to(root.resolve()) or PurePosixPath(rel).is_absolute() or '..' in PurePosixPath(rel).parts or ':' in rel or '\\' in rel:raise ValueError(rel)
    return p
def fetch(url, path, expected, offline):
    if not url.startswith(('https://github.com/','https://raw.githubusercontent.com/')):raise ValueError('Untrusted source')
    if path.is_file():
        if filehash(path)!=expected:raise ValueError('Bad cached file: '+str(path))
        return path
    if offline:raise FileNotFoundError(path)
    print('Downloading from author:',url,flush=True)
    path.parent.mkdir(parents=True,exist_ok=True)
    temp=path.with_suffix(path.suffix+'.tmp')
    with urllib.request.urlopen(urllib.request.Request(url,headers={'User-Agent':'VI verified optional addons'}),timeout=90) as r,temp.open('wb') as f:
        shutil.copyfileobj(r,f,1024*1024)
    if filehash(temp)!=expected:raise ValueError('Download hash mismatch: '+url)
    temp.replace(path)
    return path
def transform(data, kind):
    if kind=='dynamic':return data.replace(b'hud_key: string = "F1"',b'hud_key: string = "PAUSE"').replace(b'menu_key: string = "F3"',b'menu_key: string = "Z"')
    if kind=='fsd':return data.replace(b'load_num("menu_vk", 0x70',b'load_num("menu_vk", 0x24')
    if kind=='gyro':return data.decode().replace('check_updates = true','check_updates = false').encode('utf8')
    if kind=='wheel':
        s=data.decode('utf8');start=s.index('local ACTIONS = {');end=s.index('\n}',start)+2
        entries=[('VI settings','VI','F1',True,0),('FPS counter','VI','F10',True,0),('Trainer','VI Trainer','F3',False,4),('Mission replay','Mission Replay','F5',False,21),('Collectibles','Leonida','END',False,22),('Coil FSD','Coil','HOME',False,15),('Director','Director','F2',False,19),('Save manager','Save Manager','INSERT',False,29),('Euphoria','Euphoria','F8',False,32),('Canvas layout','CanvasAPI','F11',False,27),('Gyro settings','gVIro Aim','F4',False,30)]
        rows=['local ACTIONS = {']
        for title,mod,key,on,num in entries:rows.append(f'  {{ label = "{title}", mod = "{mod}", keys = {{ "{key}" }}, when = "any", icon = "fps", on = {str(on).lower()} }}, -- VI_MOD_{num:02d}')
        rows.append('}')
        return (s[:start]+'\n'.join(rows)+s[end:]).encode('utf8')
    raise ValueError(kind)
def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--ids',default='25-36',help='Comma-separated numbers/ranges, or all (verified automatic subset)')
    ap.add_argument('--cache',type=Path,default=HERE/'VI-Mods-Downloads')
    ap.add_argument('--target',type=Path,default=HERE,help='Folder containing VI-Settings.exe')
    ap.add_argument('--offline',action='store_true',help='Only use previously downloaded verified archives')
    args=ap.parse_args();target=args.target.resolve();cache=args.cache.resolve()
    if not (target/'VI-Settings.exe').is_file():raise SystemExit('Choose the folder containing VI-Settings.exe.')
    catalog=(HERE/'VI-Mods-Catalog.txt').read_bytes()
    recipe=json.loads((HERE/'VI-Mods-Sources.json').read_bytes())
    if sha(catalog)!=recipe['catalog_sha256']:raise ValueError('Catalog mismatch')
    expected={p:h for h,p in (line.split(' ',1) for line in catalog.decode().splitlines())}
    if args.ids=='all':ids=set(recipe['supported'])
    else:
        ids=set()
        for word in args.ids.split(','):
            pieces=word.strip().split('-')
            if len(pieces)==1:ids.add(f'{int(pieces[0]):02d}')
            elif len(pieces)==2:ids.update(f'{i:02d}' for i in range(int(pieces[0]),int(pieces[1])+1))
            else:raise ValueError(word)
    manual=ids-set(recipe['supported'])
    for mod in sorted(manual):print(f'{mod}: manual only: {recipe["manual"].get(mod,"not supported")}')
    ids &= set(recipe['supported']);ids.add('core')
    mods=target/'bin/VI-Mods'; library=mods/'library'
    old=mods/'catalog.txt'
    if old.exists() and old.read_bytes()!=catalog:
        raise SystemExit('Existing library catalog differs. Back it up and install the matching VI update first.')
    staged=Path(tempfile.mkdtemp(prefix='vi-mods-stage-',dir=target))
    try:
        with ExitStack() as stack:
            zips={}; nested={}
            for mod in sorted(ids):
                paths=recipe['supported'][mod]
                for rel in paths:
                    if Path(rel).suffix.lower() in AUDIO:raise ValueError('Audio excluded: '+rel)
                    dest=safe(library,rel)
                    if dest.is_file() and filehash(dest)==expected[rel]:continue
                    if dest.exists():raise ValueError('Existing custom file: '+str(dest))
                    item=recipe['files'][rel]
                    if 'text' in item:data=item['text'].encode('utf8')
                    elif 'raw' in item:
                        cached=fetch(item['raw'],cache/'raw'/item['sha256'],item['sha256'],args.offline)
                        data=cached.read_bytes()
                    else:
                        key=item['archive'];asset=recipe['assets'][key]
                        if key not in zips:
                            local=cache/key
                            if not local.is_file():local=cache/(asset['sha256'][:12]+'-'+asset['filename'])
                            path=fetch(asset['url'],local,asset['sha256'],args.offline)
                            zips[key]=stack.enter_context(zipfile.ZipFile(path))
                        z=zips[key]
                        if item['nested']:
                            pair=(key,item['nested'])
                            if pair not in nested:nested[pair]=stack.enter_context(zipfile.ZipFile(io.BytesIO(z.read(item['nested']))))
                            z=nested[pair]
                        if Path(item['member']).suffix.lower() in AUDIO:raise ValueError('Audio excluded')
                        data=z.read(item['member'])
                    if item.get('transform'):data=transform(data,item['transform'])
                    if sha(data)!=expected[rel]:raise ValueError('Prepared file hash mismatch: '+rel)
                    output=safe(staged,rel);output.parent.mkdir(parents=True,exist_ok=True);output.write_bytes(data)
                print(f'{mod}: verified {len(paths)} files',flush=True)
        # Publish only fully verified files. Never overwrite custom existing files.
        for mod in sorted(ids):
            for rel in recipe['supported'][mod]:
                src=safe(staged,rel);dest=safe(library,rel)
                if src.exists():
                    if dest.exists():raise ValueError('File changed while preparing: '+rel)
                    dest.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(src,dest)
                if not dest.is_file() or filehash(dest)!=expected[rel]:raise ValueError(rel)
        mods.mkdir(parents=True,exist_ok=True)
        if not old.exists():old.write_bytes(catalog)
        print('Ready. Select the installed optional mods in VI Settings. Manual-only mods need the author/local instructions.')
    finally:
        # Removed only the newly created staging directory, never the installed game or user data.
        shutil.rmtree(staged)
if __name__=='__main__': main()
