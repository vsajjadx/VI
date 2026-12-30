//! The wet film and the clear coat for the guides of the ordinary Ray Reconstruction.
//!
//! The G-buffer holds a rough asphalt or a car's paint; the film of rain on the one and the lacquer over the
//! other are what mirrors. `CS_GenerateMaterialMasks` picks, for each pixel and frame, which layer the title's
//! reflections come from, and leaves for its rays that layer's normal and roughness and a word on the choice.
//! Told of the material below instead, the network takes a sharp reflection for that of a rough surface.
//!
//! In the title's program (read in its own code): entry 3 of the table of root parameter 1 takes the normal in
//! 24 bits with the roughness in alpha, entry 6 the word: the layer in bits 4 and 5 (0 the material, 1 what is
//! under the skin, 2 the coat, 3 the film), and in the bits below how it is lit, never all zero but where the
//! program did nothing, for which it writes a whole zero.
//!
//! Both are kept right behind that dispatch, in one texture of ours, with the marks of [`super::kept_water`]. The
//! word lies in a stencil plane for the title and in its colour twin for us ([`crate::resource::Twin`]), which
//! the title's next barrier copies away: hence no other place to read it.
//!
//! What to keep and when to use it are 808squigg's Fidelity 1.7.2's (crates/larp-gpu/src/rr/hit/wet.rs and
//! rr/convert.hlsl, commit cb89e71) and Kelvaroq's (rr/captures.rs, build 19), GPL-3.0-or-later, written anew by
//! hand on 2026-12-24.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::descriptor::View;
use crate::host::HostList;
use crate::object::This;
use crate::resource::{HostTexture, Made, Twin};

use super::super::energy::{ComputePass, OutputState, ReadView, WriteView, cached_pass, check_extent, groups, texture_desc};
use super::kept_water::{MARK, RanOn, SURFACE, Views, wiping};
use super::surfaces::{Lookup, SURFACE_FORMATS, Slot};
use super::{ROOM, texture};

const FINISH: Slot = (1, 24);
const CHOICE: Slot = (1, 48);

const ROOT: &str = "RootConstants(num32BitConstants=2, b0), DescriptorTable(UAV(u0, numDescriptors=3))";
static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();

const SOURCE: &str = r#"
cbuffer Constants : register(b0) {
    uint2 size;
};
RWTexture2D<unorm float4> finish_in : register(u0);
RWTexture2D<uint> choice_in : register(u1);
RWTexture2D<unorm float4> finish_out : register(u2);

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    uint choice = choice_in[id.xy];
    // The mark goes on every pixel, or a second view's film would pass for this one's.
    uint mark = mark_over(finish_out[id.xy]);
    float3 normal = 0.0;
    // A coat or a film, and a pixel the program went through: the normal of any other is not to be read.
    [branch] if ((choice & 7u) != 0u && (choice & 32u) != 0u) {
        float4 finish = finish_in[id.xy];
        normal = finish.rgb;
        mark |= uint(round(saturate(finish.a) * 63.0));
    }
    finish_out[id.xy] = float4(normal, float(mark) / 255.0);
}
"#;

/// `SUSPECT_RR_FINISH_GUIDE=0` leaves the material below in the guides. Not with the raw reflections.
pub(crate) fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| {
        let on = crate::rrdecode::parse_on(std::env::var("SUSPECT_RR_FINISH_GUIDE").ok().as_deref());
        tracing::info!(on, "DLSS Ray Reconstruction: wet films and clear coats in the guides (SUSPECT_RR_FINISH_GUIDE)");
        on
    }) && !crate::rrraw::armed()
}

/// Makes the pass, on the thread that made the guides' own: no frame waits for the compiler.
pub(crate) fn prepare() {
    if wanted()
        && let Err(why) = wiping().and_then(|_| cached_pass(&PASS, ROOT, MARK, SOURCE))
    {
        tracing::warn!(why, "DLSS Ray Reconstruction: the pass that keeps wet films and clear coats was not made");
    }
}

struct Finish {
    views: Views,
    /// Ours, of this size and at rest readable by shaders.
    kept: Option<([u32; 2], ID3D12Resource)>,
}
// SAFETY: D3D12 resources are free-threaded; reached under `KEPT`'s lock.
unsafe impl Send for Finish {}

static KEPT: Mutex<Finish> = Mutex::new(Finish { views: Views::new(), kept: None });
static RAN_ON: RanOn = RanOn::new();

fn finish() -> MutexGuard<'static, Finish> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets the texture go: each list that names it has its share.
pub(crate) fn clear() {
    let mut finish = finish();
    finish.views.forget();
    let kept = finish.kept.take();
    drop(finish);
    drop(kept);
}

/// The format and the plane of the view `words` (as [`View::Unordered`]'s), if it is of a 2D texture's first mip.
fn whole(words: &[u32; 10]) -> Option<(u32, u32)> {
    (words[1] == D3D12_UAV_DIMENSION_TEXTURE2D.0 as u32 && words[2] == 0)
        .then(|| (crate::resource::pc_format(words[0]), words[3]))
}

/// What the title's program wrote through `view`: the host's side of the texture, the view's format (0 for the
/// texture's own) and its plane.
fn written(view: Option<View>) -> Result<(Made, u32, u32), &'static str> {
    let Some(View::Unordered(resource, _, words)) = view else {
        return Err("one of its outputs is not bound");
    };
    let (format, plane) = match words.as_deref() {
        None => (0, 0),
        Some(words) => whole(words).ok_or("one of its outputs is bound in part")?,
    };
    let made = crate::resource::host_side(resource as This).ok_or("one of its outputs has no host copy")?;
    Ok((made, format, plane))
}

/// Whether a view of plane `plane` in `format` is one of a stencil plane, as `crate::descriptor` tells them.
fn of_stencil(format: u32, plane: u32) -> bool {
    plane == 1 || matches!(format, 22 | 47)
}

/// The texture the word on the choice was written to: that of the stencil plane's twin, or one of its own.
fn choice(((copy, twin), format, plane): (Made, u32, u32)) -> Result<(Arc<HostTexture>, Option<Arc<Twin>>), &'static str> {
    match twin {
        Some(twin) if twin.has_plane() && of_stencil(format, plane) => Ok((twin.colour.clone(), Some(twin))),
        Some(_) => Err("its choice of a layer is written to a depth"),
        None => Ok((copy, None)),
    }
}

/// Right behind the title's `CS_GenerateMaterialMasks` on `list`: records the copy of what it wrote, found with
/// `lookup`. Whether it did, and so left the list in a state of its own.
pub(crate) fn dispatched(list: &HostList, lookup: Lookup<'_>) -> bool {
    if !wanted() || !crate::dlss::rr_active() || RAN_ON.elsewhere() {
        return false;
    }
    let Some(Ok(pass)) = PASS.get() else {
        return false;
    };
    match keep(list, pass, lookup) {
        Ok(kept) => kept,
        Err(why) => {
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Relaxed) {
                tracing::info!(why, "DLSS Ray Reconstruction: a view's wet films and clear coats are left out of the guides (said once)");
            }
            false
        }
    }
}

fn keep(list: &HostList, pass: &'static ComputePass, lookup: Lookup<'_>) -> Result<bool, &'static str> {
    let of = |slot: Slot| written(lookup(slot.0, slot.1));
    let ((surface, None), 0 | 28, 0) = of(FINISH)? else {
        return Err("its normals are not written to a colour texture");
    };
    let (choice, twin) = choice(of(CHOICE)?)?;
    // SAFETY: a live texture's description.
    let desc = unsafe { surface.texture.GetDesc() };
    let now = crate::frame::current();
    let mut finish = finish();
    let Some(size) = finish.views.wanted([u32::try_from(desc.Width).unwrap_or(0), desc.Height], now) else {
        return Ok(false);
    };
    let reads = reads(&surface.texture, &choice.texture, size)?;
    if finish.kept.as_ref().is_none_or(|(kept, _)| *kept != size) {
        finish.kept = None;
        finish.kept = Some((size, ROOM.ask(now, || texture(size, SURFACE))?));
        tracing::info!(
            view = ?size, title = ?[desc.Width, u64::from(desc.Height)], stencil = twin.is_some(),
            "DLSS Ray Reconstruction: wet films and clear coats join the guides"
        );
    }
    let (_, kept) = finish.kept.as_ref().ok_or("no texture to keep it in")?;
    let copy = pass.plan(reads, [WriteView::texture(kept, size, SURFACE)?], size, groups(size, 8), OutputState::Read)?;
    // Both are still written: the title's own barrier comes after this.
    crate::barriers::compute_uav(list);
    copy.record(list);
    finish.views.leave(now);
    drop(finish);
    if let Some(twin) = &twin {
        list.holds_twin(twin);
    }
    list.hold(Box::new((surface, choice)));
    RAN_ON.watch(list);
    Ok(true)
}

/// Both as the title's program has them, in unordered access.
fn reads<'a>(surface: &'a ID3D12Resource, choice: &'a ID3D12Resource, size: [u32; 2]) -> Result<[ReadView<'a>; 2], &'static str> {
    check_extent(size)?;
    let (of_surface, of_choice) = (texture_desc(surface, size)?, texture_desc(choice, size)?);
    if ![of_surface, of_choice].iter().all(|desc| desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)) {
        return Err("one of its outputs cannot be written");
    }
    if !SURFACE_FORMATS.contains(&of_surface.Format) {
        return Err("its normals have an unexpected format");
    }
    if !matches!(of_choice.Format, DXGI_FORMAT_R8_UINT | DXGI_FORMAT_R8_TYPELESS) {
        return Err("its choice of a layer has an unexpected format");
    }
    Ok([ReadView::Unordered(surface, SURFACE), ReadView::Unordered(choice, DXGI_FORMAT_R8_UINT)])
}

/// As [`super::kept_water::take`]: where a frame's finish is when its decode runs. To be asked by every upscaling of a
/// view of `size` that Ray Reconstruction is wanted for; whoever shows it records its [`super::kept_water::wipe`] too.
pub(crate) fn take(size: [u32; 2]) -> Option<ID3D12Resource> {
    if !wanted() {
        return None;
    }
    let mut finish = finish();
    if !finish.views.take(size, crate::frame::current()) || !RAN_ON.graphics() {
        return None;
    }
    finish.kept.as_ref().filter(|(kept, _)| *kept == size).map(|(_, kept)| kept.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rrraw::energy::{GUIDES_READ, tests::Fixture};

    #[test]
    fn only_whole_textures_and_the_stencils_twin_are_read() {
        // Format, dimension, mip, plane.
        let view = |words: [u32; 4]| {
            let mut all = [0; 10];
            all[..4].copy_from_slice(&words);
            whole(&all)
        };
        assert_eq!(view([28, 4, 0, 0]), Some((28, 0)));
        assert_eq!(view([62, 4, 0, 1]), Some((62, 1)));
        // The console's 16-bit depth with stencil, by its stencil's format.
        assert_eq!(view([120, 4, 0, 0]), Some((47, 0)));
        assert_eq!(view([28, 4, 1, 0]), None, "a smaller mip");
        assert_eq!(view([28, 5, 0, 0]), None, "an array");
        assert!(of_stencil(62, 1) && of_stencil(47, 0) && of_stencil(22, 0));
        assert!(!of_stencil(62, 0) && !of_stencil(46, 0) && !of_stencil(0, 0));
        assert!(written(None).is_err());
    }

    #[test]
    fn the_card_keeps_the_layer_that_reflects_where_it_is_a_coat_or_a_film() {
        const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let mut f = Fixture::new();
        let pass = f.pass(ROOT, MARK, SOURCE);
        let (title, view) = ([20, 10], [17, 9]);
        // Every word the program can write, in turn: the pixels left out are among them.
        let choice = |x: u32, y: u32| ((x + y * 20) * 11 % 256) as u8;
        let normal = |x: u32, y: u32| [x as u8 * 7 + 1, y as u8 * 9, 77, (x * 12 + y) as u8];
        let every = |size: [u32; 2]| (0..size[1]).flat_map(move |y| (0..size[0]).map(move |x| (x, y)));
        let texels: Vec<u8> = every(title).flat_map(|(x, y)| normal(x, y)).collect();
        let surface = f.texture(title, SURFACE, 4, &texels, UAV, true);
        let words_of: Vec<u8> = every(title).map(|(x, y)| choice(x, y)).collect();
        let choices = f.texture(title, DXGI_FORMAT_R8_TYPELESS, 1, &words_of, UAV, true);
        let kept = f.texture(view, SURFACE, 4, &vec![0; (view[0] * view[1] * 4) as usize], GUIDES_READ, true);
        // Twice without a decode in between.
        let read = [1, 2].map(|mark: u8| {
            let reads = reads(&surface, &choices, view).unwrap();
            let writes = [WriteView::texture(&kept, view, SURFACE).unwrap()];
            f.dispatch(&pass, &reads, &writes, &view, groups(view, 8), OutputState::Read);
            (mark, f.read(&kept, 4, GUIDES_READ))
        });
        f.run();
        let mut layers = [0; 4];
        for (mark, read) in &read {
            let got = read.u32_words();
            for (at, (x, y)) in every(view).enumerate() {
                let (word, [r, g, b, a]) = (choice(x, y), normal(x, y));
                let layer = usize::from(word >> 4 & 3);
                let expected = if word & 7 != 0 && layer >= 2 {
                    layers[layer] += 1;
                    let roughness = (f32::from(a) / 255.0 * 63.0).round() as u8;
                    [r, g, b, roughness | mark << 6]
                } else {
                    layers[0] += 1;
                    [0, 0, 0, mark << 6]
                };
                assert_eq!(got[at].to_le_bytes(), expected, "mark {mark}, word {word:#x} at {x}, {y}");
            }
        }
        assert!(layers[0] > 0 && layers[2] > 0 && layers[3] > 0, "{layers:?}");
    }

    #[test]
    fn outputs_of_another_kind_are_refused() {
        const UAV: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let mut f = Fixture::new();
        let mut made = |format, bpp: usize, size: [u32; 2], uav| {
            f.texture(size, format, bpp, &vec![0; (size[0] * size[1]) as usize * bpp], if uav { UAV } else { GUIDES_READ }, uav)
        };
        let surface = made(SURFACE, 4, [8, 4], true);
        let choice = made(DXGI_FORMAT_R8_UINT, 1, [8, 4], true);
        let small = made(DXGI_FORMAT_R8_UINT, 1, [4, 4], true);
        let read_only = made(SURFACE, 4, [8, 4], false);
        let wide = made(DXGI_FORMAT_R32_UINT, 4, [8, 4], true);
        assert!(reads(&surface, &choice, [8, 4]).is_ok());
        assert!(reads(&surface, &choice, [7, 3]).is_ok(), "a view may be smaller than the title's textures");
        for (surface, choice) in [(&surface, &small), (&read_only, &choice), (&wide, &choice), (&surface, &wide)] {
            assert!(reads(surface, choice, [8, 4]).is_err());
        }
    }
}
