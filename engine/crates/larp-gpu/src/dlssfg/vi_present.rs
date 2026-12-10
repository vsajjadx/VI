// SPDX-License-Identifier: GPL-2.0-or-later
//! The original VI color-only FSR presentation path and pacing.

use super::*;

static VI_FG_TITLE:AtomicU64=AtomicU64::new(0);
static VI_FG_EXTRA_PRESENT:AtomicU64=AtomicU64::new(0);
static VI_FG_SIGNATURE_READ:AtomicU64=AtomicU64::new(0);
static VI_FG_SIGNATURE_LATE:AtomicU64=AtomicU64::new(0);
static VI_FG_CUT:AtomicU64=AtomicU64::new(0);
static VI_FG_RESET:AtomicU64=AtomicU64::new(0);
static VI_FG_FAILED:AtomicU64=AtomicU64::new(0);
static VI_FG_PACED_REAL:AtomicU64=AtomicU64::new(0);
static VI_FG_LATE_REAL:AtomicU64=AtomicU64::new(0);
static VI_FG_MAX_PACER_LATE_US:AtomicU64=AtomicU64::new(0);
fn vi_fg_report(){
    static LAST:Mutex<Option<Instant>>=Mutex::new(None);
    let mut last=held(&LAST);
    let now=Instant::now();
    let Some(at)=*last else{*last=Some(now);return;};
    let elapsed=now.duration_since(at);
    if elapsed<Duration::from_secs(5){return;}
    *last=Some(now);
    let n=|v:&AtomicU64|v.swap(0,Relaxed);
    tracing::info!(seconds=elapsed.as_secs_f32(),title=n(&VI_FG_TITLE),
        extra_present_ok=n(&VI_FG_EXTRA_PRESENT),signatures_read=n(&VI_FG_SIGNATURE_READ),
        signatures_not_ready=n(&VI_FG_SIGNATURE_LATE),scene_cuts=n(&VI_FG_CUT),
        resets=n(&VI_FG_RESET),failed=n(&VI_FG_FAILED),
        paced_real=n(&VI_FG_PACED_REAL),late_real=n(&VI_FG_LATE_REAL),
        max_pacer_late_us=n(&VI_FG_MAX_PACER_LATE_US),
        "Vi Fg X2: actual submission/presentation counts (cut fallback may repeat real color)");
}
fn vi_fg_reset_needed(discontinuous:bool,has_feature:bool,frame_ms:f32,previous_cut:bool)->bool{
    discontinuous||!has_feature||!crate::vi_fg::interval_valid(frame_ms)||previous_cut
}
#[cfg(test)]
#[test]
fn vi_fg_late_signature_does_not_reset_consecutive_history(){
    for _ in 0..10000{
        assert!(!vi_fg_reset_needed(false,true,46.3,false));
        assert!(!vi_fg_reset_needed(false,true,52.3,false));
    }
    assert!(vi_fg_reset_needed(false,true,46.3,true));
    assert!(vi_fg_reset_needed(true,true,46.3,false));
    assert!(vi_fg_reset_needed(false,false,46.3,false));
    assert!(vi_fg_reset_needed(false,true,100.0,false));
    assert!(vi_fg_reset_needed(false,true,f32::NAN,false));
}

/// Absolute submission deadline for the original picture in a 2x pair.
fn vi_fg_midpoint_due(first:Instant,interval:Duration)->Instant{
    first+interval/2
}

#[cfg(test)]
#[test]
fn vi_fg_midpoint_is_not_shifted_by_busy_graphics_fence(){
    let t=Instant::now();
    for native_ms in [8,16,24,33,40,50,60,62,80,120,160]{
        let interval=Duration::from_millis(native_ms);
        let due=vi_fg_midpoint_due(t,interval);
        assert_eq!(due-t,interval/2);
        assert_eq!((t+interval)-due,interval/2);
        assert!(due<t+interval);
    }
    let busy=Duration::from_millis(62);
    let old_due=t+busy/2+busy/2;
    assert_eq!(old_due-t,Duration::from_millis(62));
    assert_eq!(vi_fg_midpoint_due(t,busy)-t,Duration::from_millis(31));
}

/// Independent shadPS4 FSR presentation. This is the only FSR path;
/// the title camera/motion/depth dispatch and legacy FSR generation cannot
/// enter it. All GPU references live until their submission fence.
pub(super) fn present(
    p:&mut Presenting,host:&Host,shown:&crate::resource::HostTexture,over:&[Over],
    size:[u32;2],format:DXGI_FORMAT,
)->bool{
    let generator=Generator::Fsr;
    let failed=&FAILED[generator.index()];
    VI_FG_TITLE.fetch_add(1,Relaxed);
    vi_fg_report();
    if size.contains(&0) {
        p.anew=true;
        return false;
    }
    let wanted = (size[0], size[1], format.0);
    if p.refused==Some(wanted){p.anew=true;return false;}
    let Some(pictures)=p.pictures_for(size,format,1,over)else{
        p.anew=true;return false;
    };
    let mut feature=p.feature.clone().filter(|f|f.made_for==wanted);
    let frame_ms=p.step.as_secs_f32()*1000.0;
    // GPU output already rejects every scene cut. A completed previous
    // signature may additionally reset history. A late signature is not
    // a history discontinuity, so it must not suppress all subsequent FG.
    let mut previous_cut=false;
    if let Some((sent,old))=p.vi_fg_signature.take() {
        let finished=unsafe {p.fence.GetCompletedValue()};
        if feature.as_ref().is_some_and(|new|Arc::ptr_eq(new,&old)) {
            if finished!=u64::MAX && finished>=sent {
                match old.context.scene_cut() {
                        Some(cut)=>{
                            VI_FG_SIGNATURE_READ.fetch_add(1,Relaxed);
                            if cut {VI_FG_CUT.fetch_add(1,Relaxed);previous_cut=true;}
                        }
                        None=>{VI_FG_SIGNATURE_LATE.fetch_add(1,Relaxed);}
                }
            } else {
                VI_FG_SIGNATURE_LATE.fetch_add(1,Relaxed);
            }
        }
    }
    let reset=vi_fg_reset_needed(p.anew,feature.is_some(),frame_ms,previous_cut);
    let mut made=None;
    let mut failure=None;
    let swap_chain=p.swap_chain.as_raw();
    let ran=p.run(host,|list|{
        if feature.is_none(){
            made=Some(make_feature(wanted).map(Arc::new));
            feature=made.clone().flatten();
        }
        unsafe{
            let(mut read,mut unread)=crate::barriers::bracket(shown,crate::barriers::ACCESS_COPY_SOURCE);
            for plane in over{
                let(a,b)=crate::barriers::bracket(plane.0,crate::barriers::ACCESS_COPY_SOURCE);
                read.extend(a);unread.extend(b);
            }
            crate::barriers::record_textures(list,&read);
            list.ResourceBarrier(&[transition(&pictures.kept,PICTURE_REST,D3D12_RESOURCE_STATE_COPY_DEST)]);
            list.CopyResource(&pictures.kept,&shown.texture);
            for((ours,_),plane)in pictures.over.iter().zip(over){
                list.ResourceBarrier(&[transition(ours,OVER_REST,D3D12_RESOURCE_STATE_COPY_DEST)]);
                list.CopyResource(ours,&plane.0.texture);
                list.ResourceBarrier(&[transition(ours,D3D12_RESOURCE_STATE_COPY_DEST,OVER_REST)]);
            }
            crate::barriers::record_textures(list,&unread);
            list.ResourceBarrier(&[transition(&pictures.kept,D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            if let Some(Feature{context,..})=feature.as_deref(){
                let output=&pictures.generated[0];
                list.ResourceBarrier(&[transition(output,PICTURE_REST,D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
                failure=context.generate(list,&pictures.kept,output,swap_chain,frame_ms,reset).err();
                list.ResourceBarrier(&[transition(output,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,PICTURE_REST)]);
            }
            list.ResourceBarrier(&[transition(&pictures.kept,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,PICTURE_REST)]);
        }
    });
    p.retire(Box::new((pictures, feature.clone())));
    match made{
        Some(Some(new))=>{if let Some(old)=p.feature.replace(new){p.retire(Box::new(old));}}
        Some(None)=>p.refused=Some(wanted),
        None=>{}
    }
    if !ran{
        VI_FG_FAILED.fetch_add(1,Relaxed);
        p.anew=true;
        return false;
    }
    if feature.is_none()||failure.is_some(){
        VI_FG_FAILED.fetch_add(1,Relaxed);
        failed.fetch_add(1,Relaxed);
        p.failures+=1;
        if let Some(why)=failure{
            static SAID:AtomicBool=AtomicBool::new(false);
            if !SAID.swap(true,Relaxed){tracing::warn!("Vi Fg X2: {why}; real frames only");}
        }
        if p.failures>=FAILURES_TO_GIVE_UP{give_up(generator,format_args!("standalone generation failed repeatedly"));}
        p.anew=true;
        p.show(host,Shown::Kept);
        return true;
    }
    if let Some(Feature{context,..})=feature.as_deref(){
        context.mark_inputs_submitted();
    }
    p.failures = 0;
    p.anew = false;
    RESETS.fetch_add(u64::from(reset),Relaxed);
    // Source's first/reset frame and interval guard: record history but
    // do not display a generated copy of the real frame.
    if reset{
        VI_FG_RESET.fetch_add(1,Relaxed);
        p.show(host,Shown::Kept);
        return true;
    }
    // Generation and Show both use the same direct queue (Host::run_own),
    // and both command lists transition their resources in queue order.
    // Do not wait on the CPU for this generation's readback. A scene-cut
    // output is already safely replaced by real color on the GPU.
    p.vi_fg_signature=Some((p.sent,feature.expect("recorded Vi FG feature")));
    let first=Instant::now();
    if p.show(host, Shown::Generated(0)) {
        GENERATED[generator.index()].fetch_add(1,Relaxed);
        VI_FG_EXTRA_PRESENT.fetch_add(1,Relaxed);
        // GPU ordering guarantees validity, not a CPU completion deadline.
        // On a saturated card anchoring this pair on its own fence adds up
        // to half a title interval to Kept. It then lands immediately
        // before the next generated present (observed by DXGI ETW:
        // 0.5/60 ms alternating at 16 fps). Use one midpoint, not midpoint
        // PLUS fence delay. Never move the title's tick or force a sleep.
        p.waiting.push_back((vi_fg_midpoint_due(first,p.interval),Shown::Kept));
        WAITING.notify_one();
    }else{
        VI_FG_FAILED.fetch_add(1,Relaxed);
        p.show(host,Shown::Kept);
    }
    true
}

pub(super) fn real_present_due(due: Instant, late: bool) {
    if late {
        VI_FG_LATE_REAL.fetch_add(1, Relaxed);
    } else {
        VI_FG_PACED_REAL.fetch_add(1, Relaxed);
    }
    let delay = u64::try_from(due.elapsed().as_micros()).unwrap_or(u64::MAX);
    VI_FG_MAX_PACER_LATE_US.fetch_max(delay, Relaxed);
}
