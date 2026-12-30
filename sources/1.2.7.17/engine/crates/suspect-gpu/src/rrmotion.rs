//! The motion of what the reflections show, for DLSS Ray Reconstruction (`GBuffer.SpecularMvec`).
//!
//! The title's motion vectors say where a wet road was, not where the lamp that it mirrors was. With those
//! and the length of the rays, NVIDIA's network has to guess the second, and a reflection smears while the
//! camera moves. [`crate::rrraw::guides::specular_motion`] works it out from this frame's camera and the last
//! one's. This is what the ordinary route of ray reconstruction gives it and when it does without: a frame
//! with no motion of its own gets the hit distance, as every frame did before.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;

use crate::host::HostList;
use crate::rrdecode::HitFilter;
use crate::rrraw::guides::specular_motion::{self, HitBinding, Inputs, Params};
use crate::rrraw::hit::Camera;

/// `SUSPECT_RR_SPECULAR_MOTION=0` leaves the reflections' motion to the network.
pub(crate) fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| {
        let on = crate::rrdecode::parse_on(std::env::var("SUSPECT_RR_SPECULAR_MOTION").ok().as_deref());
        tracing::info!(on, "DLSS Ray Reconstruction: the motion of what reflections show (SUSPECT_RR_SPECULAR_MOTION)");
        on
    })
}

/// Makes the pass, on the thread that made the guides' own.
pub(crate) fn prepare() {
    if wanted()
        && let Err(why) = specular_motion::prepare()
    {
        tracing::warn!(why, "DLSS Ray Reconstruction: the pass of the reflections' motion was not made");
    }
}

/// The camera a feature was last evaluated with.
#[derive(Default)]
pub(crate) struct History(Mutex<Option<Camera>>);

impl History {
    /// Takes this evaluation's camera, none if it is not known, and gives the last one's where this
    /// evaluation `follows` it: the title's motion vectors span one frame.
    pub(crate) fn step(&self, now: Option<Camera>, follows: bool) -> Option<Camera> {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()), now).filter(|_| follows)
    }
}

/// From how far on a ray of the hit distance guide counts as gone out of the scene: a little below what
/// [`crate::rrdecode`] writes for those, which a half float may round down.
pub(crate) fn far_distance(filter: HitFilter, far_plane: f32) -> f32 {
    let furthest = match filter {
        HitFilter::Legacy => 64.0,
        _ if far_plane.is_finite() && far_plane > 1.0 => far_plane.min(1000.0),
        _ => 1000.0,
    };
    furthest * 0.999
}

/// Records the pass for a `render` scene and gives the motion to bind, or none: the frame goes on without it.
/// `scale` is what the title's motion vectors are multiplied by to be pixels.
pub(crate) fn record(
    list: &HostList,
    inputs: Inputs<'_>,
    render: [u32; 2],
    [now, before]: [&Camera; 2],
    scale: [f32; 2],
    far_distance: f32,
) -> Option<ID3D12Resource> {
    if !specular_motion::ready() {
        return None;
    }
    let params = Params {
        current: now,
        previous: before,
        motion_scale_uv: [scale[0] / render[0] as f32, scale[1] / render[1] as f32],
        far_distance,
        hit_binding: HitBinding::Null,
    };
    static SAID: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
    match specular_motion::record(list, inputs, render, params) {
        Ok(bindings) => {
            if !SAID[0].swap(true, Relaxed) {
                tracing::info!(?render, "SUSPECT_RR_SPECULAR_MOTION bound for the first time");
            }
            Some(bindings.motion)
        }
        Err(why) => {
            if !SAID[1].swap(true, Relaxed) {
                tracing::warn!(why, "SUSPECT_RR_SPECULAR_MOTION left out of a frame (said once)");
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_camera_is_the_last_ones_only_for_the_evaluation_that_follows_it() {
        let at = |x: f32| {
            let mut to_view = [[0.0; 4]; 4];
            for (i, row) in to_view.iter_mut().enumerate() {
                row[i] = 1.0;
            }
            to_view[3][0] = -x;
            Camera::from_lh([to_view, to_view])
        };
        let x = |camera: Option<Camera>| camera.map(|camera| camera.position[0]);
        let history = History::default();
        assert_eq!(x(history.step(Some(at(1.0)), true)), None, "nothing was seen yet");
        assert_eq!(x(history.step(Some(at(2.0)), true)), Some(1.0));
        assert_eq!(x(history.step(Some(at(3.0)), false)), None, "after a reset");
        assert_eq!(x(history.step(Some(at(4.0)), true)), Some(3.0));
        assert_eq!(x(history.step(None, true)), Some(4.0));
        assert_eq!(x(history.step(Some(at(6.0)), true)), None, "the last one's was not known");
    }

    #[test]
    fn the_far_distance_stays_below_what_the_guide_holds_of_a_ray_that_left() {
        use crate::rrraw::energy::tests::{from_half, to_half};
        for far_plane in [900.3, 512.7, 1000.0, 8000.0, f32::INFINITY, 0.5] {
            // The decode's own rule, through its half float.
            let written = if far_plane.is_finite() && far_plane > 1.0 { far_plane.min(1000.0) } else { 1000.0 };
            let far = far_distance(HitFilter::Bilateral3, far_plane);
            assert!(from_half(to_half(written)) >= far && far > written * 0.99, "{far_plane}: {far}");
            assert_eq!(far, far_distance(HitFilter::Nearest, far_plane));
        }
        assert!((63.0..64.0).contains(&far_distance(HitFilter::Legacy, 900.0)));
    }
}
