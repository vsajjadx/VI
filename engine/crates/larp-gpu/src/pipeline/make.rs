//! Host pipelines are made by workers, from the start on: every pipeline
//! the list of an earlier run names ([`listed`], `super::created`) and
//! every one the title creates is queued at once, and the title is kept at
//! its menu until the queue is empty ([`holding_input`]); progress is reported
//! to the launcher, never drawn over the game. Translating a shader and
//! the host driver's compile take from milliseconds to seconds each, and
//! the title draws with any of its 84,000 pipelines with no word before:
//! made at the first draw, each held the title's thread for its making
//! (one run: 1,050 first uses in 19 minutes of driving, 809 made by
//! title threads).
//!
//! A draw or dispatch whose pipeline is still not made (a first run has no
//! list, and the title creates its second batch 23 s before its world)
//! asks for it ahead of the queue and waits ([`ready`]).
//!
//! A graphics pipeline made before any draw asked for it is released as
//! soon as it is made ([`Pending::make`]): what its making leaves is its
//! cached blob on disk (`super::blobs`), compiled if the host had none or
//! refused the one it had, and the first draw with it makes it again from
//! that blob, in milliseconds, on the thread that asks ([`claim`]). Kept
//! alive, each of the 95,000 held its own cache of the driver's code and
//! its SPIR-V in the host's memory for the whole run (11.7 GB resident in
//! one run, the size of the blobs on disk), for the few thousand a
//! session draws with.
//!
//! A compute pipeline is kept from its making on, as the title holds its
//! own: it creates each of its few thousand before its world. They are the
//! slowest to make again from a blob, a thread that dispatches with one not
//! made makes it itself, and a dispatch dropped meanwhile loses what later
//! passes and frames read ([`Pending::lasting`]).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline};

/// A small, exact history of graphics pipelines actually requested and ready.
/// Unlike the creation book (all PSOs), it identifies what was drawn. Keep only
/// the most recent bounded set before the next game starts. A first session
/// may use the existing exact quad-variant history as a conservative seed.
const USED_GRAPHICS_FILE: &str = "vi-used-graphics-v1.txt";
fn used_limit() -> usize {
    static LIMIT: OnceLock<usize> = OnceLock::new();
    *LIMIT.get_or_init(|| std::env::var("LARP_VI_KEEP_USED_PSOS").ok().and_then(|v|v.parse().ok()).unwrap_or(4096usize).min(8192))
}
const RESIDENT_PHYSICAL_FLOOR: u64 = 4 << 30;
const RESIDENT_COMMIT_FLOOR: u64 = 4 << 30;
fn resident_headroom_ok(physical:Option<u64>,commit:Option<u64>)->bool{
    physical.is_some_and(|n|n>=RESIDENT_PHYSICAL_FLOOR)
        && commit.is_some_and(|n|n>=RESIDENT_COMMIT_FLOOR)
}
fn resident_commit_headroom()->Option<u64>{
    use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo,PERFORMANCE_INFORMATION};
    let size=std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    let mut info=PERFORMANCE_INFORMATION{cb:size,..Default::default()};
    // SAFETY: this is a writable, correctly sized system-information structure.
    if unsafe{K32GetPerformanceInfo(&mut info,size)}==0||info.PageSize==0||info.CommitLimit==0{
        return None
    }
    Some((info.CommitLimit.saturating_sub(info.CommitTotal) as u64).saturating_mul(info.PageSize as u64))
}
/// Optional retention only. Never withhold a pipeline already requested by a
/// title draw/dispatch. Stop new speculative retention for this process when
/// pressure is detected; already drawn PSOs are not evicted to avoid thrashing.
fn resident_memory_ok()->bool{
    static CHECKS:AtomicU64=AtomicU64::new(0);
    static LOW:AtomicBool=AtomicBool::new(false);
    static INIT:OnceLock<()>=OnceLock::new();
    let sample=||{
        let physical=crate::host::available_physical_ram();
        let commit=resident_commit_headroom();
        if !resident_headroom_ok(physical,commit)&&!LOW.swap(true,Ordering::AcqRel){
            tracing::warn!(physical_mib=?physical.map(|n|n>>20),commit_mib=?commit.map(|n|n>>20),
                "VI optional PSO retention stopped: memory reserve");
        }
    };
    INIT.get_or_init(||sample());
    if LOW.load(Ordering::Acquire){return false}
    if CHECKS.fetch_add(1,Ordering::Relaxed)%64==63{sample();}
    !LOW.load(Ordering::Acquire)
}
#[cfg(test)]
#[test]
fn vi_resident_headroom_requires_both_reserves(){
    assert!(resident_headroom_ok(Some(8<<30),Some(8<<30)));
    assert!(resident_headroom_ok(Some(4<<30),Some(4<<30)));
    assert!(!resident_headroom_ok(Some((4<<30)-1),Some(8<<30)));
    assert!(!resident_headroom_ok(Some(8<<30),Some((4<<30)-1)));
    assert!(!resident_headroom_ok(None,Some(8<<30)));
}
fn valid_used_key(k: &str) -> bool { k.len()==32 && k.bytes().all(|b|b.is_ascii_hexdigit()) }
#[derive(Default)]
struct UsedGraphics { order: VecDeque<String>, dirty: bool }
impl UsedGraphics {
    fn remember(&mut self, key: &str, limit: usize) {
        if limit==0 || !valid_used_key(key) { return; }
        if let Some(at)=self.order.iter().position(|k|k==key) { self.order.remove(at); }
        self.order.push_back(key.to_owned());
        while self.order.len()>limit { self.order.pop_front(); }
        self.dirty=true;
    }
}
fn used_history() -> &'static Mutex<UsedGraphics> {
    static USED: OnceLock<Mutex<UsedGraphics>>=OnceLock::new();
    USED.get_or_init(|| {
        let mut h=UsedGraphics::default(); let limit=used_limit();
        if let Some(dir)=super::created::catalog_dir(){
            if let Ok(text)=std::fs::read_to_string(dir.join(USED_GRAPHICS_FILE)){
                for key in text.lines(){h.remember(key,limit);}
            }
        }
        if let Some(dir)=super::blobs::dir() {
            match std::fs::read_to_string(dir.join(USED_GRAPHICS_FILE)) {
                Ok(text)=>for key in text.lines() {h.remember(key,limit);},
                Err(_)=>{
                    let mut keys:Vec<_>=super::created::quads().into_iter().filter(|k|valid_used_key(k)).collect();keys.sort();
                    for key in keys { h.remember(&key,limit);h.remember(&quad_key(&key),limit); }
                }
            }
        }
        h.dirty=false;Mutex::new(h)
    })
}
// Learn expensive *successful* graphics pipeline waits, rather than retaining
// every PSO. This budget is part of the existing retention limit, not extra.
const SLOW_GRAPHICS_FILE:&str="vi-slow-graphics-v1.txt";
const SLOW_MAX:usize=2048;
#[derive(Default)]
struct SlowGraphics{keys:HashMap<String,u64>,dirty:bool}
impl SlowGraphics{
    fn remember(&mut self,key:&str,ms:u64){
        if !valid_used_key(key)||ms<50{return}
        let entry=self.keys.entry(key.to_owned()).or_default();
        if *entry>=ms{return}
        *entry=ms;
        if self.keys.len()>SLOW_MAX{
            if let Some(k)=self.keys.iter().min_by(|(ka,a),(kb,b)|a.cmp(b).then_with(||ka.cmp(kb))).map(|(k,_)|k.clone()){self.keys.remove(&k);}
        }
        self.dirty=true;
    }
    fn ranked(&self)->Vec<(String,u64)>{
        let mut v:Vec<_>=self.keys.iter().map(|(k,&ms)|(k.clone(),ms)).collect();
        v.sort_unstable_by(|(ka,a),(kb,b)|b.cmp(a).then_with(||ka.cmp(kb)));
        v
    }
}
fn slow_history()->&'static Mutex<SlowGraphics>{
    static HISTORY:OnceLock<Mutex<SlowGraphics>>=OnceLock::new();
    HISTORY.get_or_init(||{
        let mut h=SlowGraphics::default();
        if let Some(dir)=super::created::catalog_dir(){
            if let Ok(text)=std::fs::read_to_string(dir.join(SLOW_GRAPHICS_FILE)){
                for line in text.lines().take(8192){
                    if let Some((key,ms))=line.split_once(' '){
                        if let Ok(ms)=ms.parse::<u64>(){h.remember(key,ms.min(60_000));}
                    }
                }
            }
        }
        if let Some(dir)=super::blobs::dir(){
            if let Ok(text)=std::fs::read_to_string(dir.join(SLOW_GRAPHICS_FILE)){
                for line in text.lines().take(8192){
                    if let Some((key,ms))=line.split_once(' '){
                        if let Ok(ms)=ms.parse::<u64>(){h.remember(key,ms.min(60_000));}
                    }
                }
            }
        }
        h.dirty=false;Mutex::new(h)
    })
}
fn remember_slow(key:&str,waited:Duration){
    slow_history().lock().unwrap_or_else(|e|e.into_inner()).remember(key,(waited.as_millis() as u64).min(60_000));
}
fn save_slow_graphics(){
    let Some(dir)=super::blobs::dir() else{return};
    let text={
        let mut h=slow_history().lock().unwrap_or_else(|e|e.into_inner());
        if !h.dirty{return}
        let mut text=String::new();
        use std::fmt::Write as _;
        for (key,ms) in h.ranked(){let _=writeln!(&mut text,"{key} {ms}");}
        h.dirty=false;text
    };
    let path=dir.join(SLOW_GRAPHICS_FILE);
    let tmp=dir.join(format!("{SLOW_GRAPHICS_FILE}.part-{}",std::process::id()));
    if let Err(e)=std::fs::write(&tmp,text).and_then(|_|std::fs::rename(&tmp,path)){
        slow_history().lock().unwrap_or_else(|e|e.into_inner()).dirty=true;
        tracing::warn!(error=%e,"VI expensive graphics PSO history not saved");
    }
}
fn retention_set(h:&UsedGraphics,slow:&SlowGraphics,limit:usize)->HashSet<String>{
    let mut keys:HashSet<_>=slow.ranked().into_iter().take((limit/4).min(SLOW_MAX)).map(|(k,_)|k).collect();
    for key in h.order.iter().rev(){
        if keys.len()>=limit{break}
        keys.insert(key.clone());
    }
    keys
}
/// Learn actual expensive driver-cache rehydrations during the separate
/// preparation pass. Keep these candidates separate from measured gameplay
/// stalls: recorded gameplay history always wins the resident budget.
const REHYDRATE_FILE:&str="vi-expensive-rehydrate-v1.txt";
fn rehydrate_history()->&'static Mutex<SlowGraphics>{
    static HISTORY:OnceLock<Mutex<SlowGraphics>>=OnceLock::new();
    HISTORY.get_or_init(||{
        let mut h=SlowGraphics::default();
        if let Some(dir)=super::blobs::dir(){
            if let Ok(text)=std::fs::read_to_string(dir.join(REHYDRATE_FILE)){
                for line in text.lines().take(8192){
                    if let Some((key,ms))=line.split_once(' '){
                        if let Ok(ms)=ms.parse::<u64>(){h.remember(key,ms.min(60_000));}
                    }
                }
            }
        }
        h.dirty=false;Mutex::new(h)
    })
}
fn remember_rehydrate(key:&str,elapsed:Duration){
    rehydrate_history().lock().unwrap_or_else(|e|e.into_inner()).remember(key,(elapsed.as_millis() as u64).min(60_000));
}
fn save_rehydrate_history(){
    let Some(dir)=super::blobs::dir() else{return};
    let text={
        let mut h=rehydrate_history().lock().unwrap_or_else(|e|e.into_inner());
        if !h.dirty{return}
        use std::fmt::Write as _;
        let mut text=String::new();
        for (key,ms) in h.ranked(){let _=writeln!(&mut text,"{key} {ms}");}
        h.dirty=false;text
    };
    let path=dir.join(REHYDRATE_FILE);
    let tmp=dir.join(format!("{REHYDRATE_FILE}.part-{}",std::process::id()));
    if let Err(e)=std::fs::write(&tmp,text).and_then(|_|std::fs::rename(&tmp,path)){
        rehydrate_history().lock().unwrap_or_else(|e|e.into_inner()).dirty=true;
        tracing::warn!(error=%e,"VI expensive cache rehydration history not saved");
    }
}
fn add_rehydrate_candidates(keys:&mut HashSet<String>,history:&SlowGraphics,limit:usize){
    for (key,_) in history.ranked(){
        if keys.len()>=limit{break}
        keys.insert(key);
    }
}
fn warm_used() -> &'static HashSet<String> {
    static WARM:OnceLock<HashSet<String>>=OnceLock::new();
    WARM.get_or_init(|| {
        let h=used_history().lock().unwrap_or_else(|e|e.into_inner());
        let slow=slow_history().lock().unwrap_or_else(|e|e.into_inner());
        let mut keys=retention_set(&h,&slow,used_limit());let observed=keys.len(); let learned=rehydrate_history().lock().unwrap_or_else(|e|e.into_inner());add_rehydrate_candidates(&mut keys,&learned,used_limit());
        tracing::info!(selected=keys.len(),observed,learned=keys.len().saturating_sub(observed),slow_known=slow.keys.len(),limit=used_limit(),"VI used graphics PSO retention selected");keys
    })
}
/// Additional live PSOs selected by observed creation cost, not by guessing
/// from the number of shader containers. No title thread runs during this pass.
static KEEP_PRESTART_HOT:AtomicBool=AtomicBool::new(false);
static HOT_BANK:Mutex<Option<BTreeMap<(u64,String),HostPipeline>>>=Mutex::new(None);
fn hot_capacity()->usize{used_limit().saturating_sub(warm_used().len())}
fn insert_expensive<T>(bank:&mut BTreeMap<(u64,String),T>,limit:usize,rank:(u64,String),value:T){
    if limit==0{return}
    if bank.len()>=limit{
        if bank.first_key_value().is_some_and(|(k,_)|k>=&rank){return}
        bank.pop_first();
    }
    bank.insert(rank,value);
}
#[cfg(test)]
#[test]
fn vi_hot_bank_retains_costliest_and_respects_limit(){
    let mut bank=BTreeMap::new();
    for (n,k) in [(12,"a"),(4800,"b"),(50,"c"),(1172,"d"),(1,"e")]{
        insert_expensive(&mut bank,2,(n,k.to_owned()),k);
    }
    assert_eq!(bank.len(),2);
    assert_eq!(bank.values().copied().collect::<Vec<_>>(),["d","b"]);
    insert_expensive(&mut bank,0,(9999,"z".into()),"z");
    assert_eq!(bank.len(),2);
}
fn bank_hot(key:&str,elapsed:Duration,host:HostPipeline){
    if !KEEP_PRESTART_HOT.load(Ordering::Acquire){return}
    let limit=hot_capacity();
    if limit==0||elapsed<Duration::from_millis(10){return}
    let score=elapsed.as_micros().min(u128::from(u64::MAX)) as u64;
    let rank=(score,key.to_owned());
    let mut slot=HOT_BANK.lock().unwrap_or_else(|e|e.into_inner());
    let bank=slot.get_or_insert_with(BTreeMap::new);
    insert_expensive(bank,limit,rank,host);
}
fn commit_hot_bank()->usize{
    KEEP_PRESTART_HOT.store(false,Ordering::Release);
    let Some(bank)=HOT_BANK.lock().unwrap_or_else(|e|e.into_inner()).take()else{return 0};
    let mut committed=0usize;
    let shared=SHARED.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(pipelines)=shared.as_ref(){
        for ((_,key),host) in bank{
            if let Some(p)=pipelines.get(&key){
                if p.made.set(Some(host)).is_ok(){
                    committed+=1;
                    // warmed remains true: title creation will not queue it again.
                    KEPT_FOR_DRAWS.fetch_add(1,Ordering::Relaxed);
                    RELEASED.fetch_sub(1,Ordering::Relaxed);
                }
            }
        }
    }
    committed
}
fn warm_start_keys()->&'static HashSet<String>{
    static KEYS:OnceLock<HashSet<String>>=OnceLock::new();
    KEYS.get_or_init(||{
        let slow=slow_history().lock().unwrap_or_else(|e|e.into_inner());
        slow.ranked().into_iter().take(used_limit().min(256)).map(|(k,_)|k).collect()
    })
}
/// Resident prefetch is separate from the disk-ready state. Only real
/// title creation or measured gameplay history can request this path.
const SCENE_STABLE_FRAMES:u64=300;
const SCENE_MIN_DRAWS:u64=128;
static SCENE_GUARD:AtomicBool=AtomicBool::new(false);
static SCENE_STABLE:AtomicU64=AtomicU64::new(0);
static SCENE_LAST_DRAWS:AtomicU64=AtomicU64::new(0);
static SCENE_LAST_DROPPED:AtomicU64=AtomicU64::new(0);
fn arm_scene_guard(){
    SCENE_LAST_DRAWS.store(crate::draw::drawn(),Ordering::Release);
    SCENE_LAST_DROPPED.store(crate::draw::dropped_now(),Ordering::Release);
    SCENE_STABLE.store(0,Ordering::Release);
    SCENE_GUARD.store(true,Ordering::Release);
}
fn scene_miss(){
    if SCENE_GUARD.load(Ordering::Acquire){SCENE_STABLE.store(0,Ordering::Release);}
}
fn scene_deferral_allowed(guarded:bool,holding:bool,loading:bool,transient:bool)->bool{
    !guarded&&!holding&&!loading&&transient
}
fn scene_frame_stable(draws:u64,dropped:u64,pending:u64)->bool{
    draws>=SCENE_MIN_DRAWS&&dropped==0&&pending==0
}
pub(crate) fn scene_presented(){
    if !SCENE_GUARD.load(Ordering::Acquire){return}
    let draws=crate::draw::drawn();
    let dropped=crate::draw::dropped_now();
    let delta_draws=draws.saturating_sub(SCENE_LAST_DRAWS.swap(draws,Ordering::AcqRel));
    let delta_dropped=dropped.saturating_sub(SCENE_LAST_DROPPED.swap(dropped,Ordering::AcqRel));
    if AT_PHASES.load(Ordering::Acquire)||HOLD.load(Ordering::Acquire)||!scene_frame_stable(delta_draws,delta_dropped,waiting()){
        SCENE_STABLE.store(0,Ordering::Release);return
    }
    if SCENE_STABLE.fetch_add(1,Ordering::AcqRel)>=SCENE_STABLE_FRAMES-1{
        if SCENE_GUARD.swap(false,Ordering::AcqRel){
            tracing::info!(stable_frames=SCENE_STABLE_FRAMES,"VI initial world draw protection finished");
        }
    }
}
#[cfg(test)]
#[test]
fn vi_scene_guard_blocks_first_world_deferral(){
    assert!(!scene_deferral_allowed(true,false,false,true));
    assert!(!scene_deferral_allowed(false,true,false,true));
    assert!(!scene_deferral_allowed(false,false,true,true));
    assert!(!scene_deferral_allowed(false,false,false,false));
    assert!(scene_deferral_allowed(false,false,false,true));
    assert!(!scene_frame_stable(11,0,0));
    assert!(!scene_frame_stable(3500,1,0));
    assert!(!scene_frame_stable(3500,0,1));
    assert!(scene_frame_stable(3500,0,0));
}
fn observed_prefetch_keys()->&'static HashSet<String>{
    static OBSERVED:OnceLock<HashSet<String>>=OnceLock::new();
    OBSERVED.get_or_init(||{
        let used=used_history().lock().unwrap_or_else(|e|e.into_inner());
        let slow=slow_history().lock().unwrap_or_else(|e|e.into_inner());
        retention_set(&used,&slow,used_limit())
    })
}
fn should_prefetch(persistent:bool,observed:bool,held:bool,prepared_only:bool)->bool{
    !held&&!prepared_only&&(persistent||observed)
}
#[cfg(test)]
#[test]
fn vi_prefetch_policy_preserves_persistent_passes_and_fast_start(){
    assert!(should_prefetch(true,false,false,false));
    assert!(should_prefetch(false,true,false,false));
    assert!(!should_prefetch(false,false,false,false));
    assert!(!should_prefetch(true,true,true,false));
    assert!(!should_prefetch(true,true,false,true));
}
fn note_used(key:&str) {
    let _=warm_used();
    used_history().lock().unwrap_or_else(|e|e.into_inner()).remember(key,used_limit());
}
pub(super) fn save_used_graphics() {
    static WRITER:Mutex<()>=Mutex::new(());
    let _guard=WRITER.lock().unwrap_or_else(|e|e.into_inner());
    let Some(dir)=super::blobs::dir() else {return};
    let text={let mut h=used_history().lock().unwrap_or_else(|e|e.into_inner());if !h.dirty{return} h.dirty=false;let mut text=String::with_capacity(h.order.len()*33);for key in &h.order {text.push_str(key);text.push('\n');}text};
    let path=dir.join(USED_GRAPHICS_FILE);let tmp=dir.join(format!("{USED_GRAPHICS_FILE}.part-{}",std::process::id()));
    if let Err(e)=std::fs::write(&tmp,text).and_then(|_|std::fs::rename(&tmp,&path)) {
        used_history().lock().unwrap_or_else(|e|e.into_inner()).dirty=true;
        tracing::warn!(error=%e,"VI used graphics PSO history not saved; will retry");
    }
}
#[cfg(test)]
#[test]
fn vi_used_graphics_is_exact_and_bounded() {
    let mut h=UsedGraphics::default();
    let a="00000000000000000000000000000001";let b="00000000000000000000000000000002";let c="00000000000000000000000000000003";
    h.remember(a,2);h.remember(b,2);h.remember(a,2);h.remember("bad",2);h.remember(c,2);
    assert_eq!(h.order.into_iter().collect::<Vec<_>>(),[a,c]);
}

// Pre-entry-point preparation is opt-in. It uses the same HostPipeline and
// device as gameplay, validates actual blobs through the driver, and never
// reports skipped or refused work as a successful compile.
static PRESTART_ACTIVE: AtomicBool = AtomicBool::new(false);
static PREPARE_DISK_ONLY:AtomicBool=AtomicBool::new(false);
static PRESTART_OK: AtomicU64 = AtomicU64::new(0);
static PRESTART_KNOWN_FAIL: AtomicU64 = AtomicU64::new(0);
static PRESTART_FAIL: AtomicU64 = AtomicU64::new(0);
static LISTED: std::sync::Once = std::sync::Once::new();
static TITLE_FIRST_CREATED: AtomicBool = AtomicBool::new(false);
fn known_compute_failure(shaders: &[Arc<Shader>]) -> bool {
    matches!(shaders, [s] if s.stage=="compute" && matches!(s.hash.as_str(), "eae3498e6553afa8"|"67353810417f6c19"|"4e9b58cc637d9272"))
}
fn prestart_result(p: &Pending, ok: bool, excluded: bool) {
    if !PRESTART_ACTIVE.load(Ordering::Acquire) {return}
    if ok {PRESTART_OK.fetch_add(1,Ordering::Relaxed);}
    else if !excluded && known_compute_failure(&p.shaders) {
        PRESTART_KNOWN_FAIL.fetch_add(1,Ordering::Relaxed);
        tracing::warn!(key=%p.key,shaders=?p.shaders,"VI prestart: existing compute refusal (not compiled)");
    } else {
        PRESTART_FAIL.fetch_add(1,Ordering::Relaxed);
        tracing::warn!(key=%p.key,shaders=?p.shaders,excluded,"VI prestart: unexpected failed pipeline (not compiled)");
    }
}
#[cfg(test)]
#[test]
fn vi_prestart_completion_accounting(){
    fn complete(total:u64,ok:u64,known:u64,failed:u64)->bool{total>0&&failed==0&&known==0&&ok==total}
    assert!(complete(100,100,0,0));assert!(!complete(100,97,3,0));assert!(!complete(100,96,3,1));assert!(!complete(100,97,0,0));assert!(!complete(0,0,0,0));
}

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    made: OnceLock<Option<HostPipeline>>,
    /// What identifies it across runs (shader containers and state).
    key: String,
    /// The frame a draw or dispatch first asked for it in ([`first_ask`]).
    asked: AtomicU64,
    used_noted: AtomicBool,
    /// It was made with nothing asking for it and released
    /// ([`Pending::make`]): the title's creation of it queues it no more
    /// ([`queue`]), the first draw or dispatch with it does.
    warmed: AtomicBool,
    resident_prefetch:AtomicBool,
    title_created:AtomicBool,
    dropped_once: AtomicBool,
    /// Draws and dispatches dropped while it was being made: how many, the
    /// first and the last frame ([`note_dropped`]).
    #[cfg(feature = "diagnostics")]
    dropped: Mutex<Option<(u64, u64, u64)>>,
    /// The quad mask variant of this one's pipeline ([`Pending::quad_of`]),
    /// made with its graphics state.
    base: Option<Arc<Pending>>,
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let key = key_of(shaders.iter().map(|s| (s.stage, s.hash.as_str())), graphics.as_deref());
        Pending {
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            key,
            asked: AtomicU64::new(u64::MAX),
            used_noted: AtomicBool::new(false),
            warmed: AtomicBool::new(false),
            resident_prefetch:AtomicBool::new(false),
            title_created:AtomicBool::new(false),
            dropped_once: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            base: None,
        }
    }

    /// What the quad mask variant of `base`'s host pipeline is made from
    /// (`super::quad_pipeline`): the same shaders and graphics state, and a key
    /// of its own.
    pub(crate) fn quad_of(base: &Arc<Pending>) -> Pending {
        Pending {
            shaders: base.shaders.clone(),
            graphics: None,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            key: quad_key(&base.key),
            asked: AtomicU64::new(u64::MAX),
            used_noted: AtomicBool::new(false),
            warmed: AtomicBool::new(false),
            resident_prefetch:AtomicBool::new(false),
            title_created:AtomicBool::new(false),
            dropped_once: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            base: Some(base.clone()),
        }
    }

    /// What identifies it across runs ([`key_of`]).
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// Makes the host pipeline, and keeps it if it is a compute pipeline,
    /// if a draw has asked for it or if it cannot be made (which is kept
    /// as the answer); a graphics pipeline nothing has asked for is
    /// released, its blob on disk, and stands as not queued again. That
    /// choice is made under the queue's lock, where a first ask queues it
    /// ([`start`]): an ask before the choice is seen by it, and one after
    /// finds the pipeline not queued.
    fn make(&self) {
        if self.made.get().is_some() {
            return;
        }
        if let Some(why) = left_out(&self.shaders) {
            tracing::info!(pipeline = %self.key, reason = why, "pipeline: left out");
            prestart_result(self,false,true);
            let _ = self.made.set(None);
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
            return;
        }
        let host = || match &self.base {
            None => HostPipeline::new(&self.shaders, self.graphics.as_deref(), false),
            Some(base) => {
                let made = HostPipeline::new(&self.shaders, base.graphics.as_deref(), true);
                if let Some(p) = &made {
                    tracing::debug!(shaders = ?self.shaders, pixel_stage_added = p.quad_stage, "quad mask variant: made");
                    #[cfg(feature = "diagnostics")]
                    crate::draw::quad_variant_made(p.quad_stage);
                }
                made
            }
        };
        // A graphics pipeline nothing has asked for is made only for its
        // blob (released below), so not at all when its blob is there
        // already (`super::blobs::unless_on_disk`): at a start after the
        // first, the listed ones were all read and created from their blobs
        // and released again, 102,687 in 43 to 47 s of the menu's hold
        // (two runs: 17 GB of blobs read). A draw asking for it
        // since makes it now; one asking later finds it released.
        let optional_resident = !PREPARE_DISK_ONLY.load(Ordering::Acquire)
            && (self.resident_prefetch.load(Ordering::Acquire)
                || (if HOLD.load(Ordering::Acquire){warm_start_keys().contains(&self.key)}
                    else{observed_prefetch_keys().contains(&self.key)}));
        let retain=optional_resident&&resident_memory_ok();
        if optional_resident&&!retain{
            // A real request still sets asked and follows the ordinary live path.
            self.resident_prefetch.store(false,Ordering::Release);
        }
        let native_warm = (HOLD.load(Ordering::Acquire)||PRESTART_ACTIVE.load(Ordering::Acquire)
            ||(self.warmed.load(Ordering::Acquire)&&!retain))
            && (!self.computes()||PREPARE_DISK_ONLY.load(Ordering::Acquire))
            && super::blobs::native_reuse_available();
        let warming = !retain && self.asked.load(Ordering::Relaxed) == u64::MAX
            && (native_warm || super::blobs::legacy_ready());
        let began=Instant::now();let (mut made, passed) = super::blobs::unless_on_disk(warming, host);
        if passed {
            let released = {
                let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                let asked = self.asked.load(Ordering::Acquire) != u64::MAX || self.resident_prefetch.load(Ordering::Acquire);
                if !asked {
                    self.warmed.store(true, Ordering::Relaxed);
                    self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                }
                !asked
            };
            if released {
                super::blobs::note_ready(&self.key);prestart_result(self,true,false);
                let (lock, done) = &DONE;
                let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
                done.notify_all();
                return;
            }
            made = host();
        }
        let elapsed=began.elapsed();
        if PRESTART_ACTIVE.load(Ordering::Acquire)&&made.is_some()&&!self.computes()&&super::blobs::loaded_from_blob(){remember_rehydrate(&self.key,elapsed);}
        // #1049 idea: a real first use that has already returned from its
        // wait budget must still contribute the measured creation cost.
        if !PRESTART_ACTIVE.load(Ordering::Acquire)&&!HOLD.load(Ordering::Acquire)
            &&!AT_PHASES.load(Ordering::Acquire)&&made.is_some()&&!self.computes()
            &&self.asked.load(Ordering::Acquire)!=u64::MAX{
            remember_slow(&self.key,elapsed);
        }
        if made.is_some(){super::blobs::note_ready(&self.key);}prestart_result(self,made.is_some(),false);
        let compute = made.is_some() && self.computes();
        let keep = made.is_none() || compute || retain || {
            let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            let asked = self.asked.load(Ordering::Acquire) != u64::MAX || self.resident_prefetch.load(Ordering::Acquire);
            if !asked {
                self.warmed.store(true, Ordering::Relaxed);
                self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
            }
            asked
        };
        if keep {
            let kept = if compute { &KEPT_COMPUTE } else { &KEPT_FOR_DRAWS };
            kept.fetch_add(u64::from(made.is_some()), Ordering::Relaxed);
            let _ = self.made.set(made);
        } else {
            RELEASED.fetch_add(1, Ordering::Relaxed);
            if let Some(host)=made{
                bank_hot(&self.key,elapsed,host);
            }
        }
        {
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
        }
        #[cfg(feature = "diagnostics")]
        if let Some((count, first, last)) = self.dropped.lock().unwrap_or_else(|e| e.into_inner()).take() {
            tracing::debug!(
                count,
                first,
                last,
                shaders = %self.named(),
                "pipeline: made after draws or dispatches with it were dropped while it was being made"
            );
        }
    }

    /// Whether it is a compute pipeline.
    fn computes(&self) -> bool {
        matches!(self.shaders.as_slice(), [only] if only.stage == "compute")
    }

    /// Whether what a draw or dispatch with it would have written can be
    /// lost for good when it is dropped ([`wait_lasting`]): a dispatch's
    /// results are read by later passes and frames, and the title's
    /// decoration bake draws its characters' skin once, while it loads.
    fn lasting(&self) -> bool {
        self.computes()
            || self.shaders.iter().any(|s| crate::draw::BAKE_PIXEL_SHADERS.contains(&s.hash.as_str()))
    }

    // Keep this a pure predicate for regression tests. Missing translation
    // metadata counts as a possible side effect, not as permission to skip.    /// Conservative runtime classification. The normal multi-target geometry
    /// pass is refreshed every frame. Single/depth-only targets may be cached
    /// shadow maps, LUTs or other persistent passes, and must not be dropped.
    fn vi_transient_graphics(&self)->bool{
        if self.lasting(){return false}
        let graphics=self.graphics.as_deref().or_else(||self.base.as_ref()?.graphics.as_deref());
        let Some(g)=graphics else{return false};
        let pixels=self.shaders.iter().any(|s|s.stage=="pixel");
        let side_effect_free=self.shaders.iter().all(|s|{
            s.translated.get().and_then(|v|v.as_ref()).is_some_and(|t|
                !t.stores&&!t.stores_images&&!t.stores_by_address&&!t.replaced)
        });
        vi_can_defer(false,g.targets.NumRenderTargets,pixels,side_effect_free)
    }
    /// Its shaders with the title's names for them, from their containers
    /// (diagnostics).
    #[cfg(feature = "diagnostics")]
    fn named(&self) -> String {
        let named: Vec<String> = self
            .shaders
            .iter()
            .map(|s| format!("{} {} {}", s.stage, s.hash, entry_name(&s.container).unwrap_or("?")))
            .collect();
        named.join(", ")
    }
}

/// What identifies a title pipeline across runs: its shaders, by stage and
/// container hash, and all its graphics state holds.
pub(crate) fn key_of<'a>(shaders: impl Iterator<Item = (&'a str, &'a str)>, graphics: Option<&GraphicsState>) -> String {
    let mut key = blake3::Hasher::new();
    for (stage, hash) in shaders {
        key.update(stage.as_bytes());
        key.update(hash.as_bytes());
    }
    key.update(graphics.map(|g| g.describe()).unwrap_or_default().as_bytes());
    key.finalize().to_hex()[..32].to_owned()
}

/// The title's name of a shader (`PS_<name>_<hash>_Wrapped`), as its
/// container holds it (diagnostics).
#[cfg(feature = "diagnostics")]
fn entry_name(container: &[u8]) -> Option<&str> {
    const END: &[u8] = b"_Wrapped";
    let end = container.windows(END.len()).position(|w| w == END)? + END.len();
    let start = container[..end]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
        .map_or(0, |i| i + 1);
    std::str::from_utf8(&container[start..end]).ok()
}

/// A draw or dispatch with `p` was dropped while it was being made
/// (diagnostics): its first such drop is said at once, with the shaders'
/// names; how many there were, and in which frames, when it is made. (The
/// frame lines' counts of drops by reason cover one second in five.)
#[cfg(feature = "diagnostics")]
pub(crate) fn note_dropped(p: &Pending) {
    let frame = crate::frame::current();
    let mut dropped = p.dropped.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((count, _, last)) = dropped.as_mut() {
        *count += 1;
        *last = frame;
        return;
    }
    *dropped = Some((1, frame, frame));
    drop(dropped);
    tracing::debug!(
        frame,
        lasting = p.lasting(),
        shaders = %p.named(),
        "pipeline: a draw or dispatch dropped while it is being made (the first with this pipeline)"
    );
}

/// Why a pipeline has no host pipeline (diagnostics): its shaders that do
/// not translate, else "refused" or "being made"; `None` if it has one.
#[cfg(feature = "diagnostics")]
pub(crate) fn missing(p: &Pending) -> Option<String> {
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

/// Graphics pipelines kept for the draws that asked for them, compute
/// pipelines (all kept), and the graphics pipelines released as soon as
/// made because nothing had asked ([`Pending::make`]).
static KEPT_FOR_DRAWS: AtomicU64 = AtomicU64::new(0);
static KEPT_COMPUTE: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);

/// Signalled whenever a worker has made a pipeline.
static DONE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// Waiting allowed per title frame, over all threads.
const WAIT_BUDGET: Duration = Duration::from_millis(500);

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// The host pipeline if it is made (or is made within the frame's budget);
/// queues it on first use.

// Unlike LARP_PIPELINE_WAIT_MS=0 (legacy strict mode), Max never waits
// on an optional late graphics PSO. Full is an explicit experimental
// escape hatch, including passes whose output could be persistent.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
enum ViLateSkip { Conservative, Protected, Maximum, Full }
fn parse_late_skip(raw:Option<&str>)->ViLateSkip{
    match raw.map(str::trim){
        Some("conservative")=>ViLateSkip::Conservative,
        Some("protected")=>ViLateSkip::Protected,
        Some("full")=>ViLateSkip::Full,
        _=>ViLateSkip::Maximum,
    }
}
fn late_skip_mode()->ViLateSkip{
    static MODE:OnceLock<ViLateSkip>=OnceLock::new();
    *MODE.get_or_init(||{
        let mode=parse_late_skip(std::env::var("LARP_VI_LATE_SKIP").ok().as_deref());
        tracing::info!(?mode,"VI late PSO skip mode; startup preparation remains strict");
        mode
    })
}
// An explicit full-skip experiment is not a claim that one-shot compute
// or baking operations can be recovered. The protected modes keep them.
fn vi_skip_without_wait(mode:ViLateSkip,preparing:bool,lasting:bool,cull:bool,
    graphics:bool,known_writes:bool,transient:bool)->bool{
    if preparing{return false}
    match mode{
        ViLateSkip::Conservative=>false,
        ViLateSkip::Protected=>!lasting&&!cull&&transient,
        ViLateSkip::Maximum=>!lasting&&!cull&&graphics&&!known_writes,
        ViLateSkip::Full=>true,
    }
}
// The maker holds the same queue lock when deciding to release an
// unrequested live object. Always enqueue/upgrade under that lock.
// Do not use start()'s synchronous fallback on a title thread.
fn request_without_inline(p:&Arc<Pending>)->bool{
    if !workers(){return false}
    if p.queue_state.load(Ordering::Acquire)>=REQUESTED{return true}
    let mut queue=QUEUE.lock().unwrap_or_else(|e|e.into_inner());
    if let Some(new)=queue.push(p,REQUESTED){
        if new{PEAK.fetch_max(WAITING.fetch_add(1,Ordering::Relaxed)+1,Ordering::Relaxed);}
        AVAILABLE.notify_one();
    }
    true
}
#[cfg(test)]
#[test]
fn vi_late_skip_protects_startup_and_distinguishes_full(){
    use ViLateSkip::*;
    assert_eq!(parse_late_skip(None),Maximum);
    assert_eq!(parse_late_skip(Some("full")),Full);
    assert_eq!(parse_late_skip(Some("conservative")),Conservative);
    assert_eq!(parse_late_skip(Some("protected")),Protected);
    for mode in [Conservative,Protected,Maximum,Full]{
        assert!(!vi_skip_without_wait(mode,true,false,false,true,false,true));
    }
    // A genuinely new graphics pipeline without a completed translation
    // may be deferred in Maximum, not merely a cache rehydration.
    assert!(vi_skip_without_wait(Maximum,false,false,false,true,false,false));
    assert!(!vi_skip_without_wait(Protected,false,false,false,true,false,false));
    assert!(vi_skip_without_wait(Protected,false,false,false,true,false,true));
    assert!(!vi_skip_without_wait(Maximum,false,true,false,false,false,false));
    assert!(!vi_skip_without_wait(Maximum,false,false,true,true,false,true));
    assert!(!vi_skip_without_wait(Maximum,false,false,false,true,true,true));
    assert!(vi_skip_without_wait(Full,false,true,true,false,true,false));
    assert!(!vi_skip_without_wait(Conservative,false,false,false,true,false,true));
}

pub(crate) fn peek(p:&Pending)->Option<&HostPipeline>{p.made.get()?.as_ref()}

pub(crate) fn ready(p: &Arc<Pending>) -> Option<&HostPipeline> {
    let frame = crate::frame::current();
    if p.asked.load(Ordering::Relaxed) == u64::MAX
        && p.asked.compare_exchange(u64::MAX, frame, Ordering::Relaxed, Ordering::Relaxed).is_ok()
        && let Some(base) = &p.base
    {
        // The next start makes the variant with its pipeline ([`listed`]).
        super::created::note_quad(&base.key);
    }
    if p.made.get().is_none() {
        let vi_wait_began = Instant::now(); let rehydrate=p.warmed.load(Ordering::Acquire); let selected=warm_start_keys().contains(&p.key);
        scene_miss();
        // #764: depth-pyramid and culling passes must never be deferred;
        // the title's subsequent indirect draws consume these frame-local results.
        let cull_first = p.shaders.iter().any(|s| s.cull) && crate::cullfirst::on();
        let preparing=HOLD.load(Ordering::Acquire)||AT_PHASES.load(Ordering::Acquire)
            ||PRESTART_ACTIVE.load(Ordering::Acquire)||PREPARE_DISK_ONLY.load(Ordering::Acquire)
            ||!LISTED_QUEUED.load(Ordering::Acquire);
        let mode=late_skip_mode();
        let graphics=p.graphics.is_some()||p.base.as_ref().is_some_and(|b|b.graphics.is_some());
        // Known UAV/raw writes and bake/cull work are not optional.
        // Maximum deliberately allows unknown *graphics* metadata, so a
        // new shader is not forced into the old synchronous path.
        let known_writes=p.shaders.iter().any(|s|s.translated.get().and_then(|v|v.as_ref())
            .is_some_and(|t|t.stores||t.stores_images||t.stores_by_address));
        if vi_skip_without_wait(mode,preparing,p.lasting(),cull_first,graphics,known_writes,p.vi_transient_graphics()){
            // Same policy for a disk-cache hit, a new PSO and repeated
            // misses. A worker completes the real PSO; no fake readiness.
            if request_without_inline(p){
                if p.made.get().is_none(){
                    if !p.dropped_once.swap(true,Ordering::AcqRel){
                        if !p.computes(){note_used(&p.key);}
                        tracing::info!(frame,key=%p.key,?mode,rehydrate,lasting=p.lasting(),cull_first,
                            "VI zero-wait late PSO deferred; asynchronous worker continues");
                    }
                    return None;
                }
            }else{
                // No worker exists; use the previous correctness path
                // instead of permanently losing an unscheduled pipeline.
                tracing::warn!("VI late-skip fallback: no pipeline worker available");
            }
        }
        if p.made.get().is_some(){
            let ready=p.made.get()?.as_ref();
            if ready.is_some() && !p.used_noted.swap(true,Ordering::AcqRel){note_used(&p.key);}
            return ready;
        }
        let fast=if !cull_first && scene_deferral_allowed(SCENE_GUARD.load(Ordering::Acquire),HOLD.load(Ordering::Acquire),AT_PHASES.load(Ordering::Acquire),p.vi_transient_graphics()){
            pipeline_wait_budget()
        }else{None};
        // The budgeted path never makes a PSO on this draw thread. Even
        // repeated misses remain bounded until the real object is ready.
        if fast.is_some()&&!workers(){return None}
        start(p, REQUESTED);
        if let Some(budget)=fast{
            wait_budgeted(p,frame,budget);
            if p.made.get().is_none(){
                if !p.dropped_once.swap(true,Ordering::AcqRel){
                    note_used(&p.key);
                    tracing::info!(frame,key=%p.key,budget_ms=budget.as_millis() as u64,rehydrate,"VI deferred transient graphics PSO; worker continues");
                }
            }
        } else if cull_first || p.dropped_once.load(Ordering::Acquire) || waits_for_all() {
            wait_for(p, frame);
        } else {
            wait(p, frame);
            if p.made.get().is_none() && p.lasting() && p.asked.load(Ordering::Relaxed) == frame {
                wait_lasting(p, frame);
            }
        }
        let elapsed = vi_wait_began.elapsed();
        if elapsed >= Duration::from_millis(50) && !HOLD.load(Ordering::Relaxed) && !AT_PHASES.load(Ordering::Relaxed) {
            let ready=p.made.get().is_some_and(|v|v.is_some());
            if ready{remember_slow(&p.key,elapsed);}
            tracing::info!(frame, key=%p.key, wait_ms=elapsed.as_secs_f64()*1000.0, ready, rehydrate, selected_at_start=selected, pending=waiting(), transient=p.vi_transient_graphics(), lasting=p.lasting(), resident_prefetch=p.resident_prefetch.load(Ordering::Acquire), "VI hitch pipeline wait");
        }
    }
    let ready=p.made.get()?.as_ref();
    if ready.is_some() && !p.used_noted.load(Ordering::Relaxed)
        && p.used_noted.compare_exchange(false,true,Ordering::Relaxed,Ordering::Relaxed).is_ok() { note_used(&p.key); }
    ready
}

fn vi_can_defer(lasting:bool,targets:u32,pixels:bool,side_effect_free:bool)->bool{
    !lasting&&targets>=4&&pixels&&side_effect_free
}
#[cfg(test)]
#[test]
fn vi_defer_policy_protects_persistent_and_unknown_passes(){
    assert!(vi_can_defer(false,6,true,true));
    assert!(!vi_can_defer(true,6,true,true));
    assert!(!vi_can_defer(false,0,false,true));
    assert!(!vi_can_defer(false,1,true,true));
    assert!(!vi_can_defer(false,6,true,false));
    assert!(!vi_can_defer(false,6,false,true));
}
#[cfg(test)]
#[test]
fn vi_wait_budget_is_shared_across_calls_in_same_frame(){
    let budget=Duration::from_millis(2);
    let spent=Mutex::new((55,budget));
    let mut called=false;
    run_with_frame_budget(&spent,budget,55,|_|called=true);
    assert!(!called);
    run_with_frame_budget(&spent,budget,56,|left|{called=true;assert_eq!(left,budget)});
    assert!(called);
}
fn parse_wait_budget(raw: Option<&str>) -> Option<Duration> {
    let ms = raw?.trim().parse::<u64>().ok()?;
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// Opt-in per-frame wait budget (`LARP_PIPELINE_WAIT_MS=<ms>`) for
/// non-lasting graphics pipelines. Unset or 0 keeps the default wait path.
fn pipeline_wait_budget() -> Option<Duration> {
    static BUDGET: OnceLock<Option<Duration>> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let raw=std::env::var("LARP_PIPELINE_WAIT_MS").ok();let budget = parse_wait_budget(raw.as_deref().or(Some("2")));
        if let Some(d) = budget {
            tracing::info!(
                budget_ms = d.as_millis() as u64,
                "VI transient multi-target graphics: worker-only per-frame wait budget (persistent passes remain strict)"
            );
        }
        budget
    })
}

/// Whether a draw or dispatch whose pipeline is being made waits for it,
/// however long that takes: nothing is dropped for a pipeline that is
/// being made. On where the title's watchdog can be fed
/// ([`feed_watchdog_at`]: this build of the title); otherwise the frame's
/// budget ([`wait`]) and the waits past it ([`wait_lasting`]).
///
/// Two cold runs dropped the first frames of work the title
/// sets up once and then carries from frame to frame (hair strands, the
/// sky's and the lights' caches), and stayed wrong minutes after every
/// pipeline was made (hair broken, the scene darker); a warm run,
/// same build, dropped almost nothing and was right. A warm run's late
/// pipeline is rare (18 first drops in all of it) and costs one load or
/// compile (a tenth of a second mostly; graphics ones are made on the
/// waiting thread), so it is waited for too.
fn waits_for_all() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = HEARTBEAT.load(Ordering::Relaxed) != 0;
        tracing::info!(
            on,
            "pipelines: draws and dispatches wait for every pipeline being made, however long (where the title's \
             watchdog is fed)"
        );
        on
    })
}

/// The title's watchdog heartbeat (0: not known for this build).
static HEARTBEAT: AtomicUsize = AtomicUsize::new(0);

/// The title's watchdog heartbeat is at `at` (`larp_loader::watchdog_heartbeat`).
pub(crate) fn feed_watchdog_at(at: usize) {
    HEARTBEAT.store(at, Ordering::Relaxed);
    feeder();
}

/// Whether the watchdog is fed for the whole run and not only while a title
/// thread waits for a pipeline: with GPU-based validation on
/// (`LARP_D3D12_GBV` with the debug layer; `crate::host`). Validation
/// patches every shader, a pipeline's first use then takes a third of a
/// second to a second with no title thread in [`wait_for`], and the
/// world's first frame outlasts the watchdog's 30 seconds (one run
/// was ended by the watchdog). A frame's time under validation
/// says nothing the watchdog should judge.
fn feeds_always() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_D3D12_DEBUG").is_some()
            && std::env::var_os("LARP_D3D12_GBV").is_some()
    })
}

/// Title threads waiting in [`wait_for`] now.
static IN_WAIT: AtomicU64 = AtomicU64::new(0);

/// A stretch of time in which title threads waited for pipelines
/// ([`wait_for`]), from the first wait to the last one's end with less
/// than a second between waits.
struct Episode {
    began: Instant,
    frame: u64,
    /// Library loads and compiles so far when it began, and those made by
    /// title threads ([`MADE_HERE`]).
    made: u64,
    here: u64,
    waits: u64,
    longest: Duration,
    /// When the last wait ended (`None` while one is under way).
    ended: Option<Instant>,
    /// When it was last said while under way ([`tell_episode`]).
    told: Option<Instant>,
}

static EPISODE: Mutex<Option<Episode>> = Mutex::new(None);

/// Library loads and compiles so far.
fn made_so_far() -> u64 {
    super::blobs::MADE.load(Ordering::Relaxed) + super::blobs::LOADED.load(Ordering::Relaxed)
}

/// Episodes under a second, and their milliseconds (said in the
/// "host pipelines: all made" line).
static SHORT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` until it is made: on this thread if no worker has taken
/// it, else until the worker is done. The watchdog is fed meanwhile
/// ([`feeder`]).
///
/// A compute pipeline is made here too, not put at the front of the queue
/// for a worker: in one cold run a thread that waited hid the title's next
/// dispatch, so one pipeline was made at a time (240 compute
/// pipelines, one or two in flight, 7 of the 8 workers idle). With every
/// pipeline queued at creation ([`created`]) the workers are all busy, and
/// a pipeline put at the front waited for one of them to come free; made
/// here, the title's next need is a compiler of its own beside the
/// workers. (The budgeted waits leave compute to the workers: a compile
/// can take many seconds, and those waits can end.)
fn wait_for(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait until made");
    feeder();
    if IN_WAIT.fetch_add(1, Ordering::Relaxed) == 0 {
        let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
        match episode.as_mut() {
            Some(e) => e.ended = None,
            None => {
                *episode = Some(Episode {
                    began: Instant::now(),
                    frame,
                    made: made_so_far(),
                    here: MADE_HERE.load(Ordering::Relaxed),
                    waits: 0,
                    longest: Duration::ZERO,
                    ended: None,
                    told: None,
                })
            }
        }
    }
    let started = Instant::now();
    if claim(p) {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineMake, frame);
        make_here(p);
    } else {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineWait, frame);
        let (lock, done) = &DONE;
        let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut said = Duration::from_secs(60);
        while p.made.get().is_none() {
            held = done.wait_timeout(held, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
            if started.elapsed() >= said {
                said *= 2;
                tracing::warn!(
                    s = started.elapsed().as_secs(),
                    being_made = waiting(),
                    shaders = ?p.shaders,
                    "pipeline: a draw or dispatch is still waiting for it"
                );
            }
        }
    }
    let waited = started.elapsed();
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = episode.as_mut() {
        e.waits += 1;
        e.longest = e.longest.max(waited);
        if IN_WAIT.fetch_sub(1, Ordering::Relaxed) == 1 {
            e.ended = Some(Instant::now());
        }
    } else {
        IN_WAIT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Ends the episode if no wait is under way and the last ended a second
/// ago or more: said in a line if it took a second or more.
fn end_episode() {
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_ref() else { return };
    let Some(ended) = e.ended else { return };
    if IN_WAIT.load(Ordering::Relaxed) != 0 || ended.elapsed() < Duration::from_secs(1) {
        return;
    }
    let took = ended.duration_since(e.began);
    if took >= Duration::from_secs(1) {
        tracing::debug!(
            frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
            first_frame = e.frame,
            s = format_args!("{:.1}", took.as_secs_f64()),
            pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
            waits = e.waits,
            longest_s = format_args!("{:.1}", e.longest.as_secs_f64()),
            still_being_made = waiting(),
            "pipelines: title threads waited for pipelines being made"
        );
    } else {
        SHORT[0].fetch_add(1, Ordering::Relaxed);
        SHORT[1].fetch_add(took.as_millis() as u64, Ordering::Relaxed);
    }
    *episode = None;
}

/// Says an episode under way every 30 s (its end is said by
/// [`end_episode`]; in one run it never ended, and no single wait reached
/// the minute that [`wait_for`] warns at): how long so far, the pipelines
/// made meanwhile (by anyone: loaded or compiled), and who is making what.
fn tell_episode() {
    const EVERY: Duration = Duration::from_secs(30);
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_mut() else { return };
    if e.told.unwrap_or(e.began).elapsed() < EVERY {
        return;
    }
    e.told = Some(Instant::now());
    let workers = WORKERS.load(Ordering::Relaxed);
    let busy = BUSY.load(Ordering::Relaxed);
    tracing::debug!(
        s = e.began.elapsed().as_secs(),
        first_frame = e.frame,
        frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
        pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
        made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
        waits_ended = e.waits,
        title_threads_waiting = IN_WAIT.load(Ordering::Relaxed),
        title_threads_making = HERE_NOW.load(Ordering::Relaxed),
        workers_making = busy,
        workers_idle = workers.saturating_sub(busy),
        being_made = waiting(),
        "pipelines: title threads are waiting for pipelines being made (every 30 s while it lasts)"
    );
}

/// Starts, once, the thread that feeds the title's watchdog twice a second
/// while pipelines are queued or being made ([`WAITING`]) or a title thread
/// waits for one, or all the time ([`feeds_always`]) (its heartbeat changes,
/// as when the title advances: the watchdog ends the title after 30 seconds
/// without a change), and ends the wait episodes ([`end_episode`]).
///
/// While the queue is not empty, and not only while a title thread waits
/// in here: at its start the title maps its memory pool for some hundred
/// frames' worth of time without ending a frame, in no call of ours, and
/// that stretch grows with what the workers compile beside it (2.3 s with
/// every pipeline loaded from its blob in one run; with the blobs refused
/// and compiled anew, 88 s in another, and three more were ended by
/// the watchdog 30 s into it with no wait of ours under way).
fn feeder() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("larp-watchdog-feed".into()).spawn(|| {
            let mut fed = false;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let at = HEARTBEAT.load(Ordering::Relaxed);
                if at != 0
                    && (WAITING.load(Ordering::Relaxed) != 0
                        || IN_WAIT.load(Ordering::Relaxed) != 0
                        || AT_PHASES.load(Ordering::Relaxed)
                        || feeds_always())
                {
                    // SAFETY: the heartbeat of this build of the title
                    // (`larp_loader::watchdog_heartbeat`), an aligned
                    // 8-byte value in its mapped data; the title only
                    // stores times there and compares them.
                    unsafe { (*(at as *const AtomicU64)).fetch_add(1, Ordering::Relaxed) };
                    FEEDS.fetch_add(1, Ordering::Relaxed);
                    if !fed {
                        fed = true;
                        if feeds_always() {
                            tracing::info!("title's watchdog: fed for the whole run (GPU-based validation is on)");
                        } else {
                            tracing::info!("title's watchdog: fed while pipelines are being made");
                        }
                    }
                }
                end_episode();
                tell_episode();
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "title's watchdog: no thread to feed it");
        }
    });
}

/// Times the watchdog was fed ([`feeder`]).
static FEEDS: AtomicU64 = AtomicU64::new(0);

/// The waits past the frame's budget ([`wait_lasting`]) go only to work
/// the title asks for once (as first made they did not):
///
/// - Only in the frame a pipeline is first asked for. A program the title
///   runs every frame asks again in the next one and loses one frame's
///   output; one it runs once has no next frame. At world entry in one cold run
///   753 pipelines' lasting work and 562 others
///   were dropped in one frame; "made after drops" showed most of them
///   running every frame (CS_ComputeImposterTransform: 16,294 dispatches
///   dropped over 54 frames), and 15 of the 17 waits were lost, at
///   4 s a frame, until the 60 s the run had were gone.
/// - The pipeline waited for goes to the front of the queue: it waited
///   behind the 1,145 asked for before it, which a 4 s wait cannot outlast.
/// - In place of 60 s per run: waits bank a quarter of the time that
///   passes, up to this, so later once-work (a character baked as it
///   streams in) still finds some, and frames are held for no more than a
///   quarter of any long stretch.
const LASTING_BANK: Duration = Duration::from_secs(8);

/// Puts `p`, asked for and not taken by a worker yet, at the front of the queue.
fn bump(p: &Arc<Pending>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if p.queue_state.load(Ordering::Relaxed) == REQUESTED {
        // The entry further back is passed over once a worker has taken it.
        queue.requested.push_front(p.clone());
    }
}

/// A draw or dispatch keeps what it would write when its pipeline is still
/// being made:
///
/// - A graphics pipeline no worker has taken yet is made by the title's
///   thread that waits for it, within the frame's wait ([`wait`]), not
///   behind the queued ones. In one run the workers were
///   at the compute programs a change had made new (1,757 queued), and the
///   decoration bake's first draw (`PS_BakeDecorations`) waited
///   its 500 ms for one of them to come free and was dropped: its pipeline
///   was made 0.8 s after its first bind, the driver's part in 11 ms.
///   Graphics pipelines took a driver at most 2.1 s in those runs
///   (90% under 0.45 s); compute pipelines up to 14 s (90% under 2.6 s),
///   and are left to the workers.
/// - A draw or dispatch whose loss lasts ([`Pending::lasting`]) waits on
///   past the frame's wait ([`wait_lasting`]).
///
/// Takes `p` from the queue for the calling thread to make, if it is queued
/// and no worker has taken it ([`Queue::pop`] passes it over then); whether
/// it did.
fn claim(p: &Pending) -> bool {
    let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let state = p.queue_state.load(Ordering::Relaxed);
    if state != QUEUED && state != REQUESTED {
        return false;
    }
    p.queue_state.store(MAKING, Ordering::Relaxed);
    true
}

/// Makes `p` on this thread ([`claim`]ed): counted as a worker counts it,
/// and the last one made says the queue ran out as a worker would (in one run
/// title threads made the last ones of world entry, and the "all
/// made" line after it never came).
fn make_here(p: &Pending) {
    HERE_NOW.fetch_add(1, Ordering::Relaxed);
    p.make();
    HERE_NOW.fetch_sub(1, Ordering::Relaxed);
    MADE_HERE.fetch_add(1, Ordering::Relaxed);
    finished();
}

/// Pipelines made by the title's threads that waited for them ([`claim`]).
static MADE_HERE: AtomicU64 = AtomicU64::new(0);
/// Title threads making a pipeline now ([`make_here`]), workers making one
/// now, and workers started ([`workers`]).
static HERE_NOW: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);
static WORKERS: AtomicU64 = AtomicU64::new(0);

/// Pipelines being made now, by workers and by title threads.
pub(crate) fn making_now() -> u64 {
    BUSY.load(Ordering::Relaxed) + HERE_NOW.load(Ordering::Relaxed)
}

/// What all of a frame's waits past its budget may take ([`wait_lasting`]).
const LASTING_FRAME: Duration = Duration::from_secs(4);

/// Waits on for `p` after the frame's budget ([`wait`]) when what its draw
/// or dispatch writes would be lost for good: up to [`LASTING_FRAME`] for
/// all of a frame's such waits together, and what is banked
/// ([`LASTING_BANK`]), so no frame is held anywhere near the title's watchdog (about 30 s
/// without its main thread advancing, `larp-loader` `hooks`). A compute
/// pipeline is waited for, not made here: one can take a driver many
/// seconds, and a wait can end.
fn wait_lasting(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait past the frame's budget");
    /// The frame `frame_spent` is of; what was taken of it; what is
    /// banked ([`LASTING_BANK`]) and when that was last counted.
    struct Spent {
        frame: u64,
        frame_spent: Duration,
        bank: Option<(Duration, Instant)>,
    }
    static SPENT: Mutex<Spent> = Mutex::new(Spent {
        frame: u64::MAX,
        frame_spent: Duration::ZERO,
        bank: None,
    });
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame != frame {
            (spent.frame, spent.frame_spent) = (frame, Duration::ZERO);
        }
        let now = Instant::now();
        let (banked, at) = spent.bank.unwrap_or((LASTING_BANK, now));
        let room = (banked + now.duration_since(at) / 4).min(LASTING_BANK);
        spent.bank = Some((room, now));
        let left = LASTING_FRAME.saturating_sub(spent.frame_spent).min(room);
        spent.frame_spent += left;
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = banked.saturating_sub(left);
        }
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    if !p.computes() && claim(p) {
        make_here(p);
    } else {
        bump(p);
        until_made(p, left);
    }
    let waited = started.elapsed().min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame == frame {
            spent.frame_spent = spent.frame_spent.saturating_sub(left - waited);
        }
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = (*banked + (left - waited)).min(LASTING_BANK);
        }
    }
    let kept = p.made.get().is_some();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::debug!(
            frame,
            ms = waited.as_millis() as u64,
            kept,
            "pipeline: a draw or dispatch whose loss would last waited for it past the frame's budget (the first)"
        );
    });
    KEPT[usize::from(!kept)].fetch_add(1, Ordering::Relaxed);
    KEPT_MS.fetch_add(waited.as_millis() as u64, Ordering::Relaxed);
}

/// Waits past the frames' budgets ([`wait_lasting`]) that ended with the
/// pipeline made, and those that did not; and their milliseconds.
static KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static KEPT_MS: AtomicU64 = AtomicU64::new(0);

/// Waits until `p` is made or `left` has passed.
fn until_made(p: &Pending, left: Duration) {
    let started = Instant::now();
    let (lock, done) = &DONE;
    let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
    while p.made.get().is_none() {
        let rest = left.saturating_sub(started.elapsed());
        if rest.is_zero() {
            break;
        }
        held = done.wait_timeout(held, rest).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The key of the quad mask variant of the pipeline with `key`.
fn quad_key(key: &str) -> String {
    blake3::hash(format!("{key} quad mask").as_bytes()).to_hex()[..32].to_owned()
}

/// Title pipelines by key: the title's creation of one the list named
/// gets the one queued or made already, and so does a second creation of
/// the same.
static SHARED: Mutex<Option<HashMap<String, Arc<Pending>>>> = Mutex::new(None);

/// The one pipeline with `p`'s key.
pub(crate) fn shared(p: Pending) -> Arc<Pending> {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.get_or_insert_with(HashMap::new).entry(p.key.clone()).or_insert_with(|| Arc::new(p)).clone()
}

/// Hands `p` to the workers unless it is queued or made, or one of its
/// shaders is skipped (`LARP_SKIP_PIPELINES`).
fn indexed_warm(p:&Pending)->bool{
    if !PREPARE_DISK_ONLY.load(Ordering::Acquire)&&HOLD.load(Ordering::Acquire)&&warm_start_keys().contains(&p.key){return false}
    if p.made.get().is_some()||p.asked.load(Ordering::Acquire)!=u64::MAX{return false}
    if !super::blobs::indexed_ready(&p.key){return false}
    let _queue=QUEUE.lock().unwrap_or_else(|e|e.into_inner());
    if p.warmed.load(Ordering::Acquire){return true}
    if p.asked.load(Ordering::Acquire)!=u64::MAX||p.queue_state.load(Ordering::Relaxed)!=NOT_QUEUED||p.made.get().is_some(){return false}
    p.warmed.store(true,Ordering::Release);
    super::blobs::count_index_hit();
    prestart_result(p,true,false);
    true
}
fn queue(p: &Arc<Pending>) {
    // One made and released already has its blob: its first draw makes it.
    if p.warmed.load(Ordering::Relaxed) {
        return;
    }
    if indexed_warm(p){return}
    if super::skipped_shader(&p.shaders).is_none() && !p.shaders.is_empty() {
        // Warm graphics PSOs use the existing high-priority queue. A real
        // draw may still claim them. Compute work and all barriers are retained.
        start(p,if warm_start_keys().contains(&p.key){REQUESTED}else{QUEUED});
    }
}

/// At the title's creation of a pipeline: the one with its key, queued for
/// the workers. The first creation starts the listed ones ([`listed`]).
fn prefetch_resident(p:&Arc<Pending>)->bool{
    if p.made.get().is_some()||super::skipped_shader(&p.shaders).is_some()||p.shaders.is_empty(){return false}
    if PREPARE_DISK_ONLY.load(Ordering::Acquire)||!resident_memory_ok(){return false}
    if p.resident_prefetch.swap(true,Ordering::AcqRel){return false}
    start(p,QUEUED);
    true
}
/// Schedule measured previous stalls ahead of the world's first draw.
/// Do not reconstruct 95,000 disk-only PSOs or turn hints into fake draws.
fn prefetch_slow_scene()->usize{
    let keys=slow_history().lock().unwrap_or_else(|e|e.into_inner()).ranked();
    let candidates:Vec<_>={
        let shared=SHARED.lock().unwrap_or_else(|e|e.into_inner());
        keys.iter().take(used_limit()).filter_map(|(key,_)|shared.as_ref()?.get(key).cloned()).collect()
    };
    candidates.iter().filter(|p|prefetch_resident(p)).count()
}
// Respect the configured history limit (up to 8192), rather than silently
// discarding half of it at world entry. Keep the small boot prewarm unchanged.
const SCENE_HISTORY_MAX:usize=8192;
const SCENE_COSTLY_MAX:usize=128;
// Aggregate *historical* creation-cost budget, not a wall-clock promise.
const SCENE_COSTLY_BUDGET_MS:u64=30_000;
const SCENE_EARLY_MAX:usize=512;
fn scene_history_order(slow:&SlowGraphics,used:&UsedGraphics,limit:usize)->Vec<String>{
    let mut keys=Vec::new();
    let mut seen=HashSet::new();
    for key in slow.ranked().into_iter().map(|(k,_)|k).chain(used.order.iter().rev().cloned()){
        if keys.len()>=limit{break}
        if seen.insert(key.clone()){keys.push(key);}
    }
    keys
}
#[cfg(test)]
#[test]
fn vi_scene_history_keeps_measured_and_recent_keys(){
    let a="a".repeat(32);let b="b".repeat(32);let c="c".repeat(32);
    let mut used=UsedGraphics::default();used.remember(&a,8);used.remember(&b,8);used.remember(&c,8);
    let mut slow=SlowGraphics::default();slow.remember(&a,3000);slow.remember(&b,250);
    assert_eq!(scene_history_order(&slow,&used,2),vec![a.clone(),b.clone()]);
    assert_eq!(scene_history_order(&slow,&used,3),vec![a,b,c]);
}
/// Reserve only a small bounded set of expensive, previously measured
/// rehydrations that were not yet drawn. No random speculative PSOs.
fn costly_scene_order(learned:&SlowGraphics,known:&HashSet<&str>,limit:usize,budget_ms:u64)->Vec<String>{
    let mut out=Vec::new();
    let mut spent=0u64;
    for (key,ms) in learned.ranked(){
        if out.len()>=limit{break}
        if known.contains(key.as_str())||ms<100||ms>budget_ms.saturating_sub(spent){continue}
        spent+=ms;out.push(key);
    }
    out
}
#[cfg(test)]
#[test]
fn vi_costly_scene_has_a_count_and_cost_budget(){
    let a="a".repeat(32);let b="b".repeat(32);let c="c".repeat(32);let d="d".repeat(32);let e="e".repeat(32);
    let mut h=SlowGraphics::default();
    for (k,ms) in [(&a,6000),(&b,2000),(&c,1800),(&d,500),(&e,80)]{h.remember(k,ms);}
    let known=HashSet::from([b.as_str()]);
    assert_eq!(costly_scene_order(&h,&known,2,2500),vec![c.clone(),d.clone()]);
    assert_eq!(costly_scene_order(&h,&known,1,2500),vec![c]);
    assert!(costly_scene_order(&h,&known,5,99).is_empty());
}
fn prefetch_world_scene()->(usize,usize,usize,usize){
    let limit=used_limit().min(SCENE_HISTORY_MAX);
    let keys={
        let used=used_history().lock().unwrap_or_else(|e|e.into_inner());
        let slow=slow_history().lock().unwrap_or_else(|e|e.into_inner());
        scene_history_order(&slow,&used,limit)
    };
    // Take history snapshots before the pipeline map lock.
    let learned=rehydrate_history().lock().unwrap_or_else(|e|e.into_inner()).ranked();
    let (observed,early,costly)={
        let shared=SHARED.lock().unwrap_or_else(|e|e.into_inner());
        let Some(map)=shared.as_ref()else{return(0,0,0,0)};
        let observed:Vec<_>=keys.iter().filter_map(|k|map.get(k).cloned()).collect();
        let known:HashSet<_>=keys.iter().map(String::as_str).collect();
        let mut early:Vec<_>=map.values().filter(|p|
            p.title_created.load(Ordering::Acquire)&&p.lasting()&&!known.contains(p.key.as_str())
            &&p.made.get().is_none()&&!p.resident_prefetch.load(Ordering::Acquire)
        ).cloned().collect();
        early.sort_unstable_by(|a,b|a.key.cmp(&b.key));
        early.truncate(SCENE_EARLY_MAX.min(limit.saturating_sub(observed.len())));
        let mut known=known;
        known.extend(early.iter().map(|p|p.key.as_str()));
        let mut costly_history=SlowGraphics::default();
        for (key,ms) in learned{
            if map.get(&key).is_some_and(|p|p.made.get().is_none()
                &&!p.resident_prefetch.load(Ordering::Acquire)&&!p.computes()
                &&!p.shaders.is_empty()&&super::skipped_shader(&p.shaders).is_none()){
                costly_history.remember(&key,ms);
            }
        }
        let extra=SCENE_COSTLY_MAX.min(limit.saturating_sub(observed.len()+early.len()));
        let costly:Vec<_>=costly_scene_order(&costly_history,&known,extra,SCENE_COSTLY_BUDGET_MS)
            .iter().filter_map(|k|map.get(k).cloned()).collect();
        (observed,early,costly)
    };
    let scheduled=observed.iter().filter(|p|prefetch_resident(p)).count();
    let early_scheduled=early.iter().filter(|p|prefetch_resident(p)).count();
    let costly_scheduled=costly.iter().filter(|p|prefetch_resident(p)).count();
    (observed.len(),scheduled,early_scheduled,costly_scheduled)
}
pub fn begin_render_phases(){
    // Full workers during the title's existing loading phase, rather than
    // serial driver creation on its render threads when the world appears.
    AT_PHASES.store(true,Ordering::Release);
    AVAILABLE.notify_all();
    arm_scene_guard();
    let (observed,queued,early,costly)=prefetch_world_scene();
    tracing::info!(observed,queued,early,costly,limit=used_limit().min(SCENE_HISTORY_MAX),
        "VI render phase resident prefetch: observed, persistent and measured costly PSOs");
}
pub(crate) fn created(p: Pending) -> Arc<Pending> {
    TITLE_FIRST_CREATED.store(true,Ordering::Release);
    LISTED.call_once(listed);
    CREATED[usize::from(p.computes())].fetch_add(1, Ordering::Relaxed);
    let p=shared(p);
    p.title_created.store(true,Ordering::Release);
    if should_prefetch(p.lasting(),observed_prefetch_keys().contains(&p.key),
        HOLD.load(Ordering::Acquire),PREPARE_DISK_ONLY.load(Ordering::Acquire)){
        prefetch_resident(&p);
    }
    queue(&p);
    p
}

/// Build the complete recorded set before any title thread runs. Reuse the
/// same queue/PSO objects in this process, so retained PSOs and compute work
/// do not have to be made in a second process. Other graphics objects are
/// released after their blobs are verified to keep RAM use bounded.
/// Warm archive-discovered shader containers with the actual runtime translator.
/// Only a real successfully created compute PSO is eligible for the permanent
/// recipe book. Graphics shaders do not imply any arbitrary graphics state.
fn warm_static_catalog()->Result<(),String>{
    let Some(dir)=super::created::catalog_dir() else{return Ok(())};
    let path=dir.join("static-discovered-shaders.bin");
    if !path.is_file(){return Ok(())}
    let meta=std::fs::metadata(&path).map_err(|e|format!("static catalog metadata: {e}"))?;
    let stamp=std::env::var("LARP_VI_CACHE_SCOPE").ok().filter(|v|v.len()==64&&v.bytes().all(|b|b.is_ascii_hexdigit()))
        .and_then(|v|Some(format!("{v}:{}:{}",meta.len(),meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos())));
    let marker=super::blobs::dir().map(|d|d.join("vi-static-warm-scope-v1.txt"));
    if let (Some(stamp),Some(marker))=(&stamp,&marker){
        if std::fs::read_to_string(marker).is_ok_and(|s|s==*stamp){
            println!("VI_STATIC_WARM_REUSED");return Ok(())
        }
    }
    let bytes=std::fs::read(path).map_err(|e|format!("static shader book: {e}"))?;
    if !bytes.starts_with(b"VICPSHD1"){return Err("invalid static shader book".into())}
    let mut known:HashSet<String>=HashSet::new();
    super::created::visit_list(|l| known.extend(l.shaders.into_iter().map(|(_,h)|h)));
    let mut at=8usize;let mut unique=HashSet::new();let mut containers=Vec::new();
    while at<bytes.len(){
        let n=u32::from_le_bytes(bytes.get(at..at+4).ok_or("torn static length")?.try_into().map_err(|_|"static length")?) as usize;
        at+=4;
        if n<32||n>64*1024*1024{return Err("invalid static shader size".into())}
        let b=bytes.get(at..at+n).ok_or("torn static record")?;at+=n;
        let h=blake3::hash(b);
        if !known.contains(&h.to_hex()[..16])&&unique.insert(h){containers.push((h,b));}
    }
    if containers.is_empty(){return Ok(())}
    let next=AtomicUsize::new(0);let translated=AtomicU64::new(0);let failed=AtomicU64::new(0);let unsupported=AtomicU64::new(0);
    let promoted=AtomicU64::new(0);let compute_failed=AtomicU64::new(0);
    let report=Mutex::new(Vec::<String>::new());
    println!("VI_STATIC_WARM_BEGIN containers={}",containers.len());
    std::thread::scope(|scope|{
        for _ in 0..worker_count().min(containers.len()){
            scope.spawn(||{
                while let Some((hash,b))=containers.get(next.fetch_add(1,Ordering::Relaxed)){
                    use larp_shader::{Container,FourCC,HwStage};
                    let stage=Container::parse(b).ok().and_then(|c|larp_shader::native_programs(c.part(FourCC::DXIL)?.data).ok())
                        .and_then(|v|v.iter().find_map(|p|match p.stage{
                            HwStage::Cs=>Some("compute"),HwStage::Vs=>Some("vertex"),HwStage::Ps=>Some("pixel"),HwStage::Ms=>Some("mesh"),_=>None
                        }));
                    let Some(stage)=stage else{
                        unsupported.fetch_add(1,Ordering::Relaxed);
                        report.lock().unwrap_or_else(|e|e.into_inner()).push(format!("{} unsupported stage",hash.to_hex()));continue
                    };
                    let shader=super::shader_hashed(stage,b,*hash);
                    if shader.translated().is_none(){
                        failed.fetch_add(1,Ordering::Relaxed);
                        report.lock().unwrap_or_else(|e|e.into_inner()).push(format!("{} {stage} translation failed",hash.to_hex()));continue
                    }
                    translated.fetch_add(1,Ordering::Relaxed);
                    if stage=="compute"{
                        let shaders=[shader.clone()];
                        if super::skipped_shader(&shaders).is_none()&&left_out(&shaders).is_none()&&HostPipeline::new(&shaders,None,false).is_some(){
                            let mut record=super::created::Record::new(false);record.shader(&shader);
                            let key=key_of(std::iter::once((stage,shader.hash.as_str())),None);
                            super::created::note(&key,&record,&shaders);
                            promoted.fetch_add(1,Ordering::Relaxed);
                        }else{
                            compute_failed.fetch_add(1,Ordering::Relaxed);
                            report.lock().unwrap_or_else(|e|e.into_inner()).push(format!("{} compute PSO refused",hash.to_hex()));
                        }
                    }
                }
            });
        }
    });
    let count=containers.len();
    let good=translated.load(Ordering::Relaxed);let bad=failed.load(Ordering::Relaxed);let unknown=unsupported.load(Ordering::Relaxed);
    let made=promoted.load(Ordering::Relaxed);let rejected=compute_failed.load(Ordering::Relaxed);
    if good+bad+unknown!=count as u64{return Err("static shader accounting incomplete".into())}
    if let Some(result)=super::created::save(){result.map_err(|e|format!("cannot persist discovered compute recipes: {e}"))?;}
    let mut lines=report.into_inner().unwrap_or_else(|e|e.into_inner());lines.sort();
    let mut text=format!("total={count} translated={good} failed={bad} unsupported={unknown} compute_promoted={made} compute_failed={rejected}\n");
    for line in lines{text.push_str(&line);text.push('\n');}
    let tmp=dir.join("vi-static-warm-result.txt.part");
    std::fs::write(&tmp,text).and_then(|_|std::fs::rename(tmp,dir.join("vi-static-warm-result.txt"))).map_err(|e|format!("cannot persist static translation report: {e}"))?;
    println!("VI_STATIC_WARM_RESULT total={count} translated={good} failed={bad} unsupported={unknown} compute_promoted={made} compute_failed={rejected}");
    if bad==0&&rejected==0{
        if let (Some(stamp),Some(marker))=(stamp,marker){
            let tmp=marker.with_extension("part");
            std::fs::write(&tmp,stamp).and_then(|_|std::fs::rename(tmp,marker)).map_err(|e|format!("static warm receipt: {e}"))?;
        }
    }
    Ok(())
}
pub fn prepare_before_title(only:bool) -> Result<(),String> {
    // The launcher may continue with the same device and validated PSO objects.
    if crate::host::host().is_none(){return Err("prestart D3D12 device unavailable".into())}
    crate::descriptor::host::probe_view_limit();
    warm_static_catalog()?;
    let (list,bytes)=super::created::checked_books()?;
    let mut stored=super::created::ListedShaders::new(&bytes);
    let with_variant=super::created::quads();
    let target_sets:HashSet<String>=list.iter().filter(|l|with_variant.contains(&l.key())).filter_map(|l|Some(l.graphics()?.target_set())).collect();
    // Resolve the complete set before starting a worker. Missing shader
    // containers fail the gate, rather than disappear from the total.
    let mut unique=HashSet::new();let mut jobs=Vec::new();let mut variants=0usize;
    for l in list.iter() {
        let shaders:Vec<_>=l.shaders.iter().map(|(stage,hash)|stored.resolve(stage,hash).ok_or_else(||format!("missing recorded shader {stage} {hash}"))).collect::<Result<_,_>>()?;
        if shaders.is_empty() || super::skipped_shader(&shaders).is_some(){return Err("empty or explicitly skipped recorded pipeline".into())}
        let graphics=l.graphics();let variant=graphics.as_ref().is_some_and(|g|target_sets.contains(&g.target_set()));
        let p=shared(Pending::new(shaders,graphics));if unique.insert(p.key.clone()){jobs.push(p.clone());}
        if variant {let q=shared(Pending::quad_of(&p));if unique.insert(q.key.clone()){jobs.push(q);variants+=1;}}
    }
    let total=jobs.len() as u64;if total==0{return Err("no recorded pipelines".into())}
    let mut started=false;LISTED.call_once(||{started=true;});if !started{return Err("prestart called after title pipeline initialization".into())}
    HOLD.store(true,Ordering::Relaxed);PREPARE_DISK_ONLY.store(only,Ordering::Release);KEEP_PRESTART_HOT.store(false,Ordering::Release);PRESTART_ACTIVE.store(true,Ordering::Release);
    println!("VI_PRESTART_BEGIN recipes={} variants={variants} unique={total}",list.len());
    // Queue all exact recorded recipes (deduplicated); full startup workers.
    for p in &jobs {queue(p);}
    LISTED_QUEUED.store(true,Ordering::Relaxed);
    loop {
        let ok=PRESTART_OK.load(Ordering::Relaxed);let known=PRESTART_KNOWN_FAIL.load(Ordering::Relaxed);let failed=PRESTART_FAIL.load(Ordering::Relaxed);
        println!("{} of {total} pipelines checked; compiled/loaded {ok}; existing failures {known}; new failures {failed}",ok+known+failed);
        if WAITING.load(Ordering::Relaxed)==0 && BUSY.load(Ordering::Relaxed)==0 {break;}
        std::thread::sleep(Duration::from_secs(1));
    }
    PRESTART_ACTIVE.store(false,Ordering::Release);PREPARE_DISK_ONLY.store(false,Ordering::Release);
    let promoted=commit_hot_bank();
    println!("VI_PRESTART_RESIDENT observed={} measured_extra={promoted} graphics_limit={}",warm_used().len(),used_limit());
    let ok=PRESTART_OK.load(Ordering::Relaxed);let known=PRESTART_KNOWN_FAIL.load(Ordering::Relaxed);let failed=PRESTART_FAIL.load(Ordering::Relaxed);
    super::blobs::prestart_flush()?;
    println!("VI_PRESTART_RESULT total={total} ready={ok} existing_failures={known} unexpected_failures={failed} pending=0");
    if ok!=total || failed!=0 || known!=0 || total==0 {return Err(format!("prestart incomplete: {ok}/{total} ready, {known} existing compute refusals, {failed} other failures"));}

    if let Some(result)=super::created::save(){result.map_err(|e|format!("cannot persist catalog: {e}"))?;}
    save_rehydrate_history();
    if !only{
        // LISTED has been consumed and the resident PSOs remain in SHARED.
        // Never hold title input for this same list a second time.
        HOLD.store(false,Ordering::Release);
        let (loaded,compiled,cached,absent,damaged)=super::blobs::vi_startup_counts();
        println!("VI_STARTUP_READY completed={total} pending=0 loaded={loaded} compiled={compiled} cached={cached} absent={absent} damaged={damaged}");
        progress();
    }
    println!("VI_PRESTART_RELEASE");Ok(())
}

/// Queues every pipeline the list of earlier runs names
/// (`super::created`), on a thread of its own, and starts the progress
/// ([`progress`]). The title creates its first pipelines in its first
/// seconds, before its menu; from then the workers have the whole set, the
/// second batch included, which the title itself creates only when its
/// world loads.
///
/// With each listed pipeline the quad mask variant ([`Pending::quad_of`])
/// if it draws to a target set a variant was drawn with. The title sets a
/// quad sample mask for the fading draws of its G-buffer draw lists, LOD
/// cross-fades and entity alpha, and one title pipeline serves its masked
/// and unmasked draws:
/// which pipelines fade is said only at the draw, but a creation
/// says what it draws to. In one run 382 of the 451 pipelines with a
/// variant drew to the two six-target sets, which 6,924 of the listed
/// creations do.
static PLAY_LIST:OnceLock<Vec<Arc<Pending>>>=OnceLock::new();
pub fn arm_play_startup(){
    HOLD.store(true,Ordering::Release);
    crate::vi_window::arm_gate();
}
fn gated_play()->bool{std::env::var_os("LARP_VI_START_ACK").is_some()}
fn adaptive_catalog()->bool{std::env::var_os("LARP_VI_ADAPTIVE_CATALOG").is_some_and(|v|v=="1")}
fn discovery_only()->bool{std::env::var_os("LARP_VI_DISCOVERY_ONLY").is_some_and(|v|v=="1")}

fn listed() {
    HOLD.store(true, Ordering::Relaxed);
    let spawned=std::thread::Builder::new().name("larp-pipelines-listed".into()).spawn(||{
        let result=(||->Result<(),String>{
            if crate::host::host().is_none(){return Err("startup D3D12 device unavailable".into())}
            crate::descriptor::host::probe_view_limit();
            let adaptive=adaptive_catalog();
            if adaptive {
                if let Err(e)=warm_static_catalog(){println!("VI_ADAPTIVE_WARNING static shader warmup: {e}");}
            }else{warm_static_catalog()?;}
            let (list,bytes)=if adaptive{super::created::checked_books_adaptive()?}else{super::created::checked_books()?};
            let mut stored=super::created::ListedShaders::new(&bytes);
            let with_variant=super::created::quads();
            let target_sets:HashSet<String>=list.iter().filter(|l|with_variant.contains(&l.key())).filter_map(|l|Some(l.graphics()?.target_set())).collect();
            let mut seen=HashSet::new();let mut jobs=Vec::new();let mut variants=0usize;
            for l in list.iter(){
                let shaders:Vec<_>=l.shaders.iter().map(|(stage,hash)|stored.resolve(stage,hash).ok_or_else(||format!("missing recorded shader {stage} {hash}"))).collect::<Result<_,_>>()?;
                if shaders.is_empty()||super::skipped_shader(&shaders).is_some(){return Err("empty or explicitly skipped recorded pipeline".into())}
                let graphics=l.graphics();let variant=graphics.as_ref().is_some_and(|g|target_sets.contains(&g.target_set()));
                let p=shared(Pending::new(shaders,graphics));
                if seen.insert(p.key.clone()){jobs.push(p.clone());}
                if variant{let q=shared(Pending::quad_of(&p));if seen.insert(q.key.clone()){jobs.push(q);variants+=1;}}
            }
            if jobs.is_empty()&&!adaptive{return Err("no recorded pipelines".into())}
            if adaptive{println!("VI_ADAPTIVE_STARTUP seed_recipes={} compatible_jobs={}",list.len(),jobs.len());}
            println!("VI_PRESTART_BEGIN recipes={} variants={variants} unique={}",list.len(),jobs.len());
            for p in &jobs{queue(p);}
            PLAY_LIST.set(jobs).map_err(|_|"startup catalog already published")?;
            LISTED_QUEUED.store(true,Ordering::Release);
            Ok(())
        })();
        if let Err(e)=result{println!("Error: VI startup catalog: {e}");std::process::exit(1);}
    });
    if let Err(e)=spawned{println!("Error: VI startup worker: {e}");std::process::exit(1);}
    progress();
}
/// Whether listed has queued all it had.
static LISTED_QUEUED: AtomicBool = AtomicBool::new(false);

/// Whether the title is kept at its menu ([`holding_input`]).
static HOLD: AtomicBool = AtomicBool::new(false);

/// Whether the title gets no input yet: from its first creation of a
/// pipeline until the workers' queue has been empty for [`HOLD_EMPTY`]
/// with the listed pipelines queued. The title's menu shows and its world
/// does not start; the menu's own first batch is created within 4 s of
/// the first creation (58,003 graphics pipelines), far
/// faster than the workers make it, so a queue that long empty has no
/// more coming before a button is pressed. Held once: the pipelines the title creates
/// later (the second batch of a first run, with no list; tens in play)
/// are made beside the title.
pub fn holding_input() -> bool {
    HOLD.load(Ordering::Relaxed)
}

const HOLD_EMPTY: Duration = Duration::from_secs(3);

/// Whether the title stands in [`wait_until_all_made`] (its watchdog is
/// fed meanwhile, [`feeder`]).
static AT_PHASES: AtomicBool = AtomicBool::new(false);

/// Returns when no pipeline is queued or being made: called on the
/// title's thread where the title itself waits for all its pipeline jobs,
/// at the end of the routine that builds its render phases
/// (`frame_render_phases_create`).
/// That routine's constructors create the
/// title's second batch, some 23,500 pipelines, after the start is
/// pressed, and then wait with no limit for the console's compiles; here
/// a creation returns at once, so that wait is over at once and the world
/// started 23 s later with the batch still being made. In a run whose
/// list named the batch ([`listed`]) the queue is empty by then, and this
/// returns at once; in a first run the title stands on its loading screen
/// until the batch is made, the count at the top ([`progress`]).
pub fn wait_until_all_made() {
    let began = Instant::now();
    let waiting = WAITING.load(Ordering::Relaxed);
    feeder();
    AT_PHASES.store(true, Ordering::Release);AVAILABLE.notify_all();
    while WAITING.load(Ordering::Acquire) > 0 || BUSY.load(Ordering::Acquire) > 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
    AT_PHASES.store(false, Ordering::Release);AVAILABLE.notify_all();
    tracing::info!(
        queued_at_its_start = waiting,
        ms = began.elapsed().as_millis() as u64,
        "pipelines: the title's render phases are built, it was held until every queued pipeline was made"
    );
}

/// Pipelines made of those ever queued (by workers and by title threads).
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// One left the queue made.
fn finished() {
    FINISHED.fetch_add(1, Ordering::Relaxed);
    if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
        say_drained();
    }
}

/// Reports initial preparation to the launcher and ends the input hold.
/// The game image never receives a pipeline compilation overlay.
fn finish_gated_play()->Result<(),String>{
    let listed=PLAY_LIST.get().ok_or("startup catalog missing")?;
    // The portable subset is only a head start. In adaptive mode the actual
    // title-created startup PSOs are the readiness contract; an unused
    // speculative seed recipe cannot prevent a compatible title from booting.
    let actual;
    let jobs=if adaptive_catalog(){
        let shared=SHARED.lock().unwrap_or_else(|e|e.into_inner());
        actual=shared.as_ref().map(|map|map.values().filter(|p|
            p.title_created.load(Ordering::Acquire)&&!p.shaders.is_empty()&&super::skipped_shader(&p.shaders).is_none()
        ).cloned().collect::<Vec<_>>()).unwrap_or_default();
        let seed_failed=listed.iter().filter(|p|!p.title_created.load(Ordering::Acquire)&&p.made.get().is_some_and(|v|v.is_none())).count();
        println!("VI_ADAPTIVE_OBSERVED startup_jobs={} unused_seed_failures={seed_failed}",actual.len());
        &actual
    }else{listed};
    let total=jobs.len();
    if total==0{return Err("title did not create any usable startup pipelines".into())}
    let ready=jobs.iter().filter(|p|match p.made.get(){Some(m)=>m.is_some(),None=>p.warmed.load(Ordering::Acquire)}).count();
    let failed=total-ready;
    super::blobs::prestart_flush()?;
    if let Some(result)=super::created::save(){result.map_err(|e|format!("cannot persist catalog: {e}"))?;}
    save_rehydrate_history();
    println!("VI_PRESTART_RESULT total={total} ready={ready} existing_failures=0 unexpected_failures={failed} pending=0");
    if failed!=0{return Err(format!("startup incomplete: {ready}/{total} ready"))}
    super::blobs::consume_legacy();
    let (loaded,compiled,cached,absent,damaged)=super::blobs::vi_startup_counts();
    println!("VI_STARTUP_READY completed={total} pending=0 loaded={loaded} compiled={compiled} cached={cached} absent={absent} damaged={damaged}");
    println!("VI_PRESTART_RELEASE");
    if discovery_only(){
        // The title ran only in a cloaked window and isolated data directory.
        // All recorded books and driver blobs have already been flushed.
        println!("VI_PRESTART_ONLY_DONE");
        use std::io::Write as _;
        std::io::stdout().flush().map_err(|e|e.to_string())?;
        std::process::exit(0);
    }
    crate::vi_window::wait_for_gate_ack()?;
    HOLD.store(false,Ordering::Release);
    crate::vi_window::release_gate();
    println!("VI_PRESTART_UI_ACKNOWLEDGED");
    let queued=prefetch_slow_scene();
    tracing::info!(queued,"VI menu resident prefetch of measured stalls");
    Ok(())
}
fn progress() {
    let spawned = std::thread::Builder::new().name("larp-pipelines-progress".into()).spawn(|| {
        // What was finished when the batch began, and since when the queue is empty.
        let mut batch_from = FINISHED.load(Ordering::Relaxed);
        let mut empty_since: Option<Instant> = None;
        let mut last_saved=Instant::now();
        let launcher = std::env::var_os("LARP_VI_LAUNCHER_PROGRESS").is_some_and(|v|v=="1");
        let mut startup_done = !HOLD.load(Ordering::Acquire);
        let mut last_report = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(250));
            if last_saved.elapsed()>=Duration::from_secs(2) { save_used_graphics();save_slow_graphics();last_saved=Instant::now(); }
            let waiting = WAITING.load(Ordering::Relaxed);
            let made = FINISHED.load(Ordering::Relaxed).saturating_sub(batch_from);
            let of = made + waiting;
            let hold = HOLD.load(Ordering::Relaxed);
            if waiting == 0 && BUSY.load(Ordering::Acquire)==0 {
                let since = *empty_since.get_or_insert_with(Instant::now);
                if hold && TITLE_FIRST_CREATED.load(Ordering::Acquire) && LISTED_QUEUED.load(Ordering::Relaxed) && since.elapsed() >= HOLD_EMPTY {
                    if gated_play(){
                        if let Err(e)=finish_gated_play(){println!("Error: {e}");std::process::exit(1);}
                    }else{
                        HOLD.store(false, Ordering::Release);
                        let (loaded,compiled,cached,absent,damaged)=super::blobs::vi_startup_counts();
                        println!("VI_STARTUP_READY completed={} pending=0 loaded={loaded} compiled={compiled} cached={cached} absent={absent} damaged={damaged}",FINISHED.load(Ordering::Relaxed));
                    }
                    startup_done=true;
                    tracing::info!(made, "pipelines: every queued one is made, the title gets its input");
                }
                if !HOLD.load(Ordering::Relaxed) {
                    batch_from = FINISHED.load(Ordering::Relaxed);
                    continue;
                }
            } else {
                empty_since = None;
            }
            if launcher && !startup_done {
                // Initial startup remains input-gated; progress belongs only
                // in the launcher. Gameplay compilation remains functional.
                if last_report.elapsed()>=Duration::from_secs(1) {
                    let (loaded,compiled,cached,absent,damaged)=super::blobs::vi_startup_counts();
                    let checked=made.max(cached).max(loaded.saturating_add(compiled).saturating_add(cached));let total=PLAY_LIST.get().map_or(of.saturating_add(cached),|j|j.len() as u64).max(checked);println!("VI_STARTUP_PROGRESS {checked} of {total} pipelines; loaded={loaded} compiled={compiled} cached={cached} absent={absent} damaged={damaged}");
                    last_report=Instant::now();
                }
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread for their progress, the title is not held at its menu");
        HOLD.store(false, Ordering::Relaxed);
    }
}

/// Title pipelines created (with shaders): graphics and mesh, compute.
static CREATED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` while frame `frame` has budget left ([`WAIT_BUDGET`]).
///
/// The frame's budget is one for all threads together: a thread that
/// waits takes what is left of it and gives back what it did not use.
/// Counted only when a wait had ended, the budget was one per thread: each
/// of the title's five recording threads began its first wait of a frame
/// with nothing counted yet and waited the whole half second, 2.5 s of
/// waiting in every frame in which pipelines were being made (several runs:
/// "2504 ms waiting for pipelines" in each such frame).
fn run_with_frame_budget(
    spent_lock: &Mutex<(u64, Duration)>,
    budget: Duration,
    frame: u64,
    f: impl FnOnce(Duration),
) {
    let left = {
        let mut spent = spent_lock.lock().unwrap_or_else(|e| e.into_inner());
        if spent.0 != frame {
            *spent = (frame, Duration::ZERO);
        }
        let left = budget.saturating_sub(spent.1);
        spent.1 += left;
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    f(left);
    let waited = started.elapsed().min(left);
    {
        let mut spent = spent_lock.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == frame {
            spent.1 = spent.1.saturating_sub(left - waited);
        }
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

fn wait(p: &Pending, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait in the frame's budget");
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now).
    static SPENT: Mutex<(u64, Duration)> = Mutex::new((u64::MAX, Duration::ZERO));
    run_with_frame_budget(&SPENT, WAIT_BUDGET, frame, |left| {
        // (A graphics pipeline takes a driver well under the budget mostly;
        // one made here can take longer, and the frame's budget is spent then.)
        if !p.computes() && claim(p) {
            make_here(p);
        } else {
            until_made(p, left);
        }
    });
}

/// Waits up to `budget` per title frame (shared across all threads) for a
/// worker to finish `p`, never calling `make_here()` on the title thread.
fn wait_budgeted(p: &Pending, frame: u64, budget: Duration) {
    let _zone = larp_tracy::zone!("pipeline: budgeted worker wait");
    static SPENT: Mutex<(u64, Duration)> = Mutex::new((u64::MAX, Duration::ZERO));
    run_with_frame_budget(&SPENT, budget, frame, |left| {
        until_made(p, left);
    });
}

/// Where a pipeline stands with the makers.
const NOT_QUEUED: u8 = 0;
/// Listed, or created by the title, and asked for by nothing yet.
const QUEUED: u8 = 1;
/// A draw or dispatch asks for it now ([`ready`]): ahead of the queued.
const REQUESTED: u8 = 2;
const MAKING: u8 = 3;

struct Queue {
    queued: VecDeque<Arc<Pending>>,
    requested: VecDeque<Arc<Pending>>,
}

impl Queue {
    const fn new() -> Self {
        Self {
            queued: VecDeque::new(),
            requested: VecDeque::new(),
        }
    }

    /// Queues a pipeline, or puts a queued one among those asked for.
    /// Returns whether it is new to the queue, or `None` if nothing changed.
    fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        if priority == REQUESTED {
            self.requested.push_back(p.clone());
        } else {
            self.queued.push_back(p.clone());
        }
        Some(prev == NOT_QUEUED)
    }

    fn pop(&mut self) -> Option<Arc<Pending>> {
        // A requested entry can have been claimed by a title thread ([`claim`]).
        let requested = std::iter::from_fn(|| self.requested.pop_front())
            .find(|p| p.queue_state.load(Ordering::Relaxed) == REQUESTED);
        // A queued entry can have been asked for since, and claimed.
        let p = requested.or_else(|| {
            std::iter::from_fn(|| self.queued.pop_front()).find(|p| p.queue_state.load(Ordering::Relaxed) == QUEUED)
        })?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some(p)
    }
}

static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();

/// Queues `p`, or puts it ahead of the queued for a draw that asks. Queue
/// changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    // An ask looks under the lock ([`Queue::push`]): a worker may be about
    // to release the pipeline it is making ([`Pending::make`]).
    if priority != REQUESTED && p.queue_state.load(Ordering::Relaxed) >= priority {
        return;
    }
    if !workers() {
        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {
            p.make();
        }
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(new) = queue.push(p, priority) {
        if new {
            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        AVAILABLE.notify_one();
    }
}

/// Limit new driver compiles while playing, but keep the full worker pool
/// during the menu and render-phase build. Reserve under the queue lock;
/// no worker can exceed the limit due to a race. Never drop queued work.
fn play_workers() -> u64 {
    static N:OnceLock<u64>=OnceLock::new();
    *N.get_or_init(|| {let n=std::env::var("LARP_VI_PLAY_COMPILE_WORKERS").ok().and_then(|s|s.parse::<u64>().ok()).unwrap_or(32).clamp(1,32);tracing::info!(workers=n,"VI gameplay compile worker limit");n})
}
fn next() -> Arc<Pending> {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        let loading=HOLD.load(Ordering::Relaxed)||AT_PHASES.load(Ordering::Relaxed)||!LISTED_QUEUED.load(Ordering::Relaxed);
        if (loading || BUSY.load(Ordering::Relaxed)<play_workers()) && let Some(p)=queue.pop() {
            BUSY.fetch_add(1,Ordering::Relaxed);return p;
        }
        queue=AVAILABLE.wait_timeout(queue,Duration::from_millis(100)).unwrap_or_else(|e|e.into_inner()).0;
    }
}

/// How many workers make pipelines: three quarters of the logical
/// processors, 2 to 24. A worker is busy for the whole of a compile (the
/// driver's compiler runs on the calling thread), and the whole set is
/// made while the title stands at its menu ([`holding_input`]), where it
/// has little to do itself. On a 32-thread PC (16 cores) the
/// driver's compiles run side by side, at a cost each: the 176 compute
/// pipelines over 0.2 s that one run made one or two at a time took 344 s
/// there, 427 s with eight in flight (1.24 times as long each)
/// and 710 s with 24 (an offline warm of that time on an empty cache, our
/// translation on the same threads, 2.06 times): 8 / 1.24 = 6.5 and
/// 24 / 2.06 = 11.7 compiles' worth at once. Offline, 32 threads made the
/// 83,579 listed pipelines anew in 253 s.
fn worker_count() -> usize {
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    let env_val = std::env::var("LARP_PRELOAD_THREADS")
        .or_else(|_| std::env::var("LARP_PRELOAD_CPU"))
        .ok();
    let workers = match env_val.as_deref().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("low") => (logical / 4).max(1),
        Some("medium" | "med") => (logical / 2).max(2),
        Some("high") => (logical * 3 / 4).clamp(2, 24),
        Some("max" | "full") => logical.clamp(2, 32),
        Some(n) => n.parse::<usize>().ok().map(|v| v.clamp(1, 32)).unwrap_or((logical * 3 / 4).clamp(2, 24)),
        None => (logical * 3 / 4).clamp(2, 24),
    };
    tracing::info!(workers, "host pipeline workers: started");
    workers
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let workers = worker_count();
        for i in 0..workers {
            let spawned = std::thread::Builder::new()
                .name(format!("larp-pipelines-{i}"))
                .spawn(|| {
                    // Below the title's own threads (loading, recording).
                    // SAFETY: a plain call on our own thread.
                    unsafe {
                        use windows::Win32::System::Threading::*;
                        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
                    }
                    loop {
                        let asked = Instant::now();
                        let p = next();
                        let began = Instant::now();
                        p.make();
                        BUSY.fetch_sub(1, Ordering::Relaxed);
                        AVAILABLE.notify_all();
                        let ns = |d: Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
                        WORKER_NS[0].fetch_add(ns(began - asked), Ordering::Relaxed);
                        WORKER_NS[1].fetch_add(ns(began.elapsed()), Ordering::Relaxed);
                        finished();
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "host pipeline workers: one not started");
            } else {
                WORKERS.fetch_add(1, Ordering::Relaxed);
                running = true;
            }
        }
        running
    })
}

/// The workers' time since the start, in ns: waiting for a pipeline to
/// make, and making them (of which the translations' and the host's are
/// `TRANSLATION_NS` and the blobs' counts). Read by [`say_drained`].
static WORKER_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: the "host pipelines: all made" line, after
/// a batch of 10 or more.
fn say_drained() {
    use super::blobs::{LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::debug!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed),
            kept_for_draws = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
            kept_compute = KEPT_COMPUTE.load(Ordering::Relaxed),
            released_unasked = RELEASED.load(Ordering::Relaxed),
            not_made_blob_on_disk = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
            lasting_waits_kept = KEPT[0].load(Ordering::Relaxed),
            lasting_waits_lost = KEPT[1].load(Ordering::Relaxed),
            lasting_wait_ms = KEPT_MS.load(Ordering::Relaxed),
            created_graphics = CREATED[0].load(Ordering::Relaxed),
            created_compute = CREATED[1].load(Ordering::Relaxed),
            short_wait_episodes = SHORT[0].load(Ordering::Relaxed),
            short_wait_episode_ms = SHORT[1].load(Ordering::Relaxed),
            watchdog_feeds = FEEDS.load(Ordering::Relaxed),
            resident_gb = format_args!("{:.1}", crate::host::private_resident() as f64 / 1e9),
            workers_waiting_s = WORKER_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            workers_making_s = WORKER_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            translating_s = super::TRANSLATION_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            waiting_for_translations_s =
                super::TRANSLATION_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            "host pipelines: all made"
        );
    }
}

/// Breakable-glass alpha prepass pixel shader that crashes AMD's `amdxc64`
/// shader compiler on RX 9060 XT / 9070 XT (RDNA 3/4). Skipped automatically
/// on AMD GPUs unless `LARP_AMD_GLASS_PREPASS=1`.
const AMD_GLASS_PREPASS: &str = "cad3ecfdcdcf2a7d";

/// Shader hashes whose pipelines are skipped via `LARP_LEAVE_OUT=<hash>[,...]`.
fn leave_out() -> &'static [String] {
    static HASHES: OnceLock<Vec<String>> = OnceLock::new();
    HASHES.get_or_init(|| {
        std::env::var("LARP_LEAVE_OUT")
            .unwrap_or_default()
            .split(',')
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .collect()
    })
}

fn amd_glass_left_out(shaders: &[Arc<Shader>]) -> bool {
    static KEEP: OnceLock<bool> = OnceLock::new();
    if *KEEP.get_or_init(|| std::env::var_os("LARP_AMD_GLASS_PREPASS").is_some_and(|v| v == "1")) {
        return false;
    }
    static IS_AMD: OnceLock<bool> = OnceLock::new();
    let is_amd = *IS_AMD.get_or_init(|| crate::host::host().is_some_and(|h| h.is_amd()));
    is_amd && shaders.iter().any(|s| s.hash.eq_ignore_ascii_case(AMD_GLASS_PREPASS))
}

fn left_out(shaders: &[Arc<Shader>]) -> Option<&'static str> {
    if !leave_out().is_empty() && shaders.iter().any(|s| leave_out().contains(&s.hash)) {
        return Some("named in LARP_LEAVE_OUT");
    }
    if amd_glass_left_out(shaders) {
        return Some("AMD amdxc64 breakable-glass prepass crash workaround (LARP_AMD_GLASS_PREPASS=1 keeps it)");
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_wait_budget_handles_opt_in_values() {
        assert_eq!(parse_wait_budget(None), None);
        assert_eq!(parse_wait_budget(Some("")), None);
        assert_eq!(parse_wait_budget(Some("0")), None);
        assert_eq!(parse_wait_budget(Some(" 0 ")), None);
        assert_eq!(parse_wait_budget(Some("-5")), None);
        assert_eq!(parse_wait_budget(Some("invalid")), None);
        assert_eq!(parse_wait_budget(Some("8")), Some(Duration::from_millis(8)));
        assert_eq!(parse_wait_budget(Some(" 12 ")), Some(Duration::from_millis(12)));
    }
}

#[cfg(test)]
#[test]
fn vi_retention_prioritizes_slow_and_preserves_exact_history(){
    let mut used=UsedGraphics::default();let mut slow=SlowGraphics::default();
    let a="00000000000000000000000000000001";let b="00000000000000000000000000000002";
    let c="00000000000000000000000000000003";let d="00000000000000000000000000000004";
    let x="00000000000000000000000000000005";
    for k in [a,b,c,d]{used.remember(k,8);}
    slow.remember(x,2200);
    let keys=retention_set(&used,&slow,4);
    assert_eq!(keys.len(),4);assert!(keys.contains(x)&&keys.contains(d)&&keys.contains(c)&&keys.contains(b));
}
#[cfg(test)]
#[test]
fn vi_rehydrate_learning_fills_spare_only(){
    let a="00000000000000000000000000000001";let b="00000000000000000000000000000002";let c="00000000000000000000000000000003";
    let mut keys:HashSet<String>=[a.to_owned()].into_iter().collect();let mut learned=SlowGraphics::default();
    learned.remember(b,500);learned.remember(c,100);
    add_rehydrate_candidates(&mut keys,&learned,2);
    assert_eq!(keys.len(),2);assert!(keys.contains(a)&&keys.contains(b));assert!(!keys.contains(c));
}