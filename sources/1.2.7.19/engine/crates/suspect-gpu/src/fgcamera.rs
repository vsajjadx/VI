// SPDX-License-Identifier: GPL-3.0-or-later
//! Whether the camera frame generation is given is the one the frame was drawn with (`SUSPECT_FG_CAMERA_CHECK=1`).
//!
//! The title's motion vectors say where each place of the picture was in the frame before. What stands still in the world
//! moves by the camera alone, so the depth and the right two cameras say the same. Once in [`EVERY`] frames the title's
//! depth and vectors are read back, and at places over the whole picture the move by each camera is held against the
//! title's: the log has the middle and the ninth tenth of the differences, in pixels before the upscaler. Cars, people and
//! foliage move by themselves and are few, so the middle says how good the camera is.
//!
//! It works with any generator, and so also says on a card without NVIDIA's what that one would get.
//!
//! The same line counts whether a present takes the inputs of its own frame (`Pairs`). The layer keeps one frame's inputs,
//! from the submission of the list they were copied on to the next present that takes some, so a frame submitted before the
//! present of the one before would lend that one its depth and vectors, and each present after it could stay one off.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_R16G16_FLOAT;

use crate::dlssfg::View;
use crate::host::{HostList, transition};

const EVERY: u64 = 45;
/// Places looked at across and down.
const PLACES: [u32; 2] = [48, 27];

/// The cameras of a frame: the title's record and the card's own constants.
#[derive(Clone, Copy, Default)]
pub(crate) struct Views {
    pub title: Option<View>,
    pub synced: Option<View>,
}

/// What a frame's vectors mean.
#[derive(Clone, Copy)]
pub(crate) struct Frame {
    pub render: [u32; 2],
    pub vectors_scale: [f32; 2],
    pub jitter: [f32; 2],
    pub vectors_at_output: bool,
    pub reset: bool,
}

pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("SUSPECT_FG_CAMERA_CHECK").is_ok_and(|v| v.trim() == "1"))
}

/// The cameras of the last two dispatches, the later first, and the number of the last.
static EARLIER: Mutex<([Views; 2], u64)> = Mutex::new(([Views { title: None, synced: None }; 2], 0));

/// Called at each of the title's upscaler dispatches, with our copies of its depth and vectors in `state` on `list`.
pub(crate) fn record(list: &HostList, depth: &ID3D12Resource, vectors: &ID3D12Resource, state: D3D12_RESOURCE_STATES, now: Views, frame: Frame) {
    let ([before, before_that], number) = {
        let mut kept = EARLIER.lock().unwrap_or_else(|e| e.into_inner());
        if frame.reset {
            *kept = ([Views::default(); 2], kept.1);
        }
        let was = *kept;
        *kept = ([now, was.0[0]], was.1 + 1);
        was
    };
    if !number.is_multiple_of(EVERY) || before.title.is_none() || before_that.title.is_none() || frame.vectors_at_output {
        return;
    }
    // SAFETY: a live texture.
    if unsafe { vectors.GetDesc().Format } != DXGI_FORMAT_R16G16_FLOAT {
        return;
    }
    let Some(host) = crate::host::host() else { return };
    let read = |texture: &ID3D12Resource| {
        // SAFETY: an open list and a live texture of ours, taken from its state of rest and back to it.
        unsafe {
            list.list.ResourceBarrier(&[transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            let back = crate::capture::read_back(&host.device, &list.list, texture);
            list.list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
            back
        }
    };
    if let (Some(depth), Some(vectors)) = (read(depth), read(vectors)) {
        list.hold(Box::new(Reading { depth, vectors, now, before, before_that, frame, number }));
    }
}

/// Which of the title's frames the inputs a present takes are of, against its own, and what those numbers are worth. A
/// frame's number is the token the layer hands out at the origin event (`crate::frame`); that the title gives the same one
/// back with the frame's submissions and with its present is what its calls look like, not something the layer sees to. So
/// the counts say too how often a token was there and was that of the frame begun last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pairs {
    /// Presents that took inputs of their own frame, of the one after, of the one before, and of another or unknown one.
    same: u64,
    ahead: u64,
    behind: u64,
    other: u64,
    /// Presents that looked for inputs and found none.
    without: u64,
    /// Inputs another submission took the place of before any present had them, and those of them of the same frame.
    replaced: u64,
    replaced_by_same: u64,
    /// Submissions with a dispatch that came with a token, those of them whose token is not the frame begun last, and those
    /// that came with none and are taken to be of that frame.
    told: u64,
    told_other: u64,
    untold: u64,
    /// Presents without a token, and those whose token is not the frame begun last.
    present_untold: u64,
    present_other: u64,
}

impl Pairs {
    const fn new() -> Self {
        Self {
            same: 0,
            ahead: 0,
            behind: 0,
            other: 0,
            without: 0,
            replaced: 0,
            replaced_by_same: 0,
            told: 0,
            told_other: 0,
            untold: 0,
            present_untold: 0,
            present_other: 0,
        }
    }

    /// The frame a submission with `token` is of, `begun` being the one the title began last.
    fn submission(&mut self, token: u64, begun: u64) -> u64 {
        if token == 0 {
            self.untold += 1;
            return begun;
        }
        self.told += 1;
        self.told_other += u64::from(token != begun);
        token
    }

    fn presents(&mut self, token: u64, begun: u64) {
        if token == 0 {
            self.present_untold += 1;
        } else {
            self.present_other += u64::from(token != begun);
        }
    }

    fn replaced(&mut self, unused: u64, by: u64) {
        self.replaced += 1;
        self.replaced_by_same += u64::from(unused == by);
    }

    /// The present of frame `present` takes the inputs of frame `inputs`, or finds none.
    fn taken(&mut self, inputs: Option<u64>, present: u64) {
        let count = match inputs {
            None => &mut self.without,
            Some(0) => &mut self.other,
            Some(_) if present == 0 => &mut self.other,
            Some(of) => match of.wrapping_sub(present).cast_signed() {
                0 => &mut self.same,
                1 => &mut self.ahead,
                -1 => &mut self.behind,
                _ => &mut self.other,
            },
        };
        *count += 1;
    }
}

static PAIRS: Mutex<Pairs> = Mutex::new(Pairs::new());
/// The token of the present being made; 0: it has none.
static PRESENTING: AtomicU64 = AtomicU64::new(0);

fn pairs() -> std::sync::MutexGuard<'static, Pairs> {
    PAIRS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The title submits a list with an upscaler dispatch, with `token` (0: none): the frame it is of; 0 without the check.
pub(crate) fn submission(token: u64) -> u64 {
    if on() { pairs().submission(token, crate::frame::current()) } else { 0 }
}

/// The title begins a present with `token` (0: none).
pub(crate) fn presents(token: u64) {
    if on() {
        PRESENTING.store(token, Relaxed);
        pairs().presents(token, crate::frame::current());
    }
}

/// The inputs of frame `unused`, which no present took, give way to what is submitted for frame `by`.
pub(crate) fn replaced(unused: u64, by: u64) {
    if on() {
        pairs().replaced(unused, by);
    }
}

/// The present being made takes the inputs of frame `inputs`, or finds none.
pub(crate) fn taken(inputs: Option<u64>) {
    if on() {
        pairs().taken(inputs, PRESENTING.load(Relaxed));
    }
}

type Back = (ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT);

/// Held by the list the copies are on, which lets go of it once the card has run them.
struct Reading {
    depth: Back,
    vectors: Back,
    now: Views,
    before: Views,
    before_that: Views,
    frame: Frame,
    number: u64,
}

// SAFETY: D3D12's buffers are free-threaded, and the rest is plain values.
unsafe impl Send for Reading {}

fn texels((buffer, placed): &Back) -> Option<(Vec<[u8; 4]>, usize)> {
    let of = placed.Footprint;
    let (wide, high, row) = (of.Width as usize, of.Height as usize, of.RowPitch as usize);
    if row < wide * 4 {
        return None;
    }
    let mut out = Vec::with_capacity(wide * high);
    // SAFETY: the copy was made for this footprint of four bytes a texel, and the mapping spans its rows.
    unsafe {
        let mut data = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut data)).ok()?;
        for y in 0..high {
            out.extend_from_slice(std::slice::from_raw_parts(data.cast::<u8>().add(placed.Offset as usize + row * y).cast(), wide));
        }
        buffer.Unmap(0, None);
    }
    Some((out, wide))
}

impl Drop for Reading {
    fn drop(&mut self) {
        let (Some((depth, depth_wide)), Some((vectors, vectors_wide))) = (texels(&self.depth), texels(&self.vectors)) else {
            return;
        };
        let [w, h] = self.frame.render;
        let mut places = Vec::new();
        for y in (0..PLACES[1]).map(|y| (2 * y + 1) * h / (2 * PLACES[1])) {
            for x in (0..PLACES[0]).map(|x| (2 * x + 1) * w / (2 * PLACES[0])) {
                let (Some(deep), Some(moved)) =
                    (depth.get(y as usize * depth_wide + x as usize), vectors.get(y as usize * vectors_wide + x as usize))
                else {
                    return;
                };
                let half = |at: usize| crate::primitive::half_to_f32(u16::from_le_bytes([moved[at], moved[at + 1]]));
                places.push(Place { at: [x, y], depth: f32::from_le_bytes(*deep), moved: [half(0), half(2)] });
            }
        }
        let pair = |now: Option<View>, before: Option<View>| now.zip(before).and_then(|(now, before)| differences(&places, &self.frame, &now, &before));
        let still = self.now.title.and_then(|now| differences(&places, &self.frame, &now, &now));
        let title = pair(self.now.title, self.before.title);
        let late = pair(self.before.title, self.before_that.title);
        let synced = pair(self.now.synced, self.before.synced);
        let taken = *pairs();
        static CHECKS: AtomicU64 = AtomicU64::new(0);
        tracing::info!(
            check = CHECKS.fetch_add(1, Relaxed),
            frame = self.number,
            "SUSPECT_FG_CAMERA_CHECK pixels off the title's motion, middle/ninth tenth: still={} real={} real_a_frame_late={} synced={}; lists of ours sent beside compute work {}, that waited for the picture {}; since the start, presents with the inputs of the same frame {}, one ahead {}, one behind {}, other {}, without inputs {}, inputs replaced before use {} (by the same frame's {}); submissions with a frame token {} (not the frame begun last {}), without {}; presents without a frame token {}, not the frame begun last {}",
            said(still),
            said(title),
            said(late),
            said(synced),
            crate::host::OWN_BEHIND[0].load(Relaxed),
            crate::host::OWN_BEHIND[1].load(Relaxed),
            taken.same,
            taken.ahead,
            taken.behind,
            taken.other,
            taken.without,
            taken.replaced,
            taken.replaced_by_same,
            taken.told,
            taken.told_other,
            taken.untold,
            taken.present_untold,
            taken.present_other,
        );
    }
}

fn said(of: Option<[f32; 2]>) -> String {
    of.map_or_else(|| "none".to_owned(), |[middle, ninth]| format!("{middle:.2}/{ninth:.2}"))
}

struct Place {
    at: [u32; 2],
    depth: f32,
    /// As the title wrote it.
    moved: [f32; 2],
}

/// How far, in pixels, the move by two cameras is from the title's over the places that show something: the middle and the
/// ninth tenth.
fn differences(places: &[Place], frame: &Frame, now: &View, before: &View) -> Option<[f32; 2]> {
    let to_before = now.clip_to_clip_of(before);
    let size = frame.render.map(f64::from);
    let mut off: Vec<f32> = places
        .iter()
        .filter(|place| place.depth > 0.0 && place.depth < 1.0)
        .filter_map(|place| {
            // The texel's middle, and where the picture without jitter has what it shows.
            let at = [0, 1].map(|i| f64::from(place.at[i]) + 0.5 - f64::from(frame.jitter[i]));
            let clip = [2.0 * at[0] / size[0] - 1.0, 1.0 - 2.0 * at[1] / size[1], f64::from(place.depth), 1.0];
            let was: [f64; 4] = std::array::from_fn(|c| (0..4).map(|r| clip[r] * to_before[r][c]).sum());
            if was[3].abs() < 1e-9 {
                return None;
            }
            let was = [(was[0] / was[3] + 1.0) * 0.5 * size[0], (1.0 - was[1] / was[3]) * 0.5 * size[1]];
            let apart = [0, 1].map(|i| {
                let scale = if frame.vectors_scale[i] == 0.0 { 1.0 } else { frame.vectors_scale[i] };
                was[i] - at[i] - f64::from(place.moved[i] * scale)
            });
            let apart = apart[0].hypot(apart[1]) as f32;
            apart.is_finite().then_some(apart)
        })
        .collect();
    if off.len() < 50 {
        return None;
    }
    off.sort_by(f32::total_cmp);
    Some([off[off.len() / 2], off[off.len() * 9 / 10]])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The layer's one slot in small: the frame of what is submitted lies there until a present takes it.
    #[derive(Default)]
    struct Slot(Option<u64>);

    impl Slot {
        fn submit(&mut self, pairs: &mut Pairs, frame: u64) {
            if let Some(unused) = self.0.replace(frame) {
                pairs.replaced(unused, frame);
            }
        }

        fn present(&mut self, pairs: &mut Pairs, frame: u64) {
            pairs.taken(self.0.take(), frame);
        }
    }

    #[test]
    fn each_present_with_its_own_inputs_is_the_same_frame() {
        let (mut pairs, mut slot) = (Pairs::new(), Slot::default());
        for frame in 1..=10 {
            slot.submit(&mut pairs, frame);
            slot.present(&mut pairs, frame);
        }
        assert_eq!(pairs, Pairs { same: 10, ..Pairs::new() });
    }

    /// One dispatch submitted before the present of the frame before: one is replaced, once, and from there on every
    /// present has the next frame's. Only the numbers show that it goes on.
    #[test]
    fn a_slip_by_one_that_stays_is_seen_at_every_present() {
        let (mut pairs, mut slot) = (Pairs::new(), Slot::default());
        slot.submit(&mut pairs, 1);
        for frame in 1..=10 {
            slot.submit(&mut pairs, frame + 1);
            slot.present(&mut pairs, frame);
        }
        assert_eq!(pairs, Pairs { ahead: 10, replaced: 1, ..Pairs::new() });
        // The other way: a present before its own dispatch finds nothing, those after it the last frame's.
        let (mut pairs, mut slot) = (Pairs::new(), Slot::default());
        for frame in 1..=10 {
            slot.present(&mut pairs, frame);
            slot.submit(&mut pairs, frame);
        }
        assert_eq!(pairs, Pairs { behind: 9, without: 1, ..Pairs::new() });
    }

    #[test]
    fn a_doubled_dispatch_is_told_from_a_frame_never_presented() {
        let (mut pairs, mut slot) = (Pairs::new(), Slot::default());
        slot.submit(&mut pairs, 1);
        slot.submit(&mut pairs, 1);
        slot.present(&mut pairs, 1);
        assert_eq!(pairs, Pairs { same: 1, replaced: 1, replaced_by_same: 1, ..Pairs::new() });
        // Frame 2 is submitted and never presented.
        slot.submit(&mut pairs, 2);
        slot.submit(&mut pairs, 3);
        slot.present(&mut pairs, 3);
        assert_eq!(pairs, Pairs { same: 2, replaced: 2, replaced_by_same: 1, ..Pairs::new() });
    }

    /// Without a token the frame begun last stands for a submission; a present without one is compared with nothing.
    #[test]
    fn what_a_token_is_worth_is_counted() {
        let mut pairs = Pairs::new();
        assert_eq!(pairs.submission(7, 7), 7);
        assert_eq!(pairs.submission(7, 8), 7);
        assert_eq!(pairs.submission(0, 8), 8);
        assert_eq!((pairs.told, pairs.told_other, pairs.untold), (2, 1, 1));
        for (token, begun) in [(8, 8), (8, 9), (0, 9)] {
            pairs.presents(token, begun);
        }
        assert_eq!((pairs.present_untold, pairs.present_other), (1, 1));
        pairs.taken(Some(8), 0);
        pairs.taken(Some(0), 8);
        pairs.taken(Some(8), 80);
        assert_eq!((pairs.other, pairs.same + pairs.ahead + pairs.behind), (3, 0));
    }

    /// A frame's places, their vectors made from the two cameras by hand: a ground plane and a camera that goes ahead.
    #[test]
    fn the_right_camera_has_no_difference_and_a_still_one_has_the_whole_move() {
        let render = [1280, 720];
        let here = View::projection_only([0.1, 5000.0], 0.9, render, true).unwrap();
        let mut before = here;
        // The camera was half a metre behind.
        before.to_world[3][2] = -0.5;
        before.from_world[3][2] = 0.5;
        let frame = Frame { render, vectors_scale: [1.0; 2], jitter: [0.25, -0.125], vectors_at_output: false, reset: false };
        let focal = f64::from(render[1]) / 2.0 / (0.45_f64).tan();
        let mut places = Vec::new();
        for y in (380..720).step_by(20) {
            for x in (0..1280).step_by(80) {
                let at = [f64::from(x) + 0.5 - 0.25, f64::from(y) + 0.5 + 0.125];
                let from_middle = [at[0] - 640.0, at[1] - 360.0];
                let far = 1.6 * focal / from_middle[1];
                // Reversed depth: near over far off, but for the last plane's share.
                let depth = (here.to_clip[2][2] + here.to_clip[3][2] / far) as f32;
                let was = from_middle.map(|v| v * far / (far + 0.5));
                places.push(Place { at: [x, y], depth, moved: [0, 1].map(|i| (was[i] - from_middle[i]) as f32) });
            }
        }
        let [middle, ninth] = differences(&places, &frame, &here, &before).unwrap();
        assert!(ninth < 0.05, "the right camera: {middle} {ninth}");
        let [still, _] = differences(&places, &frame, &here, &here).unwrap();
        assert!(still > 5.0, "a camera that stands still: {still}");
        let [turned, _] = differences(&places, &frame, &before, &here).unwrap();
        assert!(turned > still, "the two the wrong way round: {turned}");
    }
}
