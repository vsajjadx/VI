"""Install verified optional VI add-ons from their authors' own archives.

No game content, saves, music, or third-party mod binaries are distributed by VI.
Run explicitly, only with the game closed. Python 3.11+.
"""
import argparse, hashlib, io, json, os, re, shutil, tempfile, urllib.request, zipfile
from pathlib import Path, PurePosixPath
from contextlib import ExitStack
HERE = Path(__file__).resolve().parent
AUDIO = {'.mp3','.wav','.ogg','.flac','.bank','.opus','.m4a','.aac','.wem','.xma','.awc','.mp4','.webm','.avi','.mov','.wma','.mid','.midi'}
def sha(data): return hashlib.sha256(data).hexdigest()
def filehash(p):
    with p.open('rb') as f:return hashlib.file_digest(f,'sha256').hexdigest()
def safe(root, rel):
    p=(root/rel).resolve()
    if not p.is_relative_to(root.resolve()) or PurePosixPath(rel).is_absolute() or '..' in PurePosixPath(rel).parts or ':' in rel or '\\' in rel:raise ValueError(rel)
    return p
def fetch(url, path, expected, offline):
    if not (url.startswith(('https://github.com/','https://raw.githubusercontent.com/','https://git.gtahub.st/')) or url=='https://vicemods.net/mods/immersive-waiting/download/1264'):raise ValueError('Untrusted source')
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
class RangeReader(io.RawIOBase):
    """Fetch only ZIP index and requested compressed members. Never fall back to a full download."""
    def __init__(self, asset, cache, offline):
        if not asset['url'].startswith(('https://github.com/','https://raw.githubusercontent.com/')):raise ValueError('Untrusted range source')
        self.asset=asset;self.cache=cache;self.offline=offline;self.pos=0;self.ranges=[]
    def seekable(self):return True
    def readable(self):return True
    def tell(self):return self.pos
    def seek(self,offset,whence=0):
        self.pos=[0,self.pos,self.asset['size']][whence]+offset
        if self.pos<0:raise ValueError('Negative offset')
        return self.pos
    def get(self,start,end):
        if not 0<=start<=end<=self.asset['size']:raise ValueError('Bad archive span')
        if start==end:return b''
        for a,b in self.ranges:
            if a<=start<=end<=a+len(b):return b[start-a:end-a]
        p=self.cache/f'{start}-{end}.part'
        if p.is_file():
            b=p.read_bytes()
        else:
            if self.offline:raise FileNotFoundError(p)
            print('Downloading selected bytes:',self.asset['filename'],start,end,flush=True)
            req=urllib.request.Request(self.asset['url'],headers={'User-Agent':'VI verified optional addons','Range':f'bytes={start}-{end-1}'})
            with urllib.request.urlopen(req,timeout=90) as response:
                if response.status!=206 or response.headers.get('Content-Range')!=f"bytes {start}-{end-1}/{self.asset['size']}":
                    raise ValueError('Server did not honor range; refusing full archive download')
                b=response.read(end-start+1)
            if len(b)!=end-start:raise ValueError('Incomplete ZIP span')
            p.parent.mkdir(parents=True,exist_ok=True)
            with tempfile.NamedTemporaryFile(dir=p.parent,delete=False) as f:
                f.write(b);tmp=Path(f.name)
            tmp.replace(p)
        if len(b)!=end-start:raise ValueError('Invalid cached ZIP span')
        self.ranges.append((start,b));return b
    def read(self,n=-1):
        end=self.asset['size'] if n<0 else min(self.pos+n,self.asset['size'])
        if end<=self.pos:return b''
        b=self.get(self.pos,end);self.pos=end;return b
    def prefetch(self,z,selected):
        # Only coalesce truly adjacent selected ZIP entries: never request omitted audio members.
        entries=sorted(z.infolist(),key=lambda f:f.header_offset)
        spans=[]
        for i,f in enumerate(entries):
            if f.filename not in selected:continue
            if f.is_dir() or Path(f.filename).suffix.lower() in AUDIO:raise ValueError('Excluded ZIP member')
            end=entries[i+1].header_offset if i+1<len(entries) else z.start_dir
            if spans and spans[-1][1]==f.header_offset:spans[-1]=(spans[-1][0],end)
            else:spans.append((f.header_offset,end))
        if set(f.filename for f in entries if f.filename in selected)!=selected:raise ValueError('Missing archive member')
        from concurrent.futures import ThreadPoolExecutor
        with ThreadPoolExecutor(max_workers=6) as pool:
            list(pool.map(lambda span:self.get(*span),spans))

def transform(data, kind):
    if isinstance(kind,dict):
        if sha(data)!=kind.get('pre_sha256'):raise ValueError('Pinned input transform mismatch')
        if set(kind)=={'replace_ascii','with','pre_sha256'}:steps=[{'replace_ascii':kind['replace_ascii'],'with':kind['with']}]
        elif set(kind)=={'steps','pre_sha256'} and isinstance(kind['steps'],list) and len(kind['steps'])<=32:steps=kind['steps']
        else:raise ValueError('Unsupported pinned transform')
        for step in steps:
            if set(step)!={'replace_ascii','with'}:raise ValueError('Bad transform step')
            before=step['replace_ascii'].encode('ascii');after=step['with'].encode('ascii')
            if not before or data.count(before)!=1:raise ValueError('Pinned transform marker mismatch')
            data=data.replace(before,after)
        return data
    if kind=='car-screen-config':return data.replace(b'# toggle = F2, PAD_LB+PAD_RB',b'toggle = F7, PAD_LB+PAD_RB').replace(b'# sound = off',b'sound = off').replace(b'# radio = off',b'radio = off').replace(b'# on demand = off',b'on demand = off')
    if kind=='hair-control-key':return data.replace(b'key=L',b'key=NUM8')
    if kind=='merge-bags-key':return data.replace(b'PAGEDOWN',b'NUMPAD2').replace(b'Page Down',b'Num2').replace(b'PAGE DOWN',b'NUMPAD2')
    if kind=='unlock-door-key':return re.sub(rb'\bF2\b',b'NUMPAD3',data)
    if kind=='true-hulls-key':return re.sub(rb'\bF3\b',b'NUMPAD5',data)
    if kind=='fish-keys':
        for old,new in [(b'KEY_BASKET = "PAGEDOWN"',b'KEY_BASKET = "J"'),(b'KEY_EAT = "PAGEUP"',b'KEY_EAT = "O"'),(b'{ "Page Down" }, "h_menu"',b'{ "J" }, "h_menu"'),(b'{ "Page Up" }, "h_eat"',b'{ "O" }, "h_eat"'),(b'{ "Shift", "Page Down" }, "h_own"',b'{ "Shift", "J" }, "h_own"')]:
            data=data.replace(old,new)
        return data
    if kind=='dynamic':return data.replace(b'hud_key: string = "F1"',b'hud_key: string = "PAUSE"').replace(b'menu_key: string = "F3"',b'menu_key: string = "Z"')
    if kind=='fsd':return data.replace(b'load_num("menu_vk", 0x70',b'load_num("menu_vk", 0x24')
    if kind=='smoke-low':
        t=data.decode().replace('\r\n','\n')
        for key,value in [('OtherVehicles',0),('PerformancePreset',4),('EnleverFumeeOrigine',0)]:t=re.sub(r'(?m)^'+key+r' = \d+',f'{key} = {value}',t)
        return t.replace('\n','\r\n').encode()
    if kind=='gyro':return data.decode().replace('check_updates = true','check_updates = false').encode('utf8')
    if kind=='wheel':
        s=data.decode('utf8');start=s.index('local ACTIONS = {');end=s.index('\n}',start)+2
        entries=[('VI settings','VI','F1',True,0),('FPS counter','VI','F10',True,0),('Trainer','VI Trainer','F3',False,4),('Mission replay','Mission Replay','F5',False,21),('Collectibles','Leonida','END',False,22),('Coil FSD','Coil','HOME',False,15),('Director','Director','F2',False,19),('Save manager','Save Manager','INSERT',False,29),('Euphoria','Euphoria','F8',False,32),('Canvas layout','CanvasAPI','F11',False,27),('Gyro settings','gVIro Aim','F4',False,30)]
        rows=['local ACTIONS = {']
        for title,mod,key,on,num in entries:rows.append(f'  {{ label = "{title}", mod = "{mod}", keys = {{ "{key}" }}, when = "any", icon = "fps", on = {str(on).lower()} }}, -- VI_MOD_{num:02d}')
        rows.append('}')
        return (s[:start]+'\n'.join(rows)+s[end:]).encode('utf8')
    raise ValueError(kind)
# All third-party bytes remain in user-local storage. Only trusted, fixed hashes are accepted.
import struct, sys, subprocess, threading, queue
def parse_ids(s, recipe):
    if s=='all':return set(recipe['supported'])|set(recipe['manual'])
    if s=='manual':return set(recipe['manual'])
    ids=set()
    for word in s.split(','):
        x=word.strip().split('-')
        if len(x)==1:ids.add(f'{int(x[0]):02d}')
        elif len(x)==2:ids.update(f'{i:02d}' for i in range(int(x[0]),int(x[1])+1))
        else:raise ValueError(word)
    invalid=ids-set(recipe['supported'])-set(recipe['manual'])
    if invalid:raise ValueError('Unknown mod IDs: '+', '.join(sorted(invalid)))
    return ids

def library_paths(expected, ids):
    return sorted(p for p in expected if p.split('/',1)[0] in ids)

def require_hash(p, h):
    if not p.is_file() or filehash(p)!=h:raise ValueError('Missing or modified file: '+str(p))

def trainer_archive(recipe, cache, offline, given=None):
    t=recipe['trainer']
    if given:
        p=given.resolve();require_hash(p,t['archive_sha256'])
        if p.stat().st_size!=t['size']:raise ValueError('Unexpected trainer ZIP size')
        return p
    return fetch(t['url'],cache/'trainer'/t['filename'],t['archive_sha256'],offline)

def trainer_ready(target, recipe):
    dll=target/'bin/mods/MenyooDX12.dll';data=target/'bin/menyooStuff'
    if not data.exists() and not dll.exists():return False
    if not dll.is_file() or not data.is_dir():raise ValueError('Partial existing trainer. Back it up and reinstall manually.')
    if filehash(dll) not in {recipe['trainer']['dll_sha256'],'fde476720c90c421ac1342ecb3a1ab72dc751954452ebad1df3f71e6ed6e2086'}:raise ValueError('Unverified existing trainer; will not overwrite.')
    if not (data/'menyooConfig.ini').is_file() or not (data/'languages/en-US.json').is_file() or not (data/'install_mode.txt').is_file() or (data/'install_mode.txt').read_text().strip()!='trainer':
        raise ValueError('Existing trainer is incomplete or not the single-player edition.')
    if any(p.suffix.lower() in ('.dll','.asi') and p.name.lower()!='menyoodx12.dll' for p in (target/'bin/mods').iterdir()):raise ValueError('Other plugins use bin/mods; trainer will not be installed or enabled.')
    return True

def check_base(game, spec):
    for name,v in spec['bases'].items():
        p=safe(game,name)
        if not p.is_file() or p.stat().st_size!=v['size']:raise ValueError('Incompatible local game archive: '+name)
        h=hashlib.sha256()
        with p.open('rb') as f:
            for off in (0,p.stat().st_size//2,p.stat().st_size-1048576):
                f.seek(off);h.update(f.read(1048576))
        if h.hexdigest()!=v['sample_sha256']:raise ValueError('Local game archive sample mismatch: '+name)

def vehicle_hash(p, name):
    if name.endswith('.o6meta'):
        b=bytearray(p.read_bytes())
        if len(b)!=168:raise ValueError('Unexpected vehicle metadata length')
        b[16:24]=bytes(8)
        return sha(b)
    return filehash(p)

def verify_vehicle(folder, spec):
    if not folder.is_dir():raise ValueError('Missing Real Vehicles overlay folder: '+str(folder))
    for name,h in spec['files'].items():
        p=safe(folder,name)
        if not p.is_file() or p.stat().st_size!=spec['sizes'][name] or vehicle_hash(p,name)!=h:
            raise ValueError('Missing or different Real Vehicles overlay: '+name)
    return True

def copy_member(z,name,dest,expected=None,limit=None):
    info=z.getinfo(name)
    if info.is_dir() or Path(name).suffix.lower() in AUDIO:raise ValueError('Invalid or excluded member: '+name)
    if limit is not None and info.file_size>limit:raise ValueError('Member too large: '+name)
    dest.parent.mkdir(parents=True,exist_ok=True)
    h=hashlib.sha256()
    with z.open(info) as src,dest.open('xb') as out:
        n=0
        for b in iter(lambda:src.read(1024*1024),b''):
            n+=len(b)
            if limit is not None and n>limit:raise ValueError('Member too large: '+name)
            h.update(b);out.write(b)
    if n!=info.file_size or expected and h.hexdigest()!=expected:raise ValueError('Offline member hash mismatch: '+name)

def load_pack(z, recipe, expected):
    names=z.namelist()
    if len(names)!=len(set(names)) or len(names)>len(expected)+10:raise ValueError('Duplicate or excess offline members')
    info=z.getinfo('VI-OFFLINE.json')
    if info.file_size>65536:raise ValueError('Offline manifest too large')
    manifest=json.loads(z.read(info))
    if manifest.get('schema')!=1:raise ValueError('Unsupported offline pack schema')
    ids=set(manifest.get('ids',[]))
    pack_hash=manifest.get('catalog_sha256')
    if pack_hash!=recipe['catalog_sha256'] and not (pack_hash in recipe.get('compatible_offline_catalogs',{}) and ids<=set(recipe['compatible_offline_catalogs'][pack_hash])):raise ValueError('Offline pack is not compatible with this catalog')
    if not ids or not ids<=(set(recipe['supported'])|set(recipe['manual'])|{'core','core2'}):raise ValueError('Unknown offline pack IDs')
    if ids & set(recipe.get('no_pack',{})):raise ValueError('Offline pack contains a personal-use official-archive-only route')
    expected_names={'VI-OFFLINE.json'}|{'library/'+p for p in library_paths(expected,ids)}
    if '04' in ids:expected_names.add('trainer/'+recipe['trainer']['filename'])
    if '13' in ids:expected_names|={'vehicles/'+p for p in recipe['vehicles']['files']}
    if names and set(names)!=expected_names:raise ValueError('Missing or unexpected offline pack members')
    if sum(x.file_size for x in z.infolist())>16*1024**3:raise ValueError('Offline pack too large')
    if any(x.file_size>2*1024**3 for x in z.infolist() if x.filename.startswith('library/')):raise ValueError('Unexpected oversized library member')
    return ids

def export_pack(args, recipe, expected, ids):
    target=args.target.resolve();lib=target/'bin/VI-Mods/library';out=args.export_pack.resolve()
    if not (target/'VI-Settings.exe').is_file() or not lib.is_dir():raise ValueError('Choose the existing verified VI installation')
    if out.exists():raise ValueError('Offline pack already exists: '+str(out))
    ids=set(ids)
    restricted=ids & set(recipe.get('no_pack',{}))
    for mod in sorted(restricted):print(f'{mod}: excluded from offline export; use the original official author archive (personal local use only).',flush=True)
    ids-=restricted
    if not ids:raise ValueError('No exportable selected routes; keep the original official author archive.')
    ids.add('core')
    if any(i.isdigit() and int(i)>=49 for i in ids):ids.add('core2')
    paths=library_paths(expected,ids)
    for p in paths:require_hash(safe(lib,p),expected[p])
    t=None
    if '04' in ids:t=trainer_archive(recipe,args.cache.resolve(),args.offline,args.trainer_archive)
    game=None
    if '13' in ids:
        if args.game_dir is None:raise ValueError('ID 13 requires --game-dir pointing to the local game with its verified Real Vehicles overlay')
        game=args.game_dir.resolve();check_base(game,recipe['vehicles']);verify_vehicle(game/'mods',recipe['vehicles'])
    out.parent.mkdir(parents=True,exist_ok=True)
    temp=out.with_name(out.name+'.partial')
    if temp.exists():raise ValueError('Partial offline pack already exists: '+str(temp))
    try:
        with zipfile.ZipFile(temp,'x',compression=zipfile.ZIP_DEFLATED,compresslevel=3,allowZip64=True) as z:
            z.writestr('VI-OFFLINE.json',json.dumps({'schema':1,'catalog_sha256':recipe['catalog_sha256'],'ids':sorted(ids),'private_local_backup':True},indent=2))
            for p in paths:z.write(safe(lib,p),'library/'+p)
            if t:z.write(t,'trainer/'+recipe['trainer']['filename'],compress_type=zipfile.ZIP_STORED)
            if game:
                for name in recipe['vehicles']['files']:z.write(safe(game/'mods',name),'vehicles/'+name,compress_type=zipfile.ZIP_STORED)
        with zipfile.ZipFile(temp) as z:
            assert load_pack(z,recipe,expected)==ids
            for info in z.infolist():
                name=info.filename
                if name.startswith('library/'):
                    with z.open(info) as f:h=hashlib.file_digest(f,'sha256').hexdigest()
                    if h!=expected[name.removeprefix('library/')]:raise ValueError('Export hash mismatch: '+name)
                elif name.startswith('trainer/'):
                    with z.open(info) as f:h=hashlib.file_digest(f,'sha256').hexdigest()
                    if h!=recipe['trainer']['archive_sha256']:raise ValueError('Trainer export hash mismatch')
                elif name.startswith('vehicles/'):
                    rel=name.removeprefix('vehicles/')
                    with z.open(info) as f:
                        if rel.endswith('.o6meta'):
                            b=bytearray(f.read());b[16:24]=bytes(8);h=sha(b)
                        else:h=hashlib.file_digest(f,'sha256').hexdigest()
                    if h!=recipe['vehicles']['files'][rel]:raise ValueError('Vehicle export hash mismatch: '+rel)
        temp.replace(out)
        print('Private offline pack ready:',out,'IDs:',len([i for i in ids if i.isdigit()]),'bytes:',out.stat().st_size,flush=True)
    finally:
        if temp.exists():temp.unlink()

def stage_trainer(target, recipe, archive, staged):
    if trainer_ready(target,recipe):return None
    require_hash(archive,recipe['trainer']['archive_sha256'])
    bin=target/'bin';mods=bin/'mods';data=bin/'menyooStuff'
    if mods.exists() and any(p.suffix.lower() in ('.dll','.asi') for p in mods.iterdir()):raise ValueError('Existing plugin files use bin/mods; not overwriting.')
    root=staged/'__trainer';assets=root/'menyooStuff';assets.mkdir(parents=True)
    prefix=recipe['trainer']['filename'].removesuffix('.zip')+'/'
    with zipfile.ZipFile(archive) as z:
        copy_member(z,prefix+'bins/trainer/dxgi.dll',root/'MenyooDX12.dll',recipe['trainer']['dll_sha256'],128*1024**2)
        copy_member(z,prefix+'LICENSE',assets/'LICENSE-Menyoo.txt',limit=1024*1024)
        for e in z.infolist():
            if e.is_dir() or not e.filename.startswith(prefix+'menyooStuff/'):continue
            rel=e.filename.removeprefix(prefix+'menyooStuff/')
            if Path(rel).suffix.lower() in AUDIO or Path(rel).suffix.lower() in ('.dll','.asi','.exe','.cmd','.bat','.ps1'):continue
            copy_member(z,e.filename,safe(assets,rel),limit=128*1024**2)
    config=assets/'menyooConfig.ini'
    if not config.exists():shutil.copy2(assets/'menyooConfig.example.ini',config)
    (assets/'install_mode.txt').write_bytes(b'trainer\r\n')
    if not (assets/'languages/en-US.json').is_file():raise ValueError('Trainer language assets missing')
    return root

def publish_trainer(target, recipe, staged):
    if staged is None:return
    bin=target/'bin';mods=bin/'mods';data=bin/'menyooStuff';dll=mods/'MenyooDX12.dll'
    if data.exists() or dll.exists() or mods.exists() and any(p.suffix.lower() in ('.dll','.asi') for p in mods.iterdir()):raise ValueError('Trainer files changed while preparing.')
    mods.mkdir(parents=True,exist_ok=True)
    (staged/'menyooStuff').rename(data)
    try:
        (staged/'MenyooDX12.dll').rename(dll)
        assert trainer_ready(target,recipe)
    except BaseException:
        if dll.exists():dll.rename(staged/'MenyooDX12.dll')
        data.rename(staged/'menyooStuff');raise

def stage_vehicles(game, spec, z):
    check_base(game,spec);dest=game/'mods'
    if dest.exists():
        verify_vehicle(dest,spec);print('13: existing separate vehicle overlay verified');return None
    size=sum(spec['sizes'].values())
    if shutil.disk_usage(game).free<size+64*1024**2:raise OSError('Not enough free space for Real Vehicles overlay.')
    root=Path(tempfile.mkdtemp(prefix='vi-vehicle-stage-',dir=game))
    try:
        for name,h in spec['files'].items():
            p=safe(root,name);copy_member(z,'vehicles/'+name,p,None if name.endswith('.o6meta') else h,spec['sizes'][name])
            if p.stat().st_size!=spec['sizes'][name] or vehicle_hash(p,name)!=h:raise ValueError('Vehicle overlay hash mismatch: '+name)
            if name.endswith('.o6meta'):
                b=bytearray(p.read_bytes());base=game/(name.removesuffix('.o6meta')+'.rpf')
                struct.pack_into('<Q',b,16,base.stat().st_mtime_ns//100+116444736000000000);p.write_bytes(b)
        verify_vehicle(root,spec)
        return root
    except BaseException:
        shutil.rmtree(root);raise

def gui(args,recipe):
    import tkinter as tk
    from tkinter import ttk,filedialog,messagebox,scrolledtext
    win=tk.Tk();win.title('VI Mod Downloads & Offline Packs');win.geometry('860x650');win.minsize(730,500)
    ids=tk.StringVar(value=args.ids if any(a=='--ids' or a.startswith('--ids=') for a in sys.argv[1:]) else 'all');target=tk.StringVar(value=str(args.target.resolve()));pack=tk.StringVar();game=tk.StringVar(value=str(args.game_dir) if args.game_dir else '')
    ttk.Label(win,text='VI Mod Downloads & Offline Packs',font=('Segoe UI',19,'bold')).pack(anchor='w',padx=14,pady=(14,4))
    auto=len([k for k in recipe['supported'] if k.isdigit() and k not in recipe.get('native',{})]);native_count=len(recipe.get('native',{}))
    ttk.Label(win,text=f'{auto} author-source downloads | {len(recipe["manual"])} local/offline routes | {native_count} native features. Select IDs or enter all/manual.').pack(anchor='w',padx=14)
    form=ttk.Frame(win);form.pack(fill='x',padx=14,pady=8);form.columnconfigure(1,weight=1)
    def row(n,label,var,pick=None):
        ttk.Label(form,text=label).grid(row=n,column=0,sticky='w',padx=4,pady=4)
        ttk.Entry(form,textvariable=var).grid(row=n,column=1,sticky='ew',padx=4)
        if pick:ttk.Button(form,text='Browse...',command=lambda:var.set(pick() or var.get())).grid(row=n,column=2,padx=4)
    row(0,'Mod IDs',ids);row(1,'VI installation',target,lambda:filedialog.askdirectory());row(2,'Offline pack (optional)',pack,lambda:filedialog.askopenfilename(filetypes=[('Offline ZIP','*.zip')]))
    row(3,'Game folder (ID 13)',game,lambda:filedialog.askdirectory())
    ttk.Label(win,text='Offline routes: '+', '.join(sorted(recipe['manual']))+' | ID 13 uses a separate local game overlay. No automatic enabling.').pack(anchor='w',padx=14)
    controls=ttk.Frame(win);controls.pack(fill='x',padx=14,pady=6)
    out=scrolledtext.ScrolledText(win,wrap='word',height=18);out.pack(fill='both',expand=True,padx=14,pady=(0,14))
    events=queue.Queue();busy=[False]
    def start(export=False,offline=False):
        if busy[0]:return
        try:parse_ids(ids.get(),recipe)
        except Exception as e:messagebox.showerror('Invalid selection',str(e));return
        cmd=[sys.executable,'-u',str(Path(__file__).resolve()),'--target',target.get(),'--ids',ids.get()]
        if export:
            dest=filedialog.asksaveasfilename(defaultextension='.zip',filetypes=[('Offline ZIP','*.zip')])
            if not dest:return
            cmd+=['--export-pack',dest]
        elif pack.get():cmd+=['--from-pack',pack.get()]
        if game.get():cmd+=['--game-dir',game.get()]
        if offline:cmd+=['--offline']
        busy[0]=True
        for b in buttons:b.configure(state='disabled')
        out.delete('1.0','end')
        def run():
            try:
                p=subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,encoding='utf8',errors='replace',creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
                for line in p.stdout:events.put(('line',line))
                events.put(('done',p.wait()))
            except Exception as e:events.put(('line',str(e)+'\n'));events.put(('done',1))
        threading.Thread(target=run,daemon=True).start()
    buttons=[ttk.Button(controls,text='Download / install',command=lambda:start()),ttk.Button(controls,text='Import offline only',command=lambda:start(offline=True)),ttk.Button(controls,text='Export private pack...',command=lambda:start(export=True))]
    for b in buttons:b.pack(side='left',padx=(0,8))
    def poll():
        while True:
            try:kind,v=events.get_nowait()
            except queue.Empty:break
            if kind=='line':out.insert('end',v);out.see('end')
            else:
                busy[0]=False
                for b in buttons:b.configure(state='normal')
                out.insert('end','\nExit code '+str(v)+'\n');out.see('end')
        win.after(100,poll)
    def close():
        if busy[0]:messagebox.showinfo('Work running','Wait for the current operation to finish.');return
        win.destroy()
    win.protocol('WM_DELETE_WINDOW',close);poll();win.mainloop()

def running_game():
    if os.name!='nt':return False
    import csv
    p=subprocess.run(['tasklist','/FO','CSV','/NH'],capture_output=True,text=True,errors='replace',creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    if p.returncode:raise OSError('Cannot check active game processes')
    return any(x and x[0].lower() in ('gta-vi.exe','vi-runner.exe','vi-renderdx12.exe','game_scarlett_master.exe') for x in csv.reader(p.stdout.splitlines()))

def import_licensed_persian(target, source):
    """Import original activated ASI using the same installation lock as other mods."""
    source=source.resolve()
    if source.name.lower()!='fa_persian.asi' or not source.is_file():
        raise ValueError('Choose fa_persian.asi from the official activated PersianLingo installation.')
    size=source.stat().st_size
    if not 1024<=size<=256*1024**2:
        raise ValueError('Invalid PersianLingo ASI size.')
    with source.open('rb') as f:
        if f.read(2)!=b'MZ':raise ValueError('Expected an original Windows ASI plugin.')
    lock=target/'vi-mod-install.lock'
    try:lock.mkdir()
    except FileExistsError:raise RuntimeError('Another mod import or installation is running; try again after it finishes.')
    try:
        base=safe(target/'bin/VI-Mods/library','211')
        dest=safe(base,'plugins/fa_persian.asi')
        manifest=safe(base,'fa_persian.sha256')
        digest=filehash(source)
        exists=dest.is_file()
        if dest.exists() and (not exists or filehash(dest)!=digest):
            raise ValueError('Different local PersianLingo file is already present; back it up before importing another.')
        # If an earlier interrupted import left a damaged record, restore only
        # when the user-selected activated file byte-for-byte matches the
        # preserved installed ASI. Never overwrite an unrelated payload.
        if manifest.exists():
            old=manifest.read_text(encoding='ascii',errors='replace').strip().lower()
            if old!=digest.lower() and not exists:
                raise ValueError('Existing local integrity record differs; back up the old import first.')
        dest.parent.mkdir(parents=True,exist_ok=True)
        if not exists:
            fd,tempname=tempfile.mkstemp(prefix='fa_persian-',suffix='.importing',dir=dest.parent)
            temp=Path(tempname)
            try:
                with os.fdopen(fd,'wb') as out, source.open('rb') as src:
                    shutil.copyfileobj(src,out);out.flush();os.fsync(out.fileno())
                if filehash(temp)!=digest:raise ValueError('Imported copy does not match the selected file.')
                if dest.exists():raise ValueError('Local ASI appeared while importing. No existing file was overwritten.')
                os.replace(temp,dest)
            finally:
                if temp.exists():temp.unlink()
        if filehash(dest)!=digest:raise ValueError('Local ASI changed before its integrity record was written.')
        fd,tempname=tempfile.mkstemp(prefix='fa_persian-',suffix='.sha256.tmp',dir=manifest.parent)
        temp=Path(tempname)
        try:
            with os.fdopen(fd,'wb') as f:
                f.write((digest+'\n').encode('ascii'));f.flush();os.fsync(f.fileno())
            os.replace(temp,manifest)
        finally:
            if temp.exists():temp.unlink()
        print('Licensed local PersianLingo import verified. Enable mod 211 in VI Settings.',flush=True)
    finally:
        lock.rmdir()

def main():
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--ids',default='121-209',help='Comma-separated numbers/ranges, all, or manual (offline routes)')
    ap.add_argument('--cache',type=Path,default=HERE/'VI-Mods-Downloads')
    ap.add_argument('--target',type=Path,default=HERE,help='Folder containing VI-Settings.exe')
    ap.add_argument('--offline',action='store_true',help='Never access the network; use the verified cache or offline pack')
    ap.add_argument('--from-pack',type=Path,help='User-local ZIP made by --export-pack')
    ap.add_argument('--export-pack',type=Path,help='Export selected verified mods to a private offline ZIP from an existing installation')
    ap.add_argument('--trainer-archive',type=Path,help='Use the original verified Menyoo 4.3.2 ZIP already on disk')
    ap.add_argument('--game-dir',type=Path,help='Local game folder (only needed for Real Vehicles #13 when not the VI target folder)')
    ap.add_argument('--import-licensed-persian',type=Path,help='Import already activated fa_persian.asi; local only, no license or paid payload is distributed')
    ap.add_argument('--gui',action='store_true')
    args=ap.parse_args();target=args.target.resolve();cache=args.cache.resolve()
    catalog=(HERE/'VI-Mods-Catalog.txt').read_bytes();recipe=json.loads((HERE/'VI-Mods-Sources.json').read_bytes())
    if sha(catalog)!=recipe['catalog_sha256']:raise ValueError('Catalog mismatch')
    expected={p:h for h,p in (line.split(' ',1) for line in catalog.decode().splitlines())}
    if args.gui:return gui(args,recipe)
    if not (target/'VI-Settings.exe').is_file():raise SystemExit('Choose the folder containing VI-Settings.exe.')
    if running_game():raise SystemExit('Close all running VI games before preparing or installing mods.')
    if args.import_licensed_persian:return import_licensed_persian(target,args.import_licensed_persian)
    requested=parse_ids(args.ids,recipe)
    if args.game_dir is None and (target/'levels.rpf').is_file() and (target/'packs.rpf').is_file():args.game_dir=target
    if args.export_pack:
        if args.from_pack:raise ValueError('Export and import are separate operations')
        return export_pack(args,recipe,expected,requested)
    mods=target/'bin/VI-Mods';library=mods/'library';old=mods/'catalog.txt'
    prior=old.read_bytes() if old.exists() else None
    if prior is not None and prior!=catalog:
        known={'cf3752bb1c5ae13407b42acad568a16fe5c97d5f44fce99350a3d46d3b5afb35','b75856ceaa88e0934e2df1a4cdf242fe327aecdbffe27353102612c30629108d','f2227ee66f252ad0f154dc0707cb8435f6c068eae824447e98235135fe86f2a9','a0899316fc7e2c9b7cfa8caba48e52b762fe2db18cfc40df548083fff73718d4','cac1b6383f61a24acb05d7c0e5611774e6ef0a847441e2b8c66231239c55410a','671d655bd1e7dea64447a4189f5820a4546944ee96d0eff7202cadcf62ebdb06','9c0b8d6d00b35ec0e8043afb3db8d8d515a8b44a8984fb31509f7fcf4a18280f','709a82a29a5f7a81ef2a985edd91f2d1427369b349e2bc04496014063d72bec6','50f2148527b04b454b9cc156915d79b8b026a8614520b8e0811d5ca0fdef1fa4','b328b4cc85d049d321258a8f44970b1bcbad87b6b5779ba789995b748cd1f22f'}
        if sha(prior) not in known or not catalog.startswith(prior):raise SystemExit('Existing library catalog differs. Back it up before installing this VI update.')
    lock=target/'vi-mod-install.lock'
    try:lock.mkdir()
    except FileExistsError:raise RuntimeError('Another mod install is in progress. If VI crashed, remove only the empty lock folder before retrying.')
    try:staged=Path(tempfile.mkdtemp(prefix='vi-mods-stage-',dir=target))
    except BaseException:lock.rmdir();raise
    vehstage=None;trainerstage=None
    try:
        with ExitStack() as stack:
            zpack=stack.enter_context(zipfile.ZipFile(args.from_pack.resolve())) if args.from_pack else None
            packids=load_pack(zpack,recipe,expected) if zpack else set()
            if zpack and args.offline and args.ids=='all':
                # An offline pack may contain only missing routes. Import precisely its contents.
                requested=packids
            def already(mod):
                paths=library_paths(expected,{mod})
                return bool(paths) and all(safe(library,p).is_file() and filehash(safe(library,p))==expected[p] for p in paths)
            ids=set()
            for mod in sorted(requested):
                if mod in recipe['supported'] or mod in packids or already(mod):
                    if mod=='13':
                        if args.game_dir is None:
                            print('13: choose --game-dir for the separate Real Vehicles overlay; not prepared',flush=True);continue
                        if not (args.game_dir.resolve()/'mods').exists() and mod not in packids:
                            print('13: verified overlay required in offline ZIP; not prepared',flush=True);continue
                    ids.add(mod)
                else:print(f'{mod}: offline pack required: {recipe["manual"].get(mod,"not supported")}',flush=True)
            if not ids:raise SystemExit('No selected routes can be installed without the missing offline pack.')
            ids.add('core')
            if any(m.isdigit() and int(m)>=49 for m in ids):ids.add('core2')
            if '04' in ids:
                if trainer_ready(target,recipe):print('04: existing verified single-player trainer retained',flush=True)
                else:
                    given=args.trainer_archive
                    if '04' in packids:
                        given=staged/recipe['trainer']['filename'];copy_member(zpack,'trainer/'+recipe['trainer']['filename'],given,recipe['trainer']['archive_sha256'],recipe['trainer']['size'])
                    arc=trainer_archive(recipe,cache,args.offline,given)
                    trainerstage=stage_trainer(target,recipe,arc,staged)
                    print('04: official Trainer 4.3.2 verified and prepared',flush=True)
            # For existing overlay validate without writing; for a new one, stage separately on its own volume.
            if '13' in ids:vehstage=stage_vehicles(args.game_dir.resolve(),recipe['vehicles'],zpack)
            zips={};nested={};selections={}
            for mod in ids:
                if mod in packids or mod not in recipe['supported']:continue
                for rel in recipe['supported'][mod]:
                    item=recipe['files'][rel]
                    if 'archive' in item and recipe['assets'][item['archive']].get('range'):
                        if item['nested']:raise ValueError('Nested selective archive unsupported')
                        selections.setdefault(item['archive'],set()).add(item['member'])
            for mod in sorted(ids):
                paths=library_paths(expected,{mod})
                for rel in paths:
                    if Path(rel).suffix.lower() in AUDIO:raise ValueError('Audio excluded: '+rel)
                    dest=safe(library,rel)
                    if dest.is_file() and filehash(dest)==expected[rel]:continue
                    if dest.exists():raise ValueError('Existing custom file: '+str(dest))
                    output=safe(staged,rel)
                    if mod in packids:
                        copy_member(zpack,'library/'+rel,output,expected[rel],2*1024**3)
                        continue
                    item=recipe['files'].get(rel)
                    if item is None:raise ValueError('Missing verified offline library file: '+rel)
                    if 'text' in item:data=item['text'].encode('utf8')
                    elif 'raw' in item:
                        cached=fetch(item['raw'],cache/'raw'/item['sha256'],item['sha256'],args.offline);data=cached.read_bytes()
                    else:
                        key=item['archive'];asset=recipe['assets'][key]
                        if key not in zips:
                            if asset.get('range'):
                                reader=stack.enter_context(RangeReader(asset,cache/key,args.offline));zips[key]=stack.enter_context(zipfile.ZipFile(reader));reader.prefetch(zips[key],selections[key])
                            else:
                                local=cache/key
                                if not local.is_file():local=cache/(asset['sha256'][:12]+'-'+asset['filename'])
                                local=fetch(asset['url'],local,asset['sha256'],args.offline);zips[key]=stack.enter_context(zipfile.ZipFile(local))
                        z=zips[key]
                        if item['nested']:
                            pair=(key,item['nested'])
                            if pair not in nested:nested[pair]=stack.enter_context(zipfile.ZipFile(io.BytesIO(z.read(item['nested']))))
                            z=nested[pair]
                        if Path(item['member']).suffix.lower() in AUDIO:raise ValueError('Audio excluded')
                        data=z.read(item['member'])
                    if item.get('transform'):data=transform(data,item['transform'])
                    if sha(data)!=expected[rel]:raise ValueError('Prepared file hash mismatch: '+rel)
                    output.parent.mkdir(parents=True,exist_ok=True);output.write_bytes(data)
                print(f'{mod}: verified {len(paths)} catalog files',flush=True)
        if running_game():raise RuntimeError('Game started during preparation; close it and retry.')
        # preflight all destinations again before publishing, never overwrite user files.
        for rel in library_paths(expected,ids):
            dest=safe(library,rel);src=safe(staged,rel)
            if dest.exists():
                require_hash(dest,expected[rel])
                if src.exists():raise ValueError('File changed while preparing: '+rel)
            else:require_hash(src,expected[rel])
        if old.exists() and old.read_bytes()!=prior:raise ValueError('Catalog changed while staging')
        if vehstage is not None and (args.game_dir.resolve()/'mods').exists():raise ValueError('Vehicle overlay changed while preparing')
        made=[]
        try:
            for rel in library_paths(expected,ids):
                src=safe(staged,rel);dest=safe(library,rel)
                if src.exists():
                    if dest.exists():raise ValueError('File changed while preparing: '+rel)
                    dest.parent.mkdir(parents=True,exist_ok=True)
                    with src.open('rb') as f,dest.open('xb') as out:
                        made.append(dest)
                        shutil.copyfileobj(f,out)
                require_hash(dest,expected[rel])
            publish_trainer(target,recipe,trainerstage)
            if vehstage is not None:
                dest=args.game_dir.resolve()/'mods';vehstage.rename(dest);vehstage=None
                print('13: private Real Vehicles overlay installed; base archives unchanged',flush=True)
            mods.mkdir(parents=True,exist_ok=True)
            if prior!=catalog:
                if prior is not None:
                    backup=mods/('catalog-'+sha(prior)[:12]+'.txt')
                    if not backup.exists():backup.write_bytes(prior)
                with tempfile.NamedTemporaryFile(dir=mods,delete=False) as f:f.write(catalog);tmp=Path(f.name)
                tmp.replace(old)
        except BaseException:
            # Only reverse files created by this operation, never pre-existing files or settings.
            for p in reversed(made):
                if p.is_file():p.unlink()
            raise
        unresolved=sorted(requested-ids)
        print('Ready:',len([i for i in ids if i.isdigit()]),'verified routes. Select them in VI Settings; no mods were enabled automatically.',flush=True)
        if unresolved:print('Not prepared:',', '.join(unresolved),'- import a private verified offline pack for those IDs.',flush=True)
    finally:
        if vehstage is not None and vehstage.exists():shutil.rmtree(vehstage)
        shutil.rmtree(staged)
        lock.rmdir()
if __name__=='__main__':main()
