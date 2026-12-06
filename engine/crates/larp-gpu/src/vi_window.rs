
// VI application identity and window branding. Only applies to the actual
// presentation window, never to the desktop or a third-party application.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool,AtomicUsize,Ordering};
type Hwnd=*mut c_void;
const WM_SETCURSOR:u32=0x20;
const WM_SETICON:u32=0x80;
const WM_SETTEXT:u32=0x0c;
const GTA_TITLE:[u16;7]=[71,84,65,95,86,73,0];
pub const WM_VI_BRAND:u32=0x8000+0x56;
pub const WM_VI_CURSOR:u32=0x8000+0x57;
static SHOWN:AtomicUsize=AtomicUsize::new(0);
static ROOT:AtomicUsize=AtomicUsize::new(0);
static CURSOR_VISIBLE:AtomicBool=AtomicBool::new(false);
static GATE:AtomicBool=AtomicBool::new(false);
static CLOAKED:std::sync::Mutex<Vec<usize>>=std::sync::Mutex::new(Vec::new());
#[link(name="dwmapi")]
unsafe extern "system"{
 fn DwmSetWindowAttribute(hwnd:Hwnd,attribute:u32,value:*const c_void,size:u32)->i32;
}
pub fn arm_gate(){GATE.store(true,Ordering::Release);}
pub fn gate_active()->bool{GATE.load(Ordering::Acquire)}
pub fn gate_created(hwnd:Hwnd,visible:bool){
 if hwnd.is_null()||!gate_active(){return}
 let mut windows=CLOAKED.lock().unwrap_or_else(|e|e.into_inner());
 if !gate_active(){return}
 if !windows.contains(&(hwnd as usize)){
  let yes:u32=1;
  let hr=unsafe{DwmSetWindowAttribute(hwnd,13,(&raw const yes).cast(),4)};
  if hr<0{println!("Error: VI cannot cloak preparation window: {hr:#x}");std::process::exit(1);}
  windows.push(hwnd as usize);
 }
 // The ordinary visible style is retained for DXGI/title initialization,
 // while DWM keeps the window from appearing on screen.
 drop(windows);if visible{unsafe{ShowWindow(hwnd,4);}}
}
pub fn wait_for_gate_ack()->Result<(),String>{
 let path=std::env::var_os("LARP_VI_START_ACK").map(std::path::PathBuf::from).ok_or("missing UI handoff path")?;
 let began=std::time::Instant::now();
 loop{
  match std::fs::read(&path){
   Ok(bytes) if bytes==b"VI_UI_HIDDEN_V1"=>{std::fs::remove_file(&path).map_err(|e|e.to_string())?;return Ok(())},
   Ok(_)=>return Err("invalid UI handoff".into()),
   Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
   Err(e)=>return Err(e.to_string()),
  }
  if began.elapsed()>std::time::Duration::from_secs(60){return Err("UI handoff not acknowledged".into())}
  std::thread::sleep(std::time::Duration::from_millis(25));
 }
}
pub fn release_gate(){
 let mut windows=CLOAKED.lock().unwrap_or_else(|e|e.into_inner());
 GATE.store(false,Ordering::Release);
 let no:u32=0;
 for hwnd in windows.drain(..){unsafe{DwmSetWindowAttribute(hwnd as Hwnd,13,(&raw const no).cast(),4);}}
 drop(windows);
 let hwnd=ROOT.load(Ordering::Acquire) as Hwnd;
 if !hwnd.is_null(){unsafe{SetForegroundWindow(hwnd);PostMessageW(hwnd,WM_VI_BRAND,0,0);}}
 println!("VI_WINDOW_RELEASED");
}

#[link(name="user32")]
unsafe extern "system"{
 fn GetForegroundWindow()->Hwnd;
 fn ShowWindow(hwnd:Hwnd,cmd:i32)->i32;
 fn SetForegroundWindow(hwnd:Hwnd)->i32;
 fn GetAncestor(hwnd:Hwnd,flags:u32)->Hwnd;
 fn GetSystemMetrics(index:i32)->i32;
 fn LoadImageW(instance:Hwnd,name:*const u16,kind:u32,w:i32,h:i32,flags:u32)->Hwnd;
 fn SendMessageW(hwnd:Hwnd,msg:u32,wparam:usize,lparam:isize)->isize;
 fn PostMessageW(hwnd:Hwnd,msg:u32,wparam:usize,lparam:isize)->i32;
 fn SetWindowTextW(hwnd:Hwnd,text:*const u16)->i32;
 fn DefWindowProcW(hwnd:Hwnd,msg:u32,wparam:usize,lparam:isize)->isize;
 fn SetCursor(cursor:Hwnd)->Hwnd;
 fn LoadCursorW(instance:Hwnd,name:*const u16)->Hwnd;
}
#[link(name="kernel32")]
unsafe extern "system"{fn GetModuleHandleW(name:*const u16)->Hwnd;}
#[link(name="shell32")]
unsafe extern "system"{fn SetCurrentProcessExplicitAppUserModelID(id:*const u16)->i32;}

pub fn initialize(){
 let id:Vec<u16>="VI.Engine".encode_utf16().chain([0]).collect();
 // SAFETY: NUL terminated string, process-local identity before window creation.
 let hr=unsafe{SetCurrentProcessExplicitAppUserModelID(id.as_ptr())};
 if hr<0{tracing::warn!(hr,"VI application identity could not be set");}
}
pub fn shown(hwnd:Hwnd){
 if hwnd.is_null(){return}
 let root=unsafe{GetAncestor(hwnd,2)};
 let root=if root.is_null(){hwnd}else{root};
 SHOWN.store(hwnd as usize,Ordering::Release);
 ROOT.store(root as usize,Ordering::Release);
 gate_created(root,false);
 // Never wait on the title thread from the render thread.
 unsafe{PostMessageW(root,WM_VI_BRAND,0,0);}
}
pub fn toggle_cursor(){
 let old=CURSOR_VISIBLE.fetch_xor(true,Ordering::AcqRel);
 let hwnd=ROOT.load(Ordering::Acquire) as Hwnd;
 if !hwnd.is_null(){unsafe{PostMessageW(hwnd,WM_VI_CURSOR,0,0);}}
 tracing::info!(visible=!old,"VI cursor visibility changed");
}
pub fn cursor_released()->bool{CURSOR_VISIBLE.load(Ordering::Acquire)}
pub fn message(hwnd:Hwnd,msg:u32,wparam:usize,lparam:isize)->Option<isize>{
 let root=ROOT.load(Ordering::Acquire) as Hwnd;
 if hwnd.is_null() || (hwnd!=root&&hwnd as usize!=SHOWN.load(Ordering::Acquire)){return None}
 match msg{
  WM_SETTEXT=>Some(unsafe{DefWindowProcW(hwnd,WM_SETTEXT,wparam,GTA_TITLE.as_ptr() as isize)}),
  WM_SETICON=>{
   // Enforce the executable's embedded icon, not the title's own icon.
   let (mx,my)=if wparam==1{(11,12)}else{(49,50)};
   let icon=unsafe{LoadImageW(GetModuleHandleW(std::ptr::null()),32512usize as *const u16,1,
       GetSystemMetrics(mx),GetSystemMetrics(my),0x8000)};
   if icon.is_null(){None}else{Some(unsafe{DefWindowProcW(hwnd,WM_SETICON,wparam,icon as isize)})}
  }
  WM_VI_BRAND=>{
   // Window-owner thread. Shared resource icons live for the process.
   let mut icons=0;
   unsafe{
    let module=GetModuleHandleW(std::ptr::null());
    for (kind,mx,my) in [(0usize,49,50),(1,11,12)]{
     let icon=LoadImageW(module,32512usize as *const u16,1,
         GetSystemMetrics(mx),GetSystemMetrics(my),0x8000);
     if !icon.is_null(){SendMessageW(hwnd,WM_SETICON,kind,icon as isize);icons+=1;}
    }
    SetWindowTextW(hwnd,GTA_TITLE.as_ptr());
    if GetForegroundWindow()==root&&!cursor_released(){SetCursor(std::ptr::null_mut());}
   }
   tracing::info!(icons,"VI presentation window identity applied");
   Some(0)
  }
  WM_VI_CURSOR=>{
   if unsafe{GetForegroundWindow()}==root{
    unsafe{
     let cursor=if cursor_released(){LoadCursorW(std::ptr::null_mut(),32512usize as *const u16)}else{std::ptr::null_mut()};
     SetCursor(cursor);
    }
   }
   Some(0)
  }
  WM_SETCURSOR if (lparam as u16)==1&&!cursor_released()=>{
   // HTCLIENT only; borders and other applications retain their cursors.
   if unsafe{GetForegroundWindow()}==root{
    unsafe{SetCursor(std::ptr::null_mut());}
    Some(1)
   }else{None}
  }
  _=>None
 }
}
