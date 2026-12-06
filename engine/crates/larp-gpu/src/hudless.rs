//! The colour of a presented frame without the title's interface, for
//! frame generation's UI exclusion (DLSS-G's `DLSSG.HUDLess`, FSR's
//! `hudless`): where the interface is drawn into the texture the title
//! presents by one triangle of the interface composite, the texture as it
//! is before that draw is copied into one of our textures in front of it,
//! and the present after the list's submission tags the frame with the
//! copy. Mirrors `victory-gpu`'s `streamline.rs` hudless capture.
//!
//! A copy is recorded by [`before_target_draw`], called from
//! `crate::draw` before a draw into a single colour target with no
//! depth, while frame generation is on ([`wanted`]): the target is one
//! the title presents ([`SHOWN`]) and the draw is the title's interface
//! composite ([`INTERFACE_COMPOSITE`]; `triangle`: one triangle, one
//! instance). One copy a list ([`crate::host::HostList::hudless`]); a
//! list that recorded one has it taken at its submission
//! ([`submitted`], from `crate::host`), and the present of its target
//! ([`presented`], from `crate::dlssfg`) takes the first copy submitted
//! for it since the target's last present.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use windows::Win32::Foundation::RECT;

use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST,
    ID3D12Resource,
};
use windows::core::Interface;

use crate::host::HostList;
use crate::object::This;
use crate::pipeline::host::HostPipeline;

/// The title's interface composite where the interface is no plane of the
/// present: one triangle that blends the interface target over the
/// frame's colour, the frame's last draw into the texture it presents.
/// The hashes are the shaders' content hashes (`pipeline.rs` `Shader::hash`,
/// blake3's first 16 hex digits), as `victory-gpu` names the same draw.
pub(crate) const INTERFACE_COMPOSITE: [&str; 2] = ["0602c2384acbb3b2", "a78d088fa55aa495"];

/// The title's hero composite where the interface is no plane of the
/// present: the draw that puts the scene into the texture the title
/// presents, before the interface composite. Its scissor leaves the bars
/// of a cinematic's aspect unwritten — they stay the target's clear
/// colour on the title's picture — and the scissor of each such draw
/// into a presented texture is kept for the present ([`take_bars`]),
/// which repaints them on the frames generated from it.
pub(crate) const HERO_COMPOSITE: [&str; 2] = ["7affbd5bbaa830f3", "7c649c422f6208e4"];

/// Whether draws are looked at for the colour without the interface:
/// frame generation is on (`crate::dlssfg`), and the capture has not been
/// switched off with `LARP_FG_HUDLESS=0` (the escape hatch if the composite
/// detection ever misbehaves on a machine: frame generation then works
/// exactly as it did before this capture existed).
#[inline]
pub(crate) fn wanted() -> bool {
    static OFF: AtomicBool = AtomicBool::new(false);
    static CHECKED: AtomicBool = AtomicBool::new(false);
    if !CHECKED.load(Ordering::Relaxed) {
        let off = std::env::var("LARP_FG_HUDLESS")
            .is_ok_and(|v| matches!(v.trim(), "0" | "off" | "false" | "no"));
        OFF.store(off, Ordering::Relaxed);
        CHECKED.store(true, Ordering::Relaxed);
        if off {
            tracing::info!("hudless: LARP_FG_HUDLESS=0, interface capture off");
        }
    }
    !OFF.load(Ordering::Relaxed) && crate::dlssfg::generated_each() != 0
}

/// The host textures of the last presents (their addresses): the textures
/// the title presents (it has two, in turn).
static SHOWN: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
static SHOWN_NEXT: AtomicU32 = AtomicU32::new(0);

/// A copy of a presented texture taken in front of the interface composite.
struct Copied {
    id: u64,
    /// The host texture copied (its address).
    target: usize,
    copy: Option<HudlessCopy>,
}

/// The copies recorded in lists not submitted yet, and those submitted and
/// not presented yet, in submission order.
static HUD_PENDING: Mutex<Vec<Copied>> = Mutex::new(Vec::new());
static HUD_SUBMITTED: Mutex<Vec<Copied>> = Mutex::new(Vec::new());
static HUD_NEXT_ID: AtomicU64 = AtomicU64::new(0);

const HUD_RING: usize = 6;
#[derive(Clone)]
pub(crate) struct HudlessCopy {
    pub(crate) texture: ID3D12Resource,
    _lease: Arc<()>,
}
struct HudlessSlot {
    texture: ID3D12Resource,
    submitted_fence: u64,
    lease: Arc<()>,
}
struct HudlessTextures {
    size: [u32; 2],
    format: i32,
    slots: Vec<HudlessSlot>,
}
static HUD_TEXTURES: Mutex<Option<HudlessTextures>> = Mutex::new(None);
// A scissor is published only when the list that recorded it is submitted.
// Unsubmitted or reset recordings must not affect a later present.
static BAR_PENDING: Mutex<Vec<(u64, usize, RECT)>> = Mutex::new(Vec::new());
static BAR_ANY:AtomicBool=AtomicBool::new(false);
static BARS: Mutex<Vec<(usize, RECT)>> = Mutex::new(Vec::new());

fn slot_available(finished:u64, submitted:u64, leases:usize)->bool{
    finished>=submitted&&leases==1
}
// Since the last line about it (every ten seconds): copies recorded,
// presents tagged with one, presents with frame generation on that had
// none, composite draws, those after a copy in their list, draws of other
// pipelines into a presented texture, copies with no free texture.
static HUD_COUNTS: [AtomicU64; 7] = [const { AtomicU64::new(0) }; 7];
const HUD_COPIES: usize = 0;
const HUD_TAGGED: usize = 1;
const HUD_MISSING: usize = 2;
const HUD_COMPOSITES: usize = 3;
const HUD_AGAIN: usize = 4;
const HUD_OTHERS: usize = 5;
const HUD_BUSY: usize = 6;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Before a draw of `pipeline` into `target` alone (no depth), with frame
/// generation: if `target` is a texture the title presents and the draw is
/// the title's interface composite ([`INTERFACE_COMPOSITE`]; `triangle`:
/// one triangle, one instance), the target as it is now, the frame
/// without the interface, is copied into a texture of ours, recorded into
/// `list` in front of the draw; the present after the list's submission
/// takes it as the colour without the interface. One copy a list. Other
/// pipelines that draw into a presented texture are named in the log once
/// each with their shader hashes: the interface is in the copy if one of
/// them draws it before the composite, and the hashes say whether the
/// composite's are [`INTERFACE_COMPOSITE`]'s.
pub(crate) fn before_target_draw(list: &HostList, target: This, pipeline: &HostPipeline, triangle: bool, scissors:&[RECT]) {
    let Some(texture) = crate::resource::host_resource(target) else { return };
    let shown = texture.as_raw() as usize;
    if !SHOWN.iter().any(|s| s.load(Ordering::Relaxed) == shown) {
        return;
    }
    if HERO_COMPOSITE.iter().all(|hash| pipeline.stages.iter().any(|s| s.shader.hash == *hash)){
        record_scissors(list.id(),shown,scissors);
    }
    let composite =
        triangle && INTERFACE_COMPOSITE.iter().all(|hash| pipeline.stages.iter().any(|s| s.shader.hash == *hash));
    if !composite {
        HUD_COUNTS[HUD_OTHERS].fetch_add(1, Ordering::Relaxed);
        static SEEN: Mutex<Vec<usize>> = Mutex::new(Vec::new());
        let key = std::ptr::from_ref(pipeline) as usize;
        let mut seen = lock(&SEEN);
        if !seen.contains(&key) && seen.len() < 24 {
            seen.push(key);
            let hashes: Vec<&str> = pipeline.stages.iter().map(|s| s.shader.hash.as_str()).collect();
            tracing::info!(
                pipeline = %pipeline.name,
                state = %pipeline.state,
                triangle,
                hashes = ?hashes,
                after_the_copy_in_its_list = list.hudless() != 0,
                "frame generation: this pipeline draws into the texture the title presents (the scene's \
                 composite does; an interface drawn here before the interface composite would be in the \
                 colour without the interface)"
            );
        }
        return;
    }
    HUD_COUNTS[HUD_COMPOSITES].fetch_add(1, Ordering::Relaxed);
    if list.hudless() != 0 {
        HUD_COUNTS[HUD_AGAIN].fetch_add(1, Ordering::Relaxed);
        return;
    }
    let id = HUD_NEXT_ID.fetch_add(1, Ordering::Relaxed) + 1;
    let miss=||record_capture(list, id, shown, None);
    // The target's host copy and the layout it is in at this point of the
    // list's recording: the copy's barriers bracket from and back to it.
    let Some(host_texture) = crate::resource::host_copy(target) else { miss();return };
    let Some(layout) = list.layout_now(&host_texture) else {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "frame generation: the presented texture has more than one subresource; no colour without \
                 the interface is copied for it (said once)"
            );
        }
        miss();
        return;
    };
    let Some(copy) = hudless_texture(texture, id) else { miss();return };
    // To a layout that holds the copy's read, the copy, back to the layout
    // the draw's own preparation finds it in.
    let [to, back] = crate::barriers::around(texture, crate::barriers::WHOLE, layout, crate::barriers::ACCESS_COPY_SOURCE);
    crate::barriers::record_textures(&list.list, std::slice::from_ref(&to));
    // SAFETY: an open list; the source is in a copy-source layout in it,
    // ours is a copy's destination; same size, one level, formats of one
    // family.
    unsafe { list.list.CopyResource(&copy.texture, texture) };
    crate::barriers::record_textures(&list.list, std::slice::from_ref(&back));
    list.keep(&copy.texture);
    list.hold(Box::new(copy.clone()));
    // The host copy outlives the title's release of its resource until the
    // list has run.
    list.hold(Box::new(host_texture));
    record_capture(list,id,shown,Some(copy));
    HUD_COUNTS[HUD_COPIES].fetch_add(1, Ordering::Relaxed);
    static ONCE: AtomicBool = AtomicBool::new(false);
    if !ONCE.swap(true, Ordering::Relaxed) {
        // SAFETY: a live texture.
        let desc = unsafe { texture.GetDesc() };
        tracing::info!(
            width = desc.Width,
            height = desc.Height,
            format = desc.Format.0,
            pipeline = %pipeline.name,
            state = %pipeline.state,
            "frame generation: the colour without the interface is copied in front of the title's \
             interface composite (first time)"
        );
    }
}

fn record_capture(list:&HostList,id:u64,shown:usize,copy:Option<HudlessCopy>){
    let mut pending=lock(&HUD_PENDING);
    pending.retain(|c|id.saturating_sub(c.id)<16);
    pending.push(Copied{id,target:shown,copy});
    drop(pending);
    list.mark_hudless(id);
}
/// A ring slot is reserved under HUD_TEXTURES by cloning its lease before
/// releasing the lock. A cancelled list, copy submission, or FG reader
/// cannot let another recorder overwrite the resource prematurely.
fn hudless_texture(target:&ID3D12Resource,id:u64)->Option<HudlessCopy>{
    let desc=unsafe{target.GetDesc()};
    let plain=desc.Dimension==D3D12_RESOURCE_DIMENSION_TEXTURE2D
        &&desc.DepthOrArraySize==1&&desc.MipLevels==1&&desc.SampleDesc.Count==1;
    let format=crate::host::swap_format(desc.Format).filter(|_|plain)?;
    let size=[u32::try_from(desc.Width).ok()?,desc.Height];
    let mut ring=lock(&HUD_TEXTURES);
    if ring.as_ref().is_none_or(|t|t.size!=size||t.format!=format.0){
        *ring=Some(HudlessTextures{size,format:format.0,slots:Vec::new()});
    }
    let slots=&mut ring.as_mut()?.slots;
    let finished=crate::host::finished();
    for i in 0..slots.len(){
        let pick=(id as usize+i)%slots.len();
        let slot=&slots[pick];
        if slot_available(finished,slot.submitted_fence,Arc::strong_count(&slot.lease)){
            return Some(HudlessCopy{texture:slot.texture.clone(),_lease:slot.lease.clone()});
        }
    }
    if slots.len()>=HUD_RING{
        HUD_COUNTS[HUD_BUSY].fetch_add(1,Ordering::Relaxed);
        return None
    }
    let mut ours=desc;
    ours.Format=format;
    ours.Flags=D3D12_RESOURCE_FLAG_NONE;
    ours.Alignment=0;
    let texture=crate::dlssfg::texture(&ours,D3D12_RESOURCE_STATE_COPY_DEST)?;
    let lease=Arc::new(());
    slots.push(HudlessSlot{texture:texture.clone(),submitted_fence:0,lease:lease.clone()});
    Some(HudlessCopy{texture,_lease:lease})
}
pub(crate) fn discard(id:u64,list_id:u64){
    if id!=0{lock(&HUD_PENDING).retain(|c|c.id!=id);}
    if BAR_ANY.load(Ordering::Acquire){
        let mut p=lock(&BAR_PENDING);
        p.retain(|(l,_,_)|*l!=list_id);
        BAR_ANY.store(!p.is_empty(),Ordering::Release);
    }
}
pub(crate) fn submitted(id:u64,list_id:u64,fence:u64){
    let scissors=if BAR_ANY.load(Ordering::Acquire){
        let mut pending=lock(&BAR_PENDING);
        let mut selected=Vec::new();
        pending.retain(|(l,t,r)|{
            if *l==list_id{selected.push((*t,*r));false}else{true}
        });
        BAR_ANY.store(!pending.is_empty(),Ordering::Release);
        selected
    }else{Vec::new()};
    if !scissors.is_empty(){
        let mut bars=lock(&BARS);
        for x in scissors{if !bars.contains(&x){bars.push(x);}}
        if bars.len()>128{let n=bars.len()-128;bars.drain(..n);}
    }
    if id==0{return}
    let copied={
        let mut pending=lock(&HUD_PENDING);
        pending.iter().position(|c|c.id==id).map(|i|pending.swap_remove(i))
    };
    if let Some(copied)=copied{
        // The moved copy holds its lease through both operations. Update
        // the actual host submission number, not an earlier sampled fence.
        if let Some(copy)=&copied.copy
            && let Some(ring)=lock(&HUD_TEXTURES).as_mut(){
            for slot in &mut ring.slots{
                if Arc::ptr_eq(&slot.lease,&copy._lease){
                    slot.submitted_fence=slot.submitted_fence.max(fence);
                    break
                }
            }
        }
        let mut submitted=lock(&HUD_SUBMITTED);
        if submitted.len()>=8{submitted.remove(0);}
        submitted.push(copied);
    }
}
fn record_scissors(list:u64,shown:usize,scissors:&[RECT]){
    let mut pending=lock(&BAR_PENDING);
    for &sc in scissors{
        if sc.left>=sc.right||sc.top>=sc.bottom{continue}
        let entry=(list,shown,sc);
        if !pending.contains(&entry){pending.push(entry);}
    }
    if pending.len()>256{let n=pending.len()-256;pending.drain(..n);}
    BAR_ANY.store(!pending.is_empty(),Ordering::Release);
}
pub(crate) fn take_bars(shown:&ID3D12Resource,size:[u32;2])->Vec<RECT>{
    let addr=shown.as_raw() as usize;
    let scissors={
        let mut bars=lock(&BARS);
        let mut found=Vec::new();
        bars.retain(|(t,r)|{if *t==addr{found.push(*r);false}else{true}});
        found
    };
    if scissors.is_empty(){return Vec::new()}
    let result=complement(&scissors,size);
    if !result.is_empty(){
        static SAID:AtomicBool=AtomicBool::new(false);
        if !SAID.swap(true,Ordering::Relaxed){
            tracing::info!(?size,?scissors,?result,"VI FG: preserving native pixels outside the active scene rectangle");
        }
    }
    result
}
pub(crate) fn reset(){
    for s in &SHOWN{s.store(0,Ordering::Relaxed);}
    lock(&HUD_PENDING).clear();
    lock(&HUD_SUBMITTED).clear();
    {let mut pending=lock(&BAR_PENDING);pending.clear();BAR_ANY.store(false,Ordering::Release);}
    lock(&BARS).clear();
    *lock(&HUD_TEXTURES)=None;
}
/// At a present of host texture `shown`: it is one the title presents
/// ([`SHOWN`]), and the first copy of it submitted since its last present,
/// if any, is the frame's colour without the interface. Called for every
/// present, frame generation or not: a copy is never left for a later
/// frame's present to take.
pub(crate) fn presented(shown: &ID3D12Resource) -> (bool,Option<HudlessCopy>) {
    let shown_addr = shown.as_raw() as usize;
    if !SHOWN.iter().any(|s| s.load(Ordering::Relaxed) == shown_addr) {
        SHOWN[SHOWN_NEXT.fetch_add(1, Ordering::Relaxed) as usize % SHOWN.len()].store(shown_addr, Ordering::Relaxed);
    }
    let mut submitted = lock(&HUD_SUBMITTED);
    let first = submitted.iter().position(|c| c.target == shown_addr).map(|i| submitted.remove(i));
    submitted.retain(|c| c.target != shown_addr);
    if first.as_ref().is_some_and(|c|c.copy.is_some()) {
        HUD_COUNTS[HUD_TAGGED].fetch_add(1, Ordering::Relaxed);
    } else if wanted() {
        HUD_COUNTS[HUD_MISSING].fetch_add(1, Ordering::Relaxed);
    }
    // Every ten seconds: where the copies stand.
    static REPORT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    let mut report = lock(&REPORT);
    let now = std::time::Instant::now();
    if report.is_none_or(|last| now.duration_since(last) >= std::time::Duration::from_secs(10)) {
        *report = Some(now);
        drop(report);
        let take = |n: usize| HUD_COUNTS[n].swap(0, Ordering::Relaxed);
        tracing::info!(
            copies = take(HUD_COPIES),
            tagged = take(HUD_TAGGED),
            missing = take(HUD_MISSING),
            composites = take(HUD_COMPOSITES),
            again = take(HUD_AGAIN),
            others = take(HUD_OTHERS),
            busy = take(HUD_BUSY),
            "frame generation: hudless copies, last ten seconds"
        );
    }
    (first.is_some(),first.and_then(|c|c.copy))
}

fn complement(scissors: &[RECT], size: [u32; 2]) -> Vec<RECT> {
    let whole = RECT {
        left: 0,
        top: 0,
        right: size[0] as i32,
        bottom: size[1] as i32,
    };
    let mut free = vec![whole];
    let mut valid=false;
    for sc in scissors {
        let cut = RECT {
            left: sc.left.clamp(whole.left, whole.right),
            top: sc.top.clamp(whole.top, whole.bottom),
            right: sc.right.clamp(whole.left, whole.right),
            bottom: sc.bottom.clamp(whole.top, whole.bottom),
        };
        if cut.left >= cut.right || cut.top >= cut.bottom {
            continue;
        }
        valid=true;
        let mut next: Vec<RECT> = Vec::with_capacity(free.len() + 3);
        for r in free.drain(..) {
            if cut.right <= r.left
                || cut.left >= r.right
                || cut.bottom <= r.top
                || cut.top >= r.bottom
            {
                next.push(r);
                continue;
            }
            let xl = r.left.max(cut.left);
            let xr = r.right.min(cut.right);
            let yt = r.top.max(cut.top);
            let yb = r.bottom.min(cut.bottom);
            if cut.left > r.left {
                next.push(RECT { left: r.left, top: r.top, right: xl, bottom: r.bottom });
            }
            if cut.right < r.right {
                next.push(RECT { left: xr, top: r.top, right: r.right, bottom: r.bottom });
            }
            if yt > r.top {
                next.push(RECT { left: xl, top: r.top, right: xr, bottom: yt });
            }
            if yb < r.bottom {
                next.push(RECT { left: xl, top: yb, right: xr, bottom: r.bottom });
            }
        }
        if next.len() > 256 {
            return Vec::new();
        }
        free = next;
    }
    free.retain(|r| r.left < r.right && r.top < r.bottom);
    if valid{free}else{Vec::new()}
}

#[cfg(test)]
#[test]
fn vi_fg_slot_and_exact_border_coverage(){
    assert!(slot_available(7,7,1));
    assert!(!slot_available(6,7,1));
    assert!(!slot_available(7,7,2));
    let full=RECT{left:0,top:0,right:1920,bottom:1080};
    assert!(complement(&[full],[1920,1080]).is_empty());
    let active=RECT{left:24,top:0,right:1896,bottom:1056};
    let borders=complement(&[active],[1920,1080]);
    assert_eq!(borders.len(),3);
    let area:i64=borders.iter().map(|r|i64::from(r.right-r.left)*i64::from(r.bottom-r.top)).sum();
    assert_eq!(area,1920*1080-1872*1056);
    assert!(borders.iter().all(|r|r.left>=0&&r.top>=0&&r.right<=1920&&r.bottom<=1080
        &&(r.right<=active.left||r.left>=active.right||r.bottom<=active.top||r.top>=active.bottom)));
    assert!(complement(&[RECT{left:-20,top:0,right:-1,bottom:100}],[1920,1080]).is_empty());
}
