//! Compact, native, owned settings window. Its message loop and file writes
//! are on a UI thread, not the title's rendering or input threads.
use std::cell::RefCell;
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as kb;
use windows_sys::Win32::UI::WindowsAndMessaging as wm;
use windows_sys::core::w;
use super::mouse;
use larp_gpu::{dlssfg,overlay::perf};

const W:i32=1120;
const H:i32=690;
const BORDER:u32=rgb(143,102,151);
const TEXT:u32=rgb(255,255,255);
const MUTED:u32=rgb(220,192,226);
const ACCENT:u32=rgb(253,116,175);
const DARK:u32=rgb(36,0,56);
const IVORY:u32=rgb(251,243,237);
const DIM:u32=rgb(184,156,192);
const FIRST_Y:i32=143;
const ROW_H:i32=47;
const VISIBLE:usize=10;
const LIST_RIGHT:i32=665;
const TABS:&[&str]=&["Display","Controls","Bindings","HUD","Frames","Quality","Shadows","Textures","Water"];
const PANEL_CLASS:windows_sys::core::PCWSTR=w!("VI.UnifiedSettings.Panel.v2");

const fn rgb(r: u32, g: u32, b: u32) -> u32 { r | g << 8 | b << 16 }
static ACTIVE: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicUsize = AtomicUsize::new(0);
static SWALLOW: AtomicBool=AtomicBool::new(false);
static SETTINGS_WRITER:std::sync::Mutex<()>=std::sync::Mutex::new(());
static LAST_FG:std::sync::atomic::AtomicU32=std::sync::atomic::AtomicU32::new(1);
fn settings_file()->Option<std::path::PathBuf>{std::env::var_os("LARP_VI_LIVE_FILE").filter(|p|!p.is_empty()).map(std::path::PathBuf::from)}
fn fg_kind()->Option<&'static str>{dlssfg::offered().ok().map(|(g,_)|dlssfg::vi_generator_label(g))}
fn fg_values()->&'static [u32]{const ALL:[u32;6]=[0,2,3,4,5,6];&ALL[..1+dlssfg::offered().ok().map(|(_,n)|n.min(5)as usize).unwrap_or(0)]}
pub(super) fn is_open() -> bool { ACTIVE.load(Ordering::Acquire) }
pub(super) fn blocks_input(anything:bool)->bool{
    if ACTIVE.load(Ordering::Acquire){SWALLOW.store(true,Ordering::Relaxed);return true}
    if SWALLOW.load(Ordering::Relaxed){if anything{return true} SWALLOW.store(false,Ordering::Relaxed);return true}false
}
pub(super) fn hotkeys(keys:&[super::KeyState]){
    static HELD:[AtomicBool;3]=[const{AtomicBool::new(false)};3];
    for (i,key) in [0x70u8,0x71,0x79].into_iter().enumerate(){
        let down=keys.iter().any(|k|k.virtual_key==key);let was=HELD[i].swap(down,Ordering::Relaxed);
        if !down||was{continue}
        if i==0 {
            // SAFETY: the foreground HWND is checked again by the popup thread.
            let owner=unsafe{wm::GetForegroundWindow()};let mut pid=0;unsafe{wm::GetWindowThreadProcessId(owner,&mut pid);}
            if pid==std::process::id()&&!crate::settings::is_open()&&!larp_gpu::pipeline::holding_input(){
                 if !ACTIVE.load(Ordering::Acquire){mouse::discard_motion();crate::mousehook::clear_motion();}
                 toggle(owner);
             }continue
        }
        if ACTIVE.load(Ordering::Acquire)||crate::settings::is_open()||larp_gpu::pipeline::holding_input(){continue}
        if i==1&&std::env::var("LARP_VI_F2_FG").is_ok_and(|v|v=="0"){continue}
        if i==2{let on=!perf::fps_line_visible();if save_values(&[("VI_FPS_HUD",if on{"1"}else{"0"}.into()),("VI_PERF_SIZE",if on{"1"}else{"0"}.into())]).is_ok(){perf::set_fps_line(on);}continue}
        let current=dlssfg::vi_requested_multiplier();let next=if current>0{LAST_FG.store(current-1,Ordering::Relaxed);0}else{let max=dlssfg::offered().ok().map(|(_,n)|n).unwrap_or(0);if max==0{continue}LAST_FG.load(Ordering::Relaxed).clamp(1,max)+1};
        match crate::settings::vi_set_multiplier(next){Ok(n)=>{if let Err(e)=save_values(&[("VI_FRAMEGEN",n.to_string())]){tracing::warn!(error=%e,"VI F2 preference not saved");}tracing::info!(multiplier=n,"VI F2 frame generation requested");},Err(e)=>tracing::warn!(error=%e,"VI F2 unavailable")}
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Action {
    Native(&'static str), Mouse, Aim, Fg, Enabled, Invert, Wheel, Center,
    Mode, Perf, Panel(&'static str), Profile, NativeBind(&'static str),
    ViBind(&'static str,usize), ResetControls, DualSense(&'static str),
}
#[derive(Clone)]
struct LiveRow {
    action:Action, tab:usize, label:String, help:String,
    choices:Vec<String>, value:usize, shown:String, editable:bool,
}
impl LiveRow {
    fn choice(action:Action,tab:usize,label:&str,help:&str,choices:Vec<String>,current:&str,editable:bool)->Self{
        let mut choices=choices;
        if matches!(action,Action::Mouse|Action::Aim)&&!choices.iter().any(|v|v==current){
            choices.push(current.to_owned());choices.sort_by_key(|v|v.parse::<u32>().unwrap_or(0));
        }
        let value=choices.iter().position(|x|x==current).unwrap_or_else(||{choices.push(current.to_owned());choices.len()-1});
        Self{action,tab,label:label.into(),help:help.into(),choices,value,shown:current.into(),editable}
    }
}
fn strings(x:&[&str])->Vec<String>{x.iter().map(|s|s.to_string()).collect()}
fn toggle_row(action:Action,tab:usize,label:&str,help:&str,on:bool,editable:bool)->LiveRow{
    LiveRow::choice(action,tab,label,help,strings(&["off","on"]),if on{"on"}else{"off"},editable)
}
fn tab_for(key:&str)->usize{
    if key.contains("shadow")||key.starts_with("rt_")||key=="bvh_quality"{6}
    else if key.starts_with("water")||key.starts_with("volumetrics"){8}
    else if key.starts_with("texture_")||key=="object_detail_distance"||key.contains("lod")||key.contains("texture")||key.contains("mip")||key.contains("cull")||key.contains("decoration"){7}
    else if matches!(key,"frame_rate"|"frame_generator"|"reflex"|"motion_blur_limit"|"motion_blur_scale"){4}
    else if key.starts_with("hud_"){3}
    else if key=="first_person"{1}
    else if matches!(key,"language"|"gamma"|"exposure"|"upscaler_sharpening"){0}
    else{5}
}
fn panel_choice(key:&str,default:&str)->String{
    crate::settings::vi_panel_value(key).or_else(||std::env::var(format!("LARP_{}",key.to_ascii_uppercase())).ok()).unwrap_or_else(||default.into())
}
fn make_rows()->Vec<LiveRow>{
    let mut rows=Vec::new();
    let (look,aim)=mouse::vi_sensitivity();
    let sensitivity=|a, label, value, min, max| LiveRow::choice(a,1,label,"Changes camera sensitivity immediately; saved for the next launch.",(min..=max).step_by(5).map(|n:u32|n.to_string()).collect(),&format!("{value}"),mouse::mnk_enabled());
    rows.push(sensitivity(Action::Mouse,"Mouse sensitivity",look,25,650));
    rows.push(sensitivity(Action::Aim,"Aim sensitivity",aim,10,200));
    rows.push(toggle_row(Action::Enabled,1,"Mouse and keyboard","Enable the mouse and keyboard mapping (controller-only startup mode cannot be overridden).",mouse::live_enabled(),true));
    rows.push(toggle_row(Action::Invert,1,"Invert mouse Y","Invert vertical camera movement.",mouse::look_invert_y(),true));
    rows.push(toggle_row(Action::Wheel,1,"Invert wheel scroll","Reverse the mouse wheel.",mouse::wheel_invert(),true));
    rows.push(LiveRow::choice(Action::Center,1,"Vehicle camera auto-center","Available live only when the camera hook is installed; otherwise change this before launching.",strings(&["on","auto","off"]),mouse::vehicle_auto_center_mode().as_str(),crate::vehicle::auto_center_hook_active()));
    let triggers=std::env::var("LARP_DS_TRIGGERS").ok().as_deref()!=Some("0");
    let haptics=super::dualsense_haptics_live();
    for (key,env,label,values,default,editable) in [
        ("ds_trigger_strength","LARP_DS_TRIGGER_STRENGTH","Adaptive trigger strength",&["strong","medium","weak","off"][..],"strong",triggers),
        ("ds_lightbar","LARP_DS_LIGHTBAR","Controller lightbar",&["dynamic","off","blue","red","amber","magenta","white"][..],"dynamic",triggers),
        ("ds_haptics","LARP_DS_HAPTICS","DualSense USB haptics",&["auto","1","0"][..],"auto",haptics),
        ("haptics_gain","LARP_HAPTICS_GAIN_DB","Haptics gain (dB)",&["0","4","6","8","10","12","14"][..],"8",haptics),
    ] {
        let value=std::env::var(env).ok().filter(|v|v!="default")
            .or_else(||crate::settings::vi_panel_value(key)).unwrap_or_else(||default.into());
        // A live edit takes precedence over the startup environment.
        let value=crate::settings::vi_panel_value(key).filter(|v|v!="default").unwrap_or(value);
        rows.push(LiveRow::choice(Action::DualSense(key),1,label,
            if editable{"Applies immediately and persists."}else{"Enable its hook in VI Settings before launching."},
            strings(values),&value,editable));
    }
    let mode=crate::settings::vi_panel_value("display_mode").or_else(||std::env::var("LARP_DISPLAY_MODE").ok()).unwrap_or_else(||"borderless".into());
    rows.push(LiveRow::choice(Action::Mode,0,"Window mode","Switch windowed / borderless without recreating the renderer.",strings(&["windowed","borderless"]),&mode,true));
    let kind=fg_kind().unwrap_or("Unavailable");
    let requested=dlssfg::vi_requested_multiplier();
    let multiplier=requested.min(*fg_values().last().unwrap_or(&0));
    let mut fg=LiveRow::choice(Action::Fg,4,"Frame generation",
        &format!("{kind}. Vi Fg X2 uses independent FSR 3.1.6 optical flow, SDR 2x only. F2 toggles; native FPS is unchanged by the display multiplier."),
        fg_values().iter().map(|n|if *n==0{"off".into()}else{format!("{n}x")}).collect(),
        &if multiplier<2{"off".into()}else{format!("{multiplier}x")},fg_kind().is_some());
    fg.shown=if multiplier==2 && kind==dlssfg::vi_generator_label(dlssfg::Generator::Fsr) {kind.into()} else {format!("{} / {kind}",fg.choices[fg.value])};
    rows.push(fg);
    let mode=match perf::size(){perf::Size::Off=>"off",perf::Size::Small=>"mini",perf::Size::Medium=>"medium"};
    rows.push(LiveRow::choice(Action::Perf,3,"Performance panel","Off, compact FPS, or detailed performance metrics.",strings(&["off","mini","medium"]),mode,true));
    for (k,label,choices,default) in [
        ("panel_corner","Panel position",&["top-left","top-right","bottom-left","bottom-right"][..],"top-left"),
        ("panel_scale","Panel scale",&["50","60","70","80","90","100","110","120","130","140","150"][..],"100"),
        ("panel_opacity","Panel opacity",&["0","25","50","75","100"][..],"50"),
        ("panel_color","Panel color",&["black","plum","graphite","navy","petrol","forest","wine","violet","brown","midnight"][..],"black"),
        ("panel_small_detail","Panel frame-time detail",&["0","1"][..],"1"),
    ]{
        rows.push(LiveRow::choice(Action::Panel(k),3,label,"Applies to the performance panel immediately and persists.",strings(choices),&panel_choice(k,default),true));
    }
    for o in crate::settings::vi_live_options(){
        let mut help=o.about.to_owned();
        if o.experimental{help.push_str(" Experimental title setting; visual or performance impact is not yet verified.");}
        if !o.editable{help.push_str(" Not available live for this title layout; change before launch.");}
        rows.push(LiveRow{action:Action::Native(o.key),tab:tab_for(o.key),label:o.label.into(),help,choices:o.choices,value:o.current,shown:o.shown,editable:o.editable});
    }
    if mouse::vi_has_bindings(){
        for (action,slot,shown) in mouse::vi_binding_rows(){
            rows.push(LiveRow{action:Action::ViBind(action,slot),tab:2,label:format!("{action} / slot {}",slot+1),help:"Enter or click the value to bind a key or mouse button. Delete clears the slot; Esc cancels. Duplicate and reserved keys are refused.".into(),choices:Vec::new(),value:0,shown,editable:true});
        }
    }else{
        rows.push(LiveRow::choice(Action::Profile,2,"Native controls profile","Selecting a profile replaces native bindings. VI custom mapping is managed separately.",strings(&["modern","classic","custom"]),mouse::profile().as_str(),true));
        rows.push(LiveRow::choice(Action::ResetControls,2,"Reset native bindings","Select a preset and press Enter to apply it.",strings(&["Cancel","Modern PC","Standard FPS"]),"Cancel",true));
        for m in mouse::CONTROLS{
            rows.push(LiveRow{action:Action::NativeBind(m.key),tab:2,label:m.label.into(),help:format!("{} Enter or click the value to rebind; Delete clears.",m.about),choices:Vec::new(),value:0,shown:mouse::format_binding(m.key),editable:true});
        }
    }
    rows
}
struct Panel {
    rows:Vec<LiveRow>, tab:usize, row:usize, top:usize,
    note:String, capture:Option<Action>, preset:usize,
}
impl Panel{
    fn new()->Self{Self{rows:make_rows(),tab:0,row:0,top:0,note:"Changes apply immediately. Reset/startup options are in VI Settings.".into(),capture:None,preset:0}}
    fn indices(&self)->Vec<usize>{self.rows.iter().enumerate().filter_map(|(i,r)|(r.tab==self.tab).then_some(i)).collect()}
    fn selected(&self)->Option<&LiveRow>{self.indices().get(self.row).and_then(|&i|self.rows.get(i))}
    fn clamp(&mut self){
        let n=self.indices().len();
        self.row=self.row.min(n.saturating_sub(1));
        if self.row<self.top{self.top=self.row;}
        if self.row>=self.top+VISIBLE{self.top=self.row+1-VISIBLE;}
        self.top=self.top.min(n.saturating_sub(VISIBLE));
    }
    fn navigate(&mut self,n:i32){self.row=(self.row as i32+n).clamp(0,self.indices().len().saturating_sub(1)as i32)as usize;self.clamp();}
    fn tab(&mut self,n:usize){self.tab=n%TABS.len();self.row=0;self.top=0;self.capture=None;self.preset=0;}
    fn refresh(&mut self){self.rows=make_rows();self.clamp();}
    fn step(&mut self,d:i32){
        let Some(row)=self.selected().cloned()else{return};
        if !row.editable {self.note="Not live on this run. Use the launcher.".into();return;}
        if matches!(row.action,Action::NativeBind(_)|Action::ViBind(_, _)){self.capture=Some(row.action);self.note="Press the new key or mouse button. Delete clears, Esc cancels.".into();return;}
        if row.action==Action::ResetControls{self.preset=(self.preset as i32+d).rem_euclid(3)as usize;return;}
        if row.choices.is_empty(){return;}
        let i=(row.value as i32+d).rem_euclid(row.choices.len()as i32)as usize;
        let val=&row.choices[i];
        let result=apply_row(row.action,val);
        self.note=result.unwrap_or_else(|e|format!("Not applied: {e}"));
        self.refresh();
    }
    fn confirm(&mut self){
        if self.selected().is_some_and(|r|r.action==Action::ResetControls){
            let result=match self.preset{1=>mouse::reset_defaults().map(|_|"Native PC defaults restored.".into()),2=>mouse::reset_standard_fps().map(|_|"Standard FPS bindings restored.".into()),_=>Ok("Cancelled.".into())};
            self.note=result.unwrap_or_else(|e|e);self.preset=0;self.refresh();
        }else{self.step(1);}
    }
    fn bind(&mut self,key:Option<u8>){
        let Some(action)=self.capture.take()else{return};
        let result=match action{
            Action::NativeBind(k)=>match key{Some(v)=>mouse::rebind_control(k,v).map(|_|()),None=>mouse::clear_control(k).map(|_|())},
            Action::ViBind(k,i)=>mouse::vi_rebind_slot(k,i,key),
            _=>Err("Not a binding".into()),
        };
        self.note=result.map(|_|"Binding saved and active.".into()).unwrap_or_else(|e|format!("Binding refused: {e}"));self.refresh();
    }
}
fn apply_row(action:Action,v:&str)->Result<String,String>{
    match action{
        Action::Native(k)=>return crate::settings::vi_set_live(k,v),
        Action::Mouse|Action::Aim=>{
            let (mut look,mut aim)=mouse::vi_sensitivity();
            let n=v.parse::<u32>().map_err(|_|"Invalid sensitivity")?;
            if action==Action::Mouse{look=n;}else{aim=n;}
            mouse::vi_set_sensitivity(look,aim)?;
        }
        Action::Fg=>{
            let n=if v=="off"{0}else{v.trim_end_matches('x').parse::<u32>().map_err(|_|"Invalid multiplier")?};
            crate::settings::vi_set_multiplier(n)?;
            save_values(&[("VI_FRAMEGEN",n.to_string())]).map_err(|e|e.to_string())?;
            if n>0{LAST_FG.store(n-1,Ordering::Relaxed);}
        }
        Action::Enabled=>{mouse::set_live_enabled(v=="on")?;}
        Action::Invert=>{mouse::set_invert_y(v=="on")?;}
        Action::Wheel=>{mouse::set_wheel_invert(v=="on")?;}
        Action::Center=>{if !crate::vehicle::auto_center_hook_active(){return Err("Camera hook not live".into())}mouse::set_vehicle_auto_center_mode(mouse::AutoCenterMode::parse(v).ok_or("Invalid camera mode")?)?;}
        Action::Mode=>{
            if !larp_gpu::set_borderless(v=="borderless"){return Err("Window mode could not be changed live".into());}
            crate::settings::vi_set_panel_value("display_mode",v)?;
            save_values(&[("VI_FULLSCREEN",if v=="borderless"{"1"}else{"0"}.into())]).map_err(|e|e.to_string())?;
        }
        Action::Perf=>{
            let (size,n)=match v{"off"=>(perf::Size::Off,0),"mini"=>(perf::Size::Small,1),"medium"=>(perf::Size::Medium,2),_=>return Err("Invalid panel size".into())};
            save_values(&[("VI_PERF_SIZE",n.to_string()),("VI_FPS_HUD",if n>0{"1"}else{"0"}.into())]).map_err(|e|e.to_string())?;
            perf::set_size(size);
        }
        Action::Panel(k)=>{
            crate::settings::vi_set_panel_value(k,v)?;
            if !larp_gpu::overlay::panels::set(k,v){return Err("Unknown panel setting".into());}
        }
        Action::DualSense(k)=>{
            match k {
                "ds_trigger_strength" if ["strong","medium","weak","off"].contains(&v)=>{
                    super::set_dualsense_trigger_intensity(v);
                }
                "ds_lightbar" if ["dynamic","off","blue","red","amber","magenta","white"].contains(&v)=>{
                    super::set_dualsense_lightbar(Some(v));
                }
                "ds_haptics" if ["auto","1","0"].contains(&v)=>{
                    if !super::set_dualsense_haptics(v){return Err("Haptics hook requires restart.".into());}
                }
                "haptics_gain" if ["0","4","6","8","10","12","14"].contains(&v)=>{
                    if !super::dualsense_haptics_live(){return Err("Haptics hook requires restart.".into());}
                    super::set_dualsense_haptics_gain_db(v.parse::<f32>().map_err(|_|"Invalid gain")?);
                }
                _=>return Err("Invalid controller setting".into())
            }
            crate::settings::vi_set_panel_value(k,v)?;
        }
        Action::Profile=>{mouse::set_profile(mouse::Profile::parse(v).ok_or("Invalid profile")?)?;}
        _=>return Err("Choose a key or confirm the preset".into()),
    }
    Ok("Applied and saved.".into())
}
pub(super) fn pad_input(chord:bool,nav:u32)->bool{
    static CHORD:AtomicBool=AtomicBool::new(false);
    static HELD:std::sync::atomic::AtomicU32=std::sync::atomic::AtomicU32::new(0);
    let was=CHORD.swap(chord,Ordering::Relaxed);
    let pressed=chord&&!was;
    let prior=HELD.swap(nav,Ordering::Relaxed);
    if pressed&&!larp_gpu::pipeline::holding_input(){
        let owner=unsafe{wm::GetForegroundWindow()};let mut pid=0;unsafe{wm::GetWindowThreadProcessId(owner,&mut pid);}
        if pid==std::process::id(){toggle(owner);}
        return true;
    }
    if ACTIVE.load(Ordering::Acquire){
        let hwnd=WINDOW.load(Ordering::Acquire)as HWND;
        if !hwnd.is_null()&&!chord{
            for(i,k)in [kb::VK_UP,kb::VK_DOWN,kb::VK_LEFT,kb::VK_RIGHT,kb::VK_RETURN,kb::VK_ESCAPE,kb::VK_PRIOR,kb::VK_NEXT].into_iter().enumerate(){
                if (nav&!prior)&(1<<i)!=0{unsafe{wm::PostMessageW(hwnd,wm::WM_KEYDOWN,k as usize,0);}}
            }
        }
        return true;
    }
    chord
}
fn merge_settings(old: &str, updates: &[(&str, String)]) -> String {
    let mut text = String::new();
    for line in old.lines() {
        let key = line.split_once('=').map(|(k, _)| k.trim());
        if !updates.iter().any(|(k, _)| Some(*k) == key) {
            text.push_str(line);
            text.push_str("\r\n");
        }
    }
    for (key, value) in updates {
        text.push_str(&format!("{key}={value}\r\n"));
    }
    text
}

pub(super) fn save_values(updates: &[(&str, String)]) -> std::io::Result<()> {
    use std::io::ErrorKind;
    if updates.is_empty() { return Ok(()); }
    let _writer=SETTINGS_WRITER.lock().unwrap_or_else(|e|e.into_inner());
    let path = settings_file().ok_or_else(|| std::io::Error::new(ErrorKind::NotFound, "settings path"))?;
    let old = match std::fs::read_to_string(&path) {
        Ok(v) => v,
        Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir)?; }
    let pending = path.with_extension(format!("vi-live-{}.tmp", std::process::id()));
    std::fs::write(&pending, merge_settings(old.trim_start_matches('\u{feff}'), updates))?;
    let result = std::fs::rename(&pending, &path);
    if result.is_err() { let _ = std::fs::remove_file(pending); }
    result
}

thread_local! {
    static STATE: RefCell<Option<Panel>> = const { RefCell::new(None) };
    static OWNER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static RESTORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Only the game's foreground window can open the panel. The UI thread owns
/// the popup and all GDI objects; a closed popup costs no rendering work.
fn toggle(owner: HWND) {
    if ACTIVE.load(Ordering::Acquire) {
        let hwnd = WINDOW.load(Ordering::Acquire) as HWND;
        // SAFETY: posting an ordinary close message, never calling a foreign procedure.
        if !hwnd.is_null() { unsafe { wm::PostMessageW(hwnd, wm::WM_CLOSE, 0, 0); } }
        return;
    }
    if owner.is_null() || ACTIVE.swap(true, Ordering::AcqRel) { return; }
    SWALLOW.store(true,Ordering::Relaxed);
    let owner = owner as usize;
    if std::thread::Builder::new().name("VI live settings".into()).spawn(move || {
        run(owner as HWND);
        WINDOW.store(0, Ordering::Release);

        ACTIVE.store(false, Ordering::Release);
        tracing::info!("live settings closed");
    }).is_err() {

        ACTIVE.store(false, Ordering::Release);
    }
}

fn run(owner: HWND) {
    // SAFETY: this new thread owns the UI window, handles, and message loop.
    unsafe {
        let mut pid = 0;
        if wm::GetWindowThreadProcessId(owner, &mut pid) == 0 || pid != std::process::id() { return; }
        let instance = GetModuleHandleW(std::ptr::null());
        static CLASS: OnceLock<bool> = OnceLock::new();
        if !*CLASS.get_or_init(|| {
            let class = wm::WNDCLASSW {
                style: wm::CS_HREDRAW | wm::CS_VREDRAW,
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: wm::LoadCursorW(null_mut(), wm::IDC_ARROW),
                lpszClassName: PANEL_CLASS,
                ..std::mem::zeroed()
            };
            wm::RegisterClassW(&class) != 0
        }) { tracing::warn!("live settings class registration failed"); return; }
        STATE.with(|s| *s.borrow_mut() = Some(Panel::new()));
        OWNER.with(|s| s.set(owner as usize));
        let mut rect = RECT::default();
        if wm::GetWindowRect(owner, &mut rect) == 0 { return; }
        let x = rect.left + ((rect.right - rect.left - W) / 2).max(0);
        let y = rect.top + ((rect.bottom - rect.top - H) / 2).max(0);
        let hwnd = wm::CreateWindowExW(wm::WS_EX_TOOLWINDOW, PANEL_CLASS, w!("VI - Live settings"),
            wm::WS_POPUP | wm::WS_BORDER, x, y, W, H, owner, null_mut(), instance, std::ptr::null());
        if hwnd.is_null() { tracing::warn!("live settings window creation failed"); return; }
        WINDOW.store(hwnd as usize, Ordering::Release);
        wm::ShowWindow(hwnd, wm::SW_SHOW);
        wm::SetForegroundWindow(hwnd);
        wm::SetTimer(hwnd, 1, 500, None);
        tracing::info!(window = hwnd as usize, "live settings opened");
        let mut msg: wm::MSG = std::mem::zeroed();
        while wm::GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            wm::TranslateMessage(&msg);
            wm::DispatchMessageW(&msg);
        }
        if wm::IsWindow(hwnd) != 0 { wm::DestroyWindow(hwnd); }

        if RESTORE.with(|r| r.get()) && wm::IsWindow(owner) != 0 {
            wm::SetForegroundWindow(owner);
        }
        STATE.with(|s| *s.borrow_mut() = None);
    }
}

fn fill(dc: gdi::HDC, x: i32, y: i32, width: i32, height: i32, colour: u32) {
    // SAFETY: DC is valid in WM_PAINT; temporary brush is freed after use.
    unsafe {
        let brush = gdi::CreateSolidBrush(colour);
        if !brush.is_null() {
            gdi::FillRect(dc, &RECT { left: x, top: y, right: x + width, bottom: y + height }, brush);
            gdi::DeleteObject(brush);
        }
    }
}
fn text(dc:gdi::HDC,x:i32,y:i32,value:&str,size:i32,bold:bool,colour:u32){
    let wide:Vec<u16>=value.encode_utf16().collect();
    unsafe{
        let font=gdi::CreateFontW(-size,0,0,0,if bold{600}else{400},0,0,0,1,0,0,5,0,
            if bold{w!("Bahnschrift SemiBold Condensed")}else{w!("Verdana")});
        let previous=if font.is_null(){null_mut()}else{gdi::SelectObject(dc,font)};
        gdi::SetBkMode(dc,1);gdi::SetTextColor(dc,colour);
        gdi::TextOutW(dc,x,y,wide.as_ptr(),wide.len()as i32);
        if !previous.is_null(){gdi::SelectObject(dc,previous);}if !font.is_null(){gdi::DeleteObject(font);}
    }
}
fn fitted(s:&str,n:usize)->String{
    if s.chars().count()<=n{s.into()}else{s.chars().take(n.saturating_sub(1)).collect::<String>()+"..."}
}
fn wrapped(dc:gdi::HDC,x:i32,mut y:i32,s:&str,columns:usize,max:usize,col:u32){
    let mut lines=Vec::new();let mut line=String::new();
    for word in s.split_whitespace(){if line.chars().count()+word.chars().count()+1>columns&&!line.is_empty(){lines.push(std::mem::take(&mut line));}if !line.is_empty(){line.push(' ');}line.push_str(word);}
    if !line.is_empty(){lines.push(line);}
    for l in lines.into_iter().take(max){text(dc,x,y,&fitted(&l,columns+3),15,false,col);y+=23;}
}
fn gradient(dc:gdi::HDC){
    let mix=|a:f32,b:f32,t:f32|a+(b-a)*t;
    let tl=[90.,46.,99.];let tr=[146.,77.,138.];let bl=[69.,36.,86.];let br=[91.,37.,101.];
    for y in 0..24{for x in 0..40{
        let fy=y as f32/23.;let fx=x as f32/39.;
        let c:[u32;3]=std::array::from_fn(|i|mix(mix(tl[i],tr[i],fx),mix(bl[i],br[i],fx),fy)as u32);
        fill(dc,x*W/40,y*H/24,(x+1)*W/40-x*W/40,(y+1)*H/24-y*H/24,rgb(c[0],c[1],c[2]));
    }}
}
fn tab_shape(dc:gdi::HDC,x:i32,y:i32,width:i32,active:bool){
    unsafe{
        let brush=gdi::CreateSolidBrush(if active{TEXT}else{BORDER});
        let prior=gdi::SelectObject(dc,brush);
        let pts=[POINT{x:x+6,y},POINT{x:x+width,y},POINT{x:x+width-6,y:y+30},POINT{x,y:y+30}];
        gdi::Polygon(dc,pts.as_ptr(),4);
        gdi::SelectObject(dc,prior);gdi::DeleteObject(brush);
    }
}
fn draw(dc:gdi::HDC,p:&Panel){
    gradient(dc);
    text(dc,24,16,"VI / SETTINGS",29,true,TEXT);
    let(fps,shown)=perf::fps_rates();
    text(dc,720,24,&format!("Render {:.1}   /   Display {:.1} FPS",fps,if shown>0.{shown}else{fps}),15,true,TEXT);
    text(dc,W-39,15,"X",27,true,TEXT);
    for(i,name)in TABS.iter().enumerate(){
        let x=22+i as i32*119;tab_shape(dc,x,70,113,i==p.tab);text(dc,x+12,76,name,17,true,if i==p.tab{DARK}else{TEXT});
    }
    text(dc,26,111,TABS[p.tab],23,true,TEXT);
    let ids=p.indices();
    for (slot,&i)in ids.iter().skip(p.top).take(VISIBLE).enumerate(){
        let row=&p.rows[i];let y=FIRST_Y+slot as i32*ROW_H;let picked=p.row==p.top+slot;
        if picked{
            for band in 0..20 {let t=band as u32;let col=rgb((251*(19-t)+213*t)/19,(243*(19-t)+162*t)/19,(237*(19-t)+212*t)/19);fill(dc,22+band*(LIST_RIGHT-22)/20,y,(band+1)*(LIST_RIGHT-22)/20-band*(LIST_RIGHT-22)/20,ROW_H-3,col);}
        }else{fill(dc,24,y+ROW_H-3,LIST_RIGHT-30,1,BORDER);}
        let ink=if picked{DARK}else if row.editable{TEXT}else{DIM};
        text(dc,34,y+13,&fitted(&row.label,36),17,true,ink);
        let shown=if row.action==Action::ResetControls{row.choices[p.preset].clone()}else if row.action==Action::Native("frame_rate")&&row.shown=="1000"{"Uncapped".into()}else if matches!(row.action,Action::Mouse|Action::Aim){format!("{}%",row.shown)}else{row.shown.clone()};
        text(dc,421,y+14,&fitted(&shown,23),15,false,ink);
        if row.editable{if row.choices.is_empty(){text(dc,620,y+12,"Edit",15,true,ink);}else{text(dc,608,y+12,"<",18,true,ink);text(dc,642,y+12,">",18,true,ink);}}
    }
    if ids.len()>VISIBLE{let h=(VISIBLE as i32*ROW_H-2)*VISIBLE as i32/ids.len()as i32;let y=FIRST_Y+(p.top as i32*(VISIBLE as i32*ROW_H-h))/(ids.len()-VISIBLE)as i32;fill(dc,674,y,5,h,IVORY);}
    text(dc,24,620,&format!("{} / {}",if ids.is_empty(){0}else{p.row+1},ids.len()),15,false,MUTED);
    if let Some(row)=p.selected(){
        text(dc,708,113,&fitted(&row.label,35),24,true,TEXT);fill(dc,708,142,384,2,ACCENT);
        wrapped(dc,708,160,&row.help,43,9,TEXT);
        text(dc,708,393,"CURRENT VALUE",18,true,ACCENT);
        wrapped(dc,708,423,&row.shown,40,3,TEXT);
        if !row.choices.is_empty(){text(dc,708,496,&format!("{} / {} choices",row.value+1,row.choices.len()),15,false,MUTED);}
    }
    let note=if p.capture.is_some(){"Press a key / mouse button. Delete clears. Esc cancels."}else{&p.note};
    wrapped(dc,708,555,note,43,3,IVORY);
    fill(dc,22,650,W-44,1,BORDER);
    text(dc,24,660,"Q / E tabs     Up / Down select     Left / Right change     Enter choose / bind     Esc / F1 close",14,false,TEXT);
}
fn coord(lparam: LPARAM) -> (i32, i32) {
    (lparam as u16 as i16 as i32, (lparam >> 16) as u16 as i16 as i32)
}

extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: all window/GDI calls are for the panel on its own UI thread.
    unsafe {
        match msg {
            wm::WM_PAINT => {
                let mut paint: gdi::PAINTSTRUCT = std::mem::zeroed();
                let dc = gdi::BeginPaint(hwnd, &mut paint);
                if !dc.is_null() {
                    let memory = gdi::CreateCompatibleDC(dc);
                    let bitmap = if memory.is_null() { null_mut() } else { gdi::CreateCompatibleBitmap(dc, W, H) };
                    let prior = if bitmap.is_null() { null_mut() } else { gdi::SelectObject(memory, bitmap) };
                    let target = if prior.is_null() { dc } else { memory };
                    STATE.with(|s| if let Some(p) = s.borrow().as_ref() { draw(target, p); });
                    if !prior.is_null() {
                        gdi::BitBlt(dc,0,0,W,H,memory,0,0,gdi::SRCCOPY);
                        gdi::SelectObject(memory, prior);
                    }
                    if !bitmap.is_null() { gdi::DeleteObject(bitmap); }
                    if !memory.is_null() { gdi::DeleteDC(memory); }
                    gdi::EndPaint(hwnd, &paint);
                }
                return 0;
            }
            wm::WM_ERASEBKGND => return 1,
            wm::WM_TIMER => {
                let owner = OWNER.with(|o| o.get()) as HWND;
                if wm::IsWindow(owner) == 0 { wm::DestroyWindow(hwnd); }
                else { gdi::InvalidateRect(hwnd, std::ptr::null(), 0); }
                return 0;
            }
            wm::WM_KEYDOWN => {
                let key=wparam as u16;
                let mut close=false;
                STATE.with(|s|{
                    let mut state=s.borrow_mut();let Some(p)=state.as_mut()else{return;};
                    if p.capture.is_some(){
                        if key==kb::VK_ESCAPE{p.capture=None;p.note="Binding cancelled.".into();}
                        else if key==kb::VK_DELETE{p.bind(None);}
                        else if key<=255&&(lparam&(1<<30))==0{p.bind(Some(key as u8));}
                        return;
                    }
                    match key{
                        kb::VK_ESCAPE|kb::VK_F1=>close=true,
                        kb::VK_UP=>p.navigate(-1),kb::VK_DOWN=>p.navigate(1),
                        kb::VK_LEFT=>p.step(-1),kb::VK_RIGHT=>p.step(1),
                        kb::VK_PRIOR|0x51=>p.tab((p.tab+TABS.len()-1)%TABS.len()),
                        kb::VK_NEXT|kb::VK_TAB|0x45=>p.tab(p.tab+1),
                        kb::VK_RETURN|kb::VK_SPACE=>p.confirm(),
                        kb::VK_DELETE=>{if let Some(row)=p.selected(){if matches!(row.action,Action::NativeBind(_)|Action::ViBind(_, _)){p.capture=Some(row.action);p.bind(None);}}},
                        _=>{}
                    }
                });
                if close{wm::PostMessageW(hwnd,wm::WM_CLOSE,0,0);}
                gdi::InvalidateRect(hwnd,std::ptr::null(),0);return 0;
            }
            wm::WM_MOUSEWHEEL=>{
                let delta=(wparam>>16)as u16 as i16;
                STATE.with(|s|{if let Some(p)=s.borrow_mut().as_mut(){if p.capture.is_none(){p.navigate(if delta>0{-3}else{3});}}});
                gdi::InvalidateRect(hwnd,std::ptr::null(),0);return 0;
            }
            wm::WM_LBUTTONDOWN|wm::WM_RBUTTONDOWN|wm::WM_MBUTTONDOWN|wm::WM_XBUTTONDOWN=>{
                let(x,y)=coord(lparam);let mut close=false;
                STATE.with(|s|{
                    let mut state=s.borrow_mut();let Some(p)=state.as_mut()else{return;};
                    if p.capture.is_some(){p.bind(Some(match msg{wm::WM_LBUTTONDOWN=>1,wm::WM_RBUTTONDOWN=>2,wm::WM_MBUTTONDOWN=>4,_=>if(wparam>>16)&0xffff==1{5}else{6}}));return;}
                    if msg!=wm::WM_LBUTTONDOWN{return;}
                    if x>=W-50&&y<55{close=true;return;}
                    if (70..100).contains(&y)&&(22..22+119*TABS.len()as i32).contains(&x){p.tab(((x-22)/119)as usize);return;}
                    if (FIRST_Y..FIRST_Y+VISIBLE as i32*ROW_H).contains(&y)&&(22..LIST_RIGHT).contains(&x){
                        let at=p.top+((y-FIRST_Y)/ROW_H)as usize;
                        if at<p.indices().len(){p.row=at;p.clamp();if x>=603{p.step(if x<632{-1}else{1});}else if x>=415&&p.selected().is_some_and(|r|r.choices.is_empty()){p.confirm();}}
                    }
                });
                if close{wm::PostMessageW(hwnd,wm::WM_CLOSE,0,0);}
                gdi::InvalidateRect(hwnd,std::ptr::null(),0);return 0;
            }
            wm::WM_CLOSE => {
                RESTORE.with(|r| r.set(wm::GetForegroundWindow() == hwnd));
                wm::DestroyWindow(hwnd); return 0;
            }
            wm::WM_DESTROY => {
                wm::KillTimer(hwnd, 1);
                wm::PostQuitMessage(0); return 0;
            }
            _ => {}
        }
        wm::DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_live_tabs_are_in_range(){
        for def in larp_game::settings::SETTINGS{
            if def.when==larp_game::settings::When::Now{assert!(tab_for(def.key)<TABS.len());}
        }
        assert_eq!(tab_for("rt_dynamic_shadows"),6);
        assert_eq!(tab_for("water_quality"),8);
    }
    #[test]
    fn live_panel_save_preserves_unrelated_settings() {
        let old="# existing\r\nVICTORY_CARD_BUFFERS_MIN_KB=64\r\nVI_MOUSE_PERCENT=100\r\nVI_FRAMEGEN=2\r\n";
        let result=merge_settings(old,&[("VI_MOUSE_PERCENT","250".into())]);
        assert!(result.contains("VICTORY_CARD_BUFFERS_MIN_KB=64"));
        assert!(result.contains("VI_FRAMEGEN=2"));
        assert!(result.contains("VI_MOUSE_PERCENT=250"));
        assert!(!result.contains("VI_MOUSE_PERCENT=100"));
    }
}
