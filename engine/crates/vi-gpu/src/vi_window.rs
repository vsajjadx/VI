//! Presentation gate: only windows belonging to this VI process are cloaked.
pub mod identity;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool,AtomicUsize,Ordering};
use std::sync::Mutex;
type Hwnd=*mut c_void;
static GATE:AtomicBool=AtomicBool::new(false);
static ROOT:AtomicUsize=AtomicUsize::new(0);
static CLOAKED:Mutex<Vec<usize>>=Mutex::new(Vec::new());
#[link(name="dwmapi")]
unsafe extern "system" { fn DwmSetWindowAttribute(hwnd:Hwnd,attribute:u32,value:*const c_void,size:u32)->i32; }
#[link(name="user32")]
unsafe extern "system" {
    fn ShowWindow(hwnd:Hwnd,cmd:i32)->i32;
    fn IsWindow(hwnd:Hwnd)->i32;
    fn GetAncestor(hwnd:Hwnd,flags:u32)->Hwnd;
    fn SetForegroundWindow(hwnd:Hwnd)->i32;
}
pub fn arm_gate(){GATE.store(true,Ordering::Release);}
pub fn gate_active()->bool{GATE.load(Ordering::Acquire)}
pub fn has_presentation()->bool{ROOT.load(Ordering::Acquire)!=0}
pub fn gate_created(hwnd:Hwnd,visible:bool){
    if hwnd.is_null() || !gate_active(){return}
    let mut windows=CLOAKED.lock().unwrap_or_else(|e|e.into_inner());
    if gate_active(){
        if !windows.contains(&(hwnd as usize)){
            let yes:u32=1;
            let hr=unsafe{DwmSetWindowAttribute(hwnd,13,(&raw const yes).cast(),4)};
            if hr<0{println!("Error: VI cannot cloak preparation window: {hr:#x}");std::process::exit(1);}
            windows.push(hwnd as usize);
        }
    }
    drop(windows);
    if visible{unsafe{ShowWindow(hwnd,4);}}
}
pub fn shown(hwnd:Hwnd){
    if hwnd.is_null(){return}
    let root=unsafe{GetAncestor(hwnd,2)};
    let root=if root.is_null(){hwnd}else{root};
    gate_created(root,false);
    ROOT.store(root as usize,Ordering::Release);
}
pub fn wait_for_gate_ack()->Result<(),String>{
    let path=std::env::var_os("VI_START_ACK").map(std::path::PathBuf::from).ok_or("missing VI handoff path")?;
    let began=std::time::Instant::now();
    loop{
        match std::fs::read(&path){
            Ok(bytes) if bytes==b"VI_UI_HIDDEN_V1"=>{std::fs::remove_file(&path).map_err(|e|e.to_string())?;return Ok(())},
            Ok(_)=>return Err("invalid VI window handoff".into()),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            Err(e)=>return Err(e.to_string()),
        }
        if began.elapsed()>std::time::Duration::from_secs(60){return Err("VI preparation window handoff not acknowledged".into())}
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}
pub fn release_gate()->Result<(),String>{
    let mut windows=CLOAKED.lock().unwrap_or_else(|e|e.into_inner());
    let no:u32=0;
    for &hwnd in windows.iter(){
        let hwnd=hwnd as Hwnd;
        if unsafe{IsWindow(hwnd)}==0{continue}
        let hr=unsafe{DwmSetWindowAttribute(hwnd,13,(&raw const no).cast(),4)};
        if hr<0{return Err(format!("VI window release failed: {hr:#x}"))}
    }
    windows.clear();
    GATE.store(false,Ordering::Release);
    drop(windows);
    let root=ROOT.load(Ordering::Acquire) as Hwnd;
    if !root.is_null(){unsafe{SetForegroundWindow(root);}}
    println!("VI_WINDOW_RELEASED");
    Ok(())
}
