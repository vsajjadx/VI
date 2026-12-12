// SPDX-License-Identifier: GPL-2.0-or-later
//! Local screen-space interpolation, HUD composition and presentation pacing.

use super::*;

static VI_FG_TITLE:AtomicU64=AtomicU64::new(0);
static VI_FG_EXTRA_PRESENT:AtomicU64=AtomicU64::new(0);
static VI_FG_SIGNATURE_READ:AtomicU64=AtomicU64::new(0);
static VI_FG_SIGNATURE_LATE:AtomicU64=AtomicU64::new(0);
static VI_FG_CUT:AtomicU64=AtomicU64::new(0);
static VI_FG_RESET:AtomicU64=AtomicU64::new(0);
static VI_FSR_STEADY: AtomicU64 = AtomicU64::new(0);
static VI_FG_FAILED:AtomicU64=AtomicU64::new(0);
static VI_FG_PACED_REAL:AtomicU64=AtomicU64::new(0);
static VI_FG_LATE_REAL:AtomicU64=AtomicU64::new(0);
static VI_FG_MAX_PACER_LATE_US:AtomicU64=AtomicU64::new(0);
static VI_FG_LATE_INTERPOLATION:AtomicU64=AtomicU64::new(0);
fn vi_fg_report(generator: Generator){
    static LAST:Mutex<Option<Instant>>=Mutex::new(None);
    let mut last=held(&LAST);
    let now=Instant::now();
    let Some(at)=*last else{*last=Some(now);return;};
    let elapsed=now.duration_since(at);
    if elapsed<Duration::from_secs(5){return;}
    *last=Some(now);
    let n=|v:&AtomicU64|v.swap(0,Relaxed);
    tracing::info!(backend=generator.name(),seconds=elapsed.as_secs_f32(),title=n(&VI_FG_TITLE),
        extra_present_ok=n(&VI_FG_EXTRA_PRESENT),signatures_read=n(&VI_FG_SIGNATURE_READ),
        signatures_not_ready=n(&VI_FG_SIGNATURE_LATE),scene_cuts=n(&VI_FG_CUT),
        resets=n(&VI_FG_RESET),failed=n(&VI_FG_FAILED),steady_native_pairs=n(&VI_FSR_STEADY),
        paced_real=n(&VI_FG_PACED_REAL),late_real=n(&VI_FG_LATE_REAL),
        max_pacer_late_us=n(&VI_FG_MAX_PACER_LATE_US),
        late_interpolation_skipped=n(&VI_FG_LATE_INTERPOLATION),
        "VI local frame generation: recorded presentation counts");
}
fn vi_fg_reset_needed(discontinuous:bool,has_feature:bool,frame_ms:f32,previous_cut:bool)->bool{
    discontinuous||!has_feature||!crate::vi_fg::interval_valid(frame_ms)||previous_cut
}

// Native FSR has the game's motion vectors, depth, camera and reset bit.
// In a sustained heavy scene, 79/81 ms is a regular pair, not a cut.
// The pacer just averaged the prior interval and this step with equal weight.
// A 4 ms deviation from that mean limits the change from the prior estimate
// to 8 ms. Never extend interpolation after a rejected step or a lost input.
fn steady_native_pair(
    native_continuous: bool, history_valid: bool, step_ms: f32, paced_ms: f32,
) -> bool {
    native_continuous && history_valid && step_ms > 80.0 && step_ms <= 90.0
        && (step_ms - paced_ms).abs() <= 4.0
}

#[test]
fn native_fsr_accepts_consistent_low_rates_only() {
    for (previous, step) in [(79u64, 81u64), (82, 85), (84, 90), (73, 81)] {
        let mut interval = Duration::from_millis(previous);
        assert!(update_pacing_interval(&mut interval, &mut None, Duration::from_millis(step)));
        let paced = interval.as_micros() as f32 / 1000.0;
        assert!(steady_native_pair(true, true, step as f32, paced));
    }
    for (ms, paced) in [(80.0, 80.0), (81.0, 76.9), (89.0, 73.0), (90.1, 90.0),
        (100.0, 100.0), (f32::NAN, 85.0), (85.0, f32::INFINITY)] {
        assert!(!steady_native_pair(true, true, ms, paced));
    }
}

#[test]
fn native_pair_never_overrides_resets_or_screen_space_history() {
    for (native, valid) in [(false, true), (true, false), (false, false)] {
        assert!(!steady_native_pair(native, valid, 82.0, 81.0));
    }
    assert!(vi_fg_reset_needed(false, true, 82.0, false));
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

/// Absolute deadline for each slot, anchored to the first generated frame.
fn picture_due(first: Instant, interval: Duration, slot: u32, count: u32) -> Instant {
    first + interval * slot / count
}

#[cfg(test)]
#[test]
fn vi_fg_midpoint_is_not_shifted_by_busy_graphics_fence(){
    let t=Instant::now();
    for native_ms in [8,16,24,33,40,50,60,62,80,120,160]{
        let interval=Duration::from_millis(native_ms);
        let due=picture_due(t,interval,1,2);
        assert_eq!(due-t,interval/2);
        assert_eq!((t+interval)-due,interval/2);
        assert!(due<t+interval);
    }
    let busy=Duration::from_millis(62);
    let old_due=t+busy/2+busy/2;
    assert_eq!(old_due-t,Duration::from_millis(62));
    assert_eq!(picture_due(t,busy,1,2)-t,Duration::from_millis(31));
}

#[cfg(test)]
#[test]
fn picture_deadlines_space_all_multipliers_and_keep_the_real_frame_last() {
    let first = Instant::now();
    for count in [2, 3, 4, 6] {
        let interval = Duration::from_millis(36);
        let mut previous = first;
        for slot in 1..count {
            let at = picture_due(first, interval, slot, count);
            assert_eq!(at - previous, interval / count);
            previous = at;
        }
        assert_eq!(first + interval - previous, interval / count);
    }
}

/// Copy scene color and HUD planes separately. Only the scene reaches motion
/// estimation. All objects named by our lists survive their completion fence.
pub(super) fn present(
    p: &mut Presenting,
    host: &Host,
    shown: &crate::resource::HostTexture,
    over: &[Over],
    size: [u32; 2],
    format: DXGI_FORMAT,
    generator: Generator,
    each: u32,
) -> bool {
    VI_FG_TITLE.fetch_add(1, Relaxed);
    vi_fg_report(generator);
    let wanted = (size[0], size[1], format.0);
    let request = (wanted, each);
    if size.contains(&0) || p.refused == Some(request) {
        p.anew = true;
        return false;
    }
    let Some(pictures) = p.pictures_for(size, format, each as usize, over) else {
        p.refused = Some(request);
        p.anew = true;
        tracing::warn!(backend = generator.name(), multiplier = each + 1, ?size, "no frame generation surfaces");
        return false;
    };
    let is_fsr = generator == Generator::Fsr;
    let use_native = is_fsr && native_fsr_available() && p.native_fsr_refused != Some(wanted);
    let mut inputs = is_fsr.then(|| held(&SUBMITTED).take()).flatten();
    let native = if use_native {
        let Some(input) = inputs.as_ref() else {
            NO_INPUTS.fetch_add(1, Relaxed);
            p.anew = true;
            return false;
        };
        let Some(view) = input.camera.as_ref().and_then(|camera| View::of(camera, input)) else {
            NO_CAMERA.fetch_add(1, Relaxed);
            p.anew = true;
            return false;
        };
        let key = NativeFsrKey {
            render: input.render,
            flags: crate::fsrfg::flags(input.depth_inverted, input.vectors_jittered, input.vectors_at_output, format),
        };
        Some((input, view, key))
    } else {
        None
    };
    let native_key = native.as_ref().map(|(_, _, key)| *key);
    let previous = p.feature.clone().filter(|feature| {
        feature.made_for == wanted && feature.generator == generator
            && match &feature.context {
                LocalContext::NativeFsr(key, _) => native_key == Some(*key),
                _ => native_key.is_none(),
            }
    });
    let frame_ms = p.step.as_secs_f32() * 1000.0;
    let mut previous_cut = false;
    // FSR can report an optional previous signature after its fence. Lemon
    // handles scene cuts in its GPU passes without this readback.
    if let Some((sent, old)) = p.vi_fg_signature.take()
        && previous.as_ref().is_some_and(|new| Arc::ptr_eq(new, &old))
        && let LocalContext::Fsr(context) = &old.context
    {
        let finished = unsafe { p.fence.GetCompletedValue() };
        match if finished != u64::MAX && finished >= sent { context.scene_cut() } else { None } {
            Some(cut) => {
                VI_FG_SIGNATURE_READ.fetch_add(1, Relaxed);
                if cut {
                    VI_FG_CUT.fetch_add(1, Relaxed);
                    previous_cut = true;
                }
            }
            None => { VI_FG_SIGNATURE_LATE.fetch_add(1, Relaxed); }
        }
    }
    let steady = steady_native_pair(
        native.is_some_and(|(input, _, _)| !input.reset),
        previous.is_some() && !p.anew && !previous_cut && p.rejected_step.is_none(),
        frame_ms, p.interval.as_secs_f32() * 1000.0,
    );
    if steady {
        VI_FSR_STEADY.fetch_add(1, Relaxed);
    }
    let reset = native.is_some_and(|(input, _, _)| input.reset)
        || (!steady && vi_fg_reset_needed(p.anew, previous.is_some(), frame_ms, previous_cut));
    let feature = if let Some(previous) = previous {
        previous
    } else {
        let context = match native_key {
            Some(key) => match prepare_native_fsr(&mut p.native_setup, wanted, key) {
                None => {
                    // Show this real frame normally. Its motion vectors must
                    // not be interpolated against a later frame.
                    p.anew = true;
                    p.vi_fg_signature = None;
                    return false;
                }
                Some(Ok(feature)) => Some(feature),
                Some(Err(why)) => {
                    let fallback = crate::vi_fg::supported_format(format) && local_fsr_available();
                    tracing::warn!(%why, fallback, "native FSR context creation failed");
                    if fallback {
                        p.native_fsr_refused = Some(wanted);
                        make_feature(generator, wanted)
                    } else {
                        None
                    }
                }
            },
            None => make_feature(generator, wanted),
        };
        let Some(context) = context else {
            p.refused = Some(request);
            p.anew = true;
            return false;
        };
        let feature = Arc::new(context);
        if let Some(old) = p.feature.replace(feature.clone()) {
            p.retire(Box::new(old));
        }
        feature
    };
    let mut evaluated = Ok(false);
    let mut capture = None;
    let title_frame = p.title_present.frame;
    let swap_chain = p.swap_chain.as_raw();
    let ran = p.run(host, |list| {
        // SAFETY: textures and their retired copies live through this list.
        unsafe {
            let (mut read, mut unread) = crate::barriers::bracket(shown, crate::barriers::ACCESS_COPY_SOURCE);
            for plane in over {
                let (begin, end) = crate::barriers::bracket(plane.0, crate::barriers::ACCESS_COPY_SOURCE);
                read.extend(begin);
                unread.extend(end);
            }
            crate::barriers::record_textures(list, &read);
            list.ResourceBarrier(&[transition(&pictures.kept, PICTURE_REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
            list.CopyResource(&pictures.kept, &shown.texture);
            for ((ours, _), plane) in pictures.over.iter().zip(over) {
                list.ResourceBarrier(&[transition(ours, OVER_REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
                list.CopyResource(ours, &plane.0.texture);
                list.ResourceBarrier(&[transition(ours, D3D12_RESOURCE_STATE_COPY_DEST, OVER_REST)]);
            }
            crate::barriers::record_textures(list, &unread);
            list.ResourceBarrier(&[transition(&pictures.kept, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            // One transition batch in each direction for all generated outputs.
            let mut barriers: smallvec::SmallVec<[_; 6]> = pictures.generated.iter()
                .map(|output| transition(output, PICTURE_REST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS))
                .collect();
            list.ResourceBarrier(&barriers);
            evaluated = match (&feature.context, native.as_ref()) {
                (LocalContext::NativeFsr(_, context), Some((input, view, _))) => {
                    let [right, up, forward, position] = view.axes();
                    let frame = crate::fsrfg::Frame {
                        swap_chain,
                        depth: &input.copies.depth,
                        vectors: &input.copies.vectors,
                        picture: &pictures.kept,
                        output: &pictures.generated[0],
                        size,
                        format,
                        render: input.render,
                        jitter: input.jitter,
                        vectors_scale: input.vectors_scale,
                        planes: input.planes,
                        fov: input.fov,
                        frame_ms,
                        reset,
                        meters: 0.0,
                        luminance: None,
                        position,
                        up,
                        right,
                        forward,
                    };
                    context.generate(list, &frame).map(|_| !reset)
                }
                (LocalContext::NativeFsr(..), None) => Err("native FSR inputs were lost before evaluation".to_owned()),
                (LocalContext::Fsr(context), _) => context.generate(list, &pictures.kept, &pictures.generated[0], swap_chain, frame_ms, reset)
                    .map(|_| !reset).map_err(|why| why.to_string()),
                (LocalContext::Lemon(context), _) => held(context)
                    .generate_many_with_capture(list, &pictures.kept, &pictures.generated, frame_ms, reset, title_frame)
                    .map(|(generated, batch)| {
                        capture = batch;
                        generated
                    }),
            };
            barriers.clear();
            barriers.extend(pictures.generated.iter().map(|output| {
                transition(output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, PICTURE_REST)
            }));
            barriers.push(transition(&pictures.kept, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, PICTURE_REST));
            list.ResourceBarrier(&barriers);
        }
    });
    p.retire(Box::new((pictures, feature.clone(), inputs.take().map(|input| input.copies))));
    if !ran {
        p.anew = true;
        VI_FG_FAILED.fetch_add(1, Relaxed);
        return false;
    }
    if let Some(capture) = capture {
        let capture = Arc::new(capture);
        p.retire(Box::new(capture.clone()));
        write_lemon_capture(p.fence.clone(), p.sent, capture);
    }
    let generated = match evaluated {
        Ok(generated) => generated,
        Err(why) => {
            VI_FG_FAILED.fetch_add(1, Relaxed);
            FAILED[generator.index()].fetch_add(1, Relaxed);
            if p.failures == 0 {
                tracing::warn!(backend = generator.name(), %why, "interpolation failed; presenting real frames");
            }
            p.failures += 1;
            if p.failures >= FAILURES_TO_GIVE_UP {
                if matches!(&feature.context, LocalContext::NativeFsr(..))
                    && crate::vi_fg::supported_format(format) && local_fsr_available()
                {
                    p.native_fsr_refused = Some(wanted);
                    p.failures = 0;
                    tracing::warn!("native FSR failed repeatedly; falling back to VI's local FSR path");
                } else {
                    give_up(generator, format_args!("frame interpolation failed repeatedly"));
                }
            }
            p.anew = true;
            return p.show(host, Shown::Kept) == ShowOutcome::Shown;
        }
    };
    if let LocalContext::Fsr(context) = &feature.context {
        context.mark_inputs_submitted();
    }
    p.failures = 0;
    p.anew = false;
    if !generated {
        RESETS.fetch_add(u64::from(reset), Relaxed);
        VI_FG_RESET.fetch_add(u64::from(reset), Relaxed);
        return p.show(host, Shown::Kept) == ShowOutcome::Shown;
    }
    if matches!(&feature.context, LocalContext::Fsr(_)) {
        p.vi_fg_signature = Some((p.sent, feature));
    }
    // All generated pictures and the final real picture use the same direct
    // queue. Keep deadlines independent of GPU fence delays and title ticks.
    let first = Instant::now();
    let outcome = p.show(host, Shown::Generated(0));
    if outcome == ShowOutcome::Failed {
        VI_FG_FAILED.fetch_add(1, Relaxed);
        p.anew = true;
        return p.show(host, Shown::Kept) == ShowOutcome::Shown;
    }
    if outcome == ShowOutcome::Skipped && each == 1 {
        return p.show(host, Shown::Kept) == ShowOutcome::Shown;
    }
    // A busy compositor loses only its optional slot. History stays valid
    // and later slots keep their original deadlines.
    for slot in 1..=each {
        let shown = if slot == each { Shown::Kept } else { Shown::Generated(slot as usize) };
        p.waiting.push_back((picture_due(first, p.interval, slot, each + 1), shown));
    }
    WAITING.notify_one();
    true
}

/// A diagnostic capture does its CPU work off the present thread, once
/// the GPU has finished the exact submission that owns its readback.
fn write_lemon_capture(fence: ID3D12Fence, value: u64, capture: Arc<crate::lemon_fg::CaptureBatch>) {
    if let Err(error) = std::thread::Builder::new().name("lemon-capture".into()).spawn(move || {
        let until = Instant::now() + Duration::from_secs(5);
        loop {
            // SAFETY: this worker owns a reference to the submission fence.
            let finished = unsafe { fence.GetCompletedValue() };
            if finished == u64::MAX || Instant::now() >= until {
                tracing::warn!("Lemon capture did not finish on the GPU");
                return;
            }
            if finished >= value {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        if let Err(error) = capture.save() {
            tracing::warn!(%error, "Lemon capture could not write the frame pair");
        }
    }) {
        tracing::warn!(%error, "Lemon capture could not start its writer");
    }
}

pub(super) fn generated_presented() {
    VI_FG_EXTRA_PRESENT.fetch_add(1, Relaxed);
    crate::overlay::perf::generated_presented();
}

pub(super) fn late_interpolation_skipped() {
    VI_FG_LATE_INTERPOLATION.fetch_add(1, Relaxed);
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
