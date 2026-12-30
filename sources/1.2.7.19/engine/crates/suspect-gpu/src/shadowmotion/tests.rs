// SPDX-License-Identifier: GPL-3.0-or-later
//! Made-up scenes on this PC's card: a body, the shadow it casts and the ground under it, with the vectors the title gives
//! (the shadow has the ground's).

use super::*;
use std::sync::MutexGuard;

const W: u32 = 480;
const H: u32 = 270;
const PITCH: usize = 4096;
const STEP: f32 = 14.0;

/// What a frame leaves for the next is one for the program: one test at a time, and the frame it is at.
static ALONE: Mutex<u64> = Mutex::new(1000);

fn half(v: f32) -> u16 {
    if v.is_nan() {
        return 0x7E00;
    }
    let b = v.to_bits();
    let (sign, exponent) = ((b >> 16) as u16 & 0x8000, (b >> 23 & 255) as i32 - 112);
    if exponent <= 0 { sign } else { sign | ((exponent as u16) << 10) | ((b >> 13) as u16 & 0x3FF) }
}

fn whole(h: u16) -> f32 {
    let value = match (h >> 10 & 31, h & 0x3FF) {
        (0, m) => f32::from(m) / 16_777_216.0,
        (e, m) => (1.0 + f32::from(m) / 1024.0) * 2f32.powi(i32::from(e) - 15),
    };
    if h & 0x8000 != 0 { -value } else { value }
}

fn noise(x: f32, y: f32) -> f32 {
    let at = |x: f32, y: f32| {
        let mut h = (x as i64).wrapping_mul(374_761_393) ^ (y as i64).wrapping_mul(668_265_263);
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
    };
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (x - i, y - j);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(mix(at(i, j), at(i + 1.0, j), u), mix(at(i, j + 1.0), at(i + 1.0, j + 1.0), u), v)
}

/// One frame of a scene: a pixel's light and its move to the last frame, in render pixels.
type Pixel<'a> = &'a dyn Fn(f32, f32) -> (f32, [f32; 2]);
/// How near a pixel of it is: the depth as the title gives it, reversed.
type Depth<'a> = &'a dyn Fn(f32, f32) -> f32;

struct Card {
    color: ID3D12Resource,
    vectors: ID3D12Resource,
    depth: ID3D12Resource,
    scale: [f32; 2],
    now: MutexGuard<'static, u64>,
}

fn texture(format: DXGI_FORMAT) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(W),
        Height: H,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    crate::dlssfg::texture(&desc, REST).expect("a texture")
}

impl Card {
    fn new(scale: [f32; 2]) -> Card {
        crate::host::host().expect("a D3D12 device");
        let mut now = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        *now += 100;
        Card {
            color: texture(DXGI_FORMAT_R16G16B16A16_FLOAT),
            vectors: texture(DXGI_FORMAT_R16G16_FLOAT),
            depth: texture(DXGI_FORMAT_R32_FLOAT),
            scale,
            now,
        }
    }

    /// The vectors after `pixel`'s frame, as moves in render pixels, and whether they were corrected.
    fn frame(&mut self, pixel: Pixel, change: impl FnOnce(&mut Frame)) -> (Vec<[f32; 2]>, bool) {
        self.frame_with(pixel, None, change)
    }

    /// The same, with the depth where there is one.
    fn frame_with(&mut self, pixel: Pixel, depth: Option<Depth>, change: impl FnOnce(&mut Frame)) -> (Vec<[f32; 2]>, bool) {
        let host = crate::host::host().expect("a D3D12 device");
        let list = host.new_list().unwrap();
        let mut uploads = Vec::new();
        for (texture, format, words) in [
            (&self.color, DXGI_FORMAT_R16G16B16A16_FLOAT, 4usize),
            (&self.vectors, DXGI_FORMAT_R16G16_FLOAT, 2),
            (&self.depth, DXGI_FORMAT_R32_FLOAT, 0),
        ] {
            let (upload, data) = host.upload_buffer(crate::hostmem::Pool::Upload, (PITCH * H as usize) as u64).unwrap();
            for y in 0..H as usize {
                for x in 0..W as usize {
                    if words == 0 {
                        let near = depth.map_or(0.0, |depth| depth(x as f32 + 0.5, y as f32 + 0.5));
                        // SAFETY: inside the buffer of `H` rows of `PITCH` bytes.
                        unsafe { data.add(y * PITCH + x * 4).cast::<f32>().write(near) };
                        continue;
                    }
                    let (light, [mx, my]) = pixel(x as f32 + 0.5, y as f32 + 0.5);
                    let texel = [light, light, light, 1.0];
                    let vector = [mx / self.scale[0], my / self.scale[1]];
                    for word in 0..words {
                        let v = if words == 4 { texel[word] } else { vector[word] };
                        // SAFETY: inside the buffer of `H` rows of `PITCH` bytes.
                        unsafe { data.add(y * PITCH + (x * words + word) * 2).cast::<u16>().write(half(v)) };
                    }
                }
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: a borrowed pointer the location never releases.
                pResource: unsafe { std::mem::transmute_copy(&upload) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: W, Height: H, Depth: 1, RowPitch: PITCH as u32 },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                // SAFETY: as above.
                pResource: unsafe { std::mem::transmute_copy(texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            // SAFETY: an open list and live resources, the texture in its state of rest.
            unsafe {
                list.list.ResourceBarrier(&[transition(texture, REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
                list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
                list.list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_DEST, REST)]);
            }
            uploads.push(upload);
        }
        *self.now += 1;
        let mut f = Frame {
            color: Some(&self.color),
            vectors: &self.vectors,
            vectors_scale: self.scale,
            vectors_at_output: false,
            depth: depth.map(|_| &self.depth),
            depth_inverted: true,
            render: [W, H],
            reset: false,
            jitter: [0.0; 2],
            now: At { dispatch: *self.now, frame: *self.now, presented: *self.now },
        };
        change(&mut f);
        let corrected = record(&list, &mut crate::draw::State::default(), &f);
        // SAFETY: a live texture, in its state of rest again after the pass.
        let (buffer, footprint) = unsafe {
            list.list.ResourceBarrier(&[transition(&self.vectors, REST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            let back = crate::capture::read_back(&host.device, &list.list, &self.vectors).unwrap();
            list.list.ResourceBarrier(&[transition(&self.vectors, D3D12_RESOURCE_STATE_COPY_SOURCE, REST)]);
            back
        };
        list.close();
        host.execute(&[&list]);
        let mut out = Vec::new();
        // SAFETY: the copy finished; the mapping spans the footprint's rows.
        unsafe {
            let mut data = std::ptr::null_mut();
            buffer.Map(0, None, Some(&mut data)).unwrap();
            for y in 0..H as usize {
                let row = data.cast::<u8>().add(footprint.Footprint.RowPitch as usize * y).cast::<[u16; 2]>();
                out.extend((0..W as usize).map(|x| {
                    let [a, b] = row.add(x).read();
                    [whole(a) * self.scale[0], whole(b) * self.scale[1]]
                }));
            }
            buffer.Unmap(0, None);
        }
        drop(uploads);
        (out, corrected)
    }
}

fn inside(x: f32, y: f32, [left, top, right, bottom]: [f32; 4], grow: f32) -> bool {
    x > left - grow && x < right + grow && y > top - grow && y < bottom + grow
}

/// The body and its shadow in frame `n`, `step` pixels a frame to the right on the screen.
fn body(n: f32, step: f32) -> [f32; 4] {
    [200.0 + step * n, 60.0, 230.0 + step * n, 130.0]
}
fn shadow(n: f32, step: f32, end: f32) -> [f32; 4] {
    [190.0 + step * n, 134.0, 250.0 + step * n, end]
}

/// Where a short shadow ends, and one that ends far from the body.
const SHORT: f32 = 184.0;
const LONG: f32 = 262.0;

/// What the ground gives back of the light: one shade with a little grain in it, or slabs of two shades with dark joints.
fn asphalt(x: f32, y: f32) -> f32 {
    0.5 + 0.03 * noise(x / 4.0, y / 4.0) + 0.05 * noise(x / 40.0, y / 40.0)
}
fn slabs(x: f32, y: f32) -> f32 {
    let slab = if ((x / 28.0).floor() + (y / 17.0).floor()) as i64 % 2 == 0 { 0.12 } else { -0.12 };
    let joint = if x.rem_euclid(28.0) < 2.0 || y.rem_euclid(17.0) < 2.0 { -0.15 } else { 0.0 };
    0.55 + slab + joint + 0.2 * (noise(x / 4.0 + 900.0, y / 4.0) - 0.5)
}

type Ground = fn(f32, f32) -> f32;

/// A person on the ground: `walk` and `scroll` are what the body and the ground move by on the screen.
fn walker(n: f32, walk: f32, scroll: f32, light: f32, end: f32) -> impl Fn(f32, f32) -> (f32, [f32; 2]) {
    walker_on(asphalt, n, walk, scroll, light, end)
}

fn walker_on(ground: Ground, n: f32, walk: f32, scroll: f32, light: f32, end: f32) -> impl Fn(f32, f32) -> (f32, [f32; 2]) {
    move |x, y| {
        if inside(x, y, body(n, walk), 0.0) {
            return (light * (0.1 + 0.3 * noise((x - walk * n) / 6.0, y / 6.0)), [-walk, 0.0]);
        }
        (light * ground(x - scroll * n, y) * if inside(x, y, shadow(n, walk, end), 0.0) { 0.4 } else { 1.0 }, [-scroll, 0.0])
    }
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1
}

/// The shadow's edges go with the body and all else keeps its own vector.
fn follows(walk: f32, scroll: f32, light: f32, scale: [f32; 2], end: f32) {
    follows_on(asphalt, false, walk, scroll, [light; 2], scale, end);
}

/// `light` is what the light of all is multiplied by in the first frame and in the second.
fn follows_on(ground: Ground, with_depth: bool, walk: f32, scroll: f32, light: [f32; 2], scale: [f32; 2], end: f32) {
    let mut card = Card::new(scale);
    let mut frame = |n: f32| {
        let depth = move |x: f32, y: f32| if inside(x, y, body(n, walk), 0.0) { 0.0067 } else { 0.005 };
        let depth: Option<Depth> = if with_depth { Some(&depth) } else { None };
        card.frame_with(&walker_on(ground, n, walk, scroll, light[n as usize], end), depth, |f| f.reset = n == 0.0)
    };
    let (_, corrected) = frame(0.0);
    assert!(!corrected, "a cut has no frame before it");
    let (got, corrected) = frame(1.0);
    assert!(corrected);
    // The ground that was in the shadow, where it is now, and the shadow.
    let (was, is) = (shadow(0.0, walk, end), shadow(1.0, walk, end));
    let was = [was[0] + scroll, was[1], was[2] + scroll, was[3]];
    let (mut edge, mut with_body, mut elsewhere, mut dragged) = (0u32, 0u32, 0u32, 0u32);
    let mut far = (0u32, 0u32);
    for y in 0..H {
        for x in 0..W {
            let v = got[(y * W + x) as usize];
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            if inside(x, y, body(1.0, walk), 0.0) {
                assert!(near(v, [-walk, 0.0]), "the body at {x},{y} keeps its own: {v:?}");
                continue;
            }
            let entered = inside(x, y, is, -3.0) && !inside(x, y, was, 3.0);
            let left = inside(x, y, was, -3.0) && !inside(x, y, is, 3.0);
            if entered || left {
                edge += 1;
                with_body += u32::from(near(v, [-walk, 0.0]));
                if y > end - 12.0 {
                    far = (far.0 + 1, far.1 + u32::from(near(v, [-walk, 0.0])));
                }
            } else if !inside(x, y, was, 8.0) && !inside(x, y, is, 8.0) {
                elsewhere += 1;
                dragged += u32::from(!near(v, [-scroll, 0.0]));
            }
        }
    }
    println!(
        "walk {walk}, ground {scroll}, light {light:?}: {with_body} of {edge} pixels at the shadow's edges go with the body, \
         {far:?} at its far end, {dragged} of {elsewhere} elsewhere do not keep their own"
    );
    assert!(edge > 500 && with_body * 100 >= edge * 95, "{with_body} of {edge} pixels of the shadow's edges");
    assert!(far.0 > 100 && far.1 * 100 >= far.0 * 90, "{far:?} at its far end");
    // Some around the body: its light runs a little over its outline in the smoothed picture.
    assert!(dragged * 200 <= elsewhere, "{dragged} of {elsewhere} pixels of the ground");
}

#[test]
fn a_shadow_goes_with_the_body_that_casts_it() {
    follows(STEP, 0.0, 1.0, [1.0, 1.0], SHORT);
}

#[test]
fn a_shadow_stays_with_the_body_the_camera_follows() {
    follows(0.0, -STEP, 1.0, [1.0, 1.0], SHORT);
}

#[test]
fn the_far_end_of_a_long_shadow_goes_with_its_near_one() {
    follows(STEP, 0.0, 1.0, [1.0, 1.0], LONG);
    follows(0.0, STEP, 1.0, [1.0, 1.0], LONG);
}

#[test]
fn neither_the_light_nor_the_unit_of_the_vectors_matters() {
    follows(STEP, 0.0, 300.0, [1.0, 1.0], SHORT);
    follows(STEP, 0.0, 0.05, [1.0, 1.0], SHORT);
    follows(STEP, 0.0, 1.0, [W as f32, H as f32], SHORT);
    follows(-STEP, 0.0, 1.0, [-1.0, 1.0], SHORT);
}

#[test]
fn over_slabs_a_shadow_goes_with_the_body_too() {
    for with_depth in [false, true] {
        for (walk, scroll) in [(STEP, 0.0), (0.0, -STEP), (0.0, 2.0 * STEP), (6.0, -8.0)] {
            follows_on(slabs, with_depth, walk, scroll, [1.0; 2], [1.0, 1.0], SHORT);
        }
    }
}

/// The colour before the upscaler has the title's exposure in it, which may go on from frame to frame while the picture shown
/// stays as it is: that is no shadow on all of the ground.
#[test]
fn an_exposure_that_changes_is_no_shadow() {
    for change in [1.1, 1.2, 1.3, 1.5, 4.0, 0.85, 0.7, 0.25] {
        for (walk, scroll) in [(STEP, 0.0), (0.0, -STEP)] {
            follows_on(slabs, true, walk, scroll, [0.3, 0.3 * change], [1.0, 1.0], SHORT);
        }
    }
}

/// The arm on the far side of a body, which swings by 6 pixels a frame against it and whose light changes as it goes: a
/// change of light like a shadow's, beside a body that is nearer and moves otherwise.
#[test]
fn an_arm_whose_light_changes_keeps_its_vector() {
    let (walk, scroll, swing) = (4.0, -6.0, 6.0);
    let arm = |n: f32| {
        let at = body(n, walk)[0] - 50.0 + swing * n;
        [at, 66.0, at + 12.0, 126.0]
    };
    let mut card = Card::new([1.0, 1.0]);
    let (mut of_arm, mut torn, mut of_body, mut body_torn, mut edge, mut with_body) = (0u32, 0u32, 0u32, 0u32, 0u32, 0u32);
    for n in 0..6u32 {
        let n = n as f32;
        let around = walker_on(slabs, n, walk, scroll, 1.0, SHORT);
        let scene = |x: f32, y: f32| {
            let arm = arm(n);
            if inside(x, y, arm, 0.0) {
                let light = (0.12 + 0.3 * noise((x - arm[0]) / 5.0, y / 5.0)) * (1.0 + 0.6 * (n * 2.1 + y / 60.0).sin());
                return (light, [-walk - swing, 0.0]);
            }
            around(x, y)
        };
        let depth = |x: f32, y: f32| {
            if inside(x, y, arm(n), 0.0) {
                0.006
            } else if inside(x, y, body(n, walk), 0.0) {
                0.0067
            } else {
                0.005
            }
        };
        let (got, corrected) = card.frame_with(&scene, Some(&depth), |f| f.reset = n == 0.0);
        assert_eq!(corrected, n > 0.0);
        let (was, is) = (shadow(n - 1.0, walk, SHORT), shadow(n, walk, SHORT));
        let was = [was[0] + scroll, was[1], was[2] + scroll, was[3]];
        for (i, v) in got.iter().enumerate().filter(|_| corrected) {
            let (x, y) = ((i as u32 % W) as f32 + 0.5, (i as u32 / W) as f32 + 0.5);
            let own = near(*v, scene(x, y).1);
            if inside(x, y, arm(n), 0.0) {
                of_arm += 1;
                torn += u32::from(!own);
            } else if inside(x, y, body(n, walk), 0.0) {
                of_body += 1;
                body_torn += u32::from(!own);
            } else if inside(x, y, was, -2.0) != inside(x, y, is, -2.0) && inside(x, y, was, 2.0) != inside(x, y, is, 2.0) {
                edge += 1;
                with_body += u32::from(near(*v, [-walk, 0.0]));
            }
        }
    }
    println!(
        "{torn} of {of_arm} pixels of the arm and {body_torn} of {of_body} of the body lost their vector; {with_body} of {edge} at \
         the shadow's edges go with the body"
    );
    assert!(of_arm > 3000 && torn == 0, "{torn} of {of_arm} pixels of the arm");
    assert!(of_body > 9000 && body_torn == 0, "{body_torn} of {of_body} pixels of the body");
    assert!(edge > 1000 && with_body * 100 >= edge * 80, "{with_body} of {edge} pixels of the shadow's edges: it does run");
}

/// The back of a car on a road that goes by under it. What its window mirrors goes down it by 14 pixels a frame, as far as the
/// road does before the car, which is nearer: that is no shadow the road casts.
#[test]
fn what_a_window_mirrors_does_not_go_with_the_road() {
    const CAR: [f32; 4] = [140.0, 40.0, 340.0, 170.0];
    let mut card = Card::new([1.0, 1.0]);
    for n in 0..3u32 {
        let scene = |x: f32, y: f32| {
            if inside(x, y, CAR, 0.0) {
                let mirrored = inside(x, y, [170.0, 60.0, 310.0, 110.0], 0.0) && y < 62.0 + 14.0 * n as f32;
                (if mirrored { 0.1 } else { 0.35 }, [0.0, 0.0])
            } else if y > 100.0 {
                (0.5, [0.0, -0.0014 * (y - 100.0).powi(2)])
            } else {
                (0.8, [0.0, 0.0])
            }
        };
        let depth = |x: f32, y: f32| if inside(x, y, CAR, 0.0) { 0.0167 } else { 0.0167 * (y - 100.0).max(0.0) / 70.0 };
        let (got, corrected) = card.frame_with(&scene, Some(&depth), |f| f.reset = n == 0);
        assert_eq!(corrected, n > 0);
        let of_car = |i: usize| inside((i as u32 % W) as f32 + 0.5, (i as u32 / W) as f32 + 0.5, CAR, 0.0);
        let torn = got.iter().enumerate().filter(|&(i, v)| of_car(i) && !near(*v, [0.0, 0.0])).count();
        println!("frame {n}: {torn} pixels of the car go with the road");
        assert_eq!(torn, 0, "frame {n}");
    }
}

/// Pixels whose vector is no longer the scene's, and the most one moved.
fn changed(got: &[[f32; 2]], pixel: Pixel) -> (u32, f32) {
    let (mut count, mut most) = (0, 0f32);
    for y in 0..H {
        for x in 0..W {
            let (_, want) = pixel(x as f32 + 0.5, y as f32 + 0.5);
            let v = got[(y * W + x) as usize];
            if !near(v, want) {
                count += 1;
                most = most.max((v[0] - want[0]).hypot(v[1] - want[1]));
            }
        }
    }
    (count, most)
}

#[test]
fn a_still_scene_keeps_its_vectors_under_noise_a_flickering_lamp_and_a_broken_pixel() {
    let mut card = Card::new([1.0, 1.0]);
    for n in 0..4u32 {
        let scene = |x: f32, y: f32| {
            let grain = 1.0 + 0.2 * (noise(x * 7.3 + n as f32 * 91.0, y * 5.1) - 0.5);
            let lamp = if (x - 240.0).hypot(y - 135.0) < 70.0 && n % 2 == 1 { 6.0 } else { 1.0 };
            let light = (0.3 + 0.4 * noise(x / 9.0, y / 9.0)) * grain * lamp;
            (if x < 1.0 && y < 1.0 { f32::NAN } else { light }, [0.0, 0.0])
        };
        let (got, corrected) = card.frame(&scene, |f| f.reset = n == 0);
        assert_eq!(corrected, n > 0);
        assert_eq!(changed(&got, &scene), (0, 0.0), "frame {n}");
    }
}

#[test]
fn a_camera_that_pans_makes_no_false_motion() {
    // The ground nearer the camera, lower down, goes faster; the second time a lamp on it flickers.
    let speed = |y: f32| 5.0 + y / 20.0;
    for lamp in [false, true] {
        let mut card = Card::new([1.0, 1.0]);
        for n in 0..4u32 {
            let scene = |x: f32, y: f32| {
                let at = x - speed(y) * n as f32;
                let lit = lamp && n % 2 == 1 && (at - 200.0).hypot(y - 135.0) < 60.0;
                ((0.3 + 0.4 * noise(at / 12.0, y / 12.0)) * if lit { 5.0 } else { 1.0 }, [-speed(y), 0.0])
            };
            let (got, _) = card.frame(&scene, |f| f.reset = n == 0);
            let (count, most) = changed(&got, &scene);
            println!("lamp {lamp}, frame {n}: {count} of {} vectors changed, the most by {most} px", W * H);
            // With the lamp, its outline may take the vector of ground a few rows away.
            assert!(count * if lamp { 100 } else { 1000 } <= W * H, "lamp {lamp}, frame {n}: {count}, {most} px");
        }
    }
}

#[test]
fn without_a_frame_before_or_something_to_read_the_vectors_stay_the_titles() {
    let mut card = Card::new([1.0, 1.0]);
    let scenes = [0.0, 1.0, 2.0, 3.0].map(|n| walker(n, STEP, 0.0, 1.0, SHORT));
    card.frame(&scenes[0], |f| f.reset = true);
    let mut stays = |scene: usize, change: fn(&mut Frame), why: &str| {
        let (got, corrected) = card.frame(&scenes[scene], change);
        assert!(!corrected, "{why}");
        assert_eq!(changed(&got, &scenes[scene]).0, 0, "{why}");
    };
    stays(1, |f| f.reset = true, "a cut");
    stays(2, |f| f.render = [W - 8, H - 4], "a new render size");
    stays(1, |_| (), "the size before again");
    stays(2, |f| f.color = None, "no colour");
    stays(3, |_| (), "the first after a frame without it");
    stays(2, |f| f.vectors_at_output = true, "vectors of the output's size");
    stays(2, |f| f.render = [W + 1, H], "a render size larger than the textures");
    stays(0, |_| (), "the first after them");
    let (got, corrected) = card.frame(&scenes[1], |_| ());
    assert!(corrected && changed(&got, &scenes[1]).0 > 500, "it runs again after all that");
    release();
    let (got, corrected) = card.frame(&scenes[2], |_| ());
    assert!(!corrected && changed(&got, &scenes[2]).0 == 0, "its textures were let go");
}

#[test]
fn a_pass_that_does_not_compile_says_which() {
    let host = crate::host::host().expect("a D3D12 device");
    let broken = |pass: u32| if pass == 1 { "nonsense".to_owned() } else { source(pass) };
    let why = Pass::new(&host.device, broken).err().expect("no pass");
    assert!(why.contains("pass 1 did not compile"), "{why}");
    assert!(Pass::new(&host.device, source).is_ok());
}

#[test]
fn it_runs_only_with_a_generator_and_the_variable_wins() {
    assert!(!wanted(false, true));
    for off in ["0", "off", " OFF ", "false", "no"] {
        assert_eq!(asked_from(Some(off)), Asked::Nobodys, "{off}");
    }
    for on in ["1", "on", "true", " Yes"] {
        assert_eq!(asked_from(Some(on)), Asked::Amds, "{on}");
    }
    assert_eq!(asked_from(Some(" All ")), Asked::All);
    for neither in [None, Some(""), Some("maybe")] {
        assert_eq!(asked_from(neither), if ON_BY_DEFAULT { Asked::Amds } else { Asked::Nobodys });
    }
}

#[test]
fn a_generator_it_was_not_measured_with_keeps_the_titles_vectors_unless_all_are_asked_for() {
    for (whose, amds, others) in [(Asked::Nobodys, false, false), (Asked::Amds, true, false), (Asked::All, true, true)] {
        assert_eq!((corrects(whose, true), corrects(whose, false)), (amds, others), "{whose:?}");
    }
}

#[test]
fn the_luminance_of_the_dispatch_before_is_taken_and_no_other() {
    let at = |dispatch, frame, presented| At { dispatch, frame, presented };
    let (size, last) = ([W, H], at(7, 100, 90));
    let holds = |now| history_holds(Some((last, size)), now, size, false);
    assert!(holds(at(8, 101, 91)));
    // The title's next frame begins, or its last is presented, on another thread: before this dispatch or after it.
    for (frame, presented) in [(100, 91), (102, 91), (101, 90), (102, 92), (101, 92)] {
        assert!(holds(at(8, frame, presented)), "frame {frame}, present {presented}");
    }
    assert!(!holds(at(8, 100, 90)), "a second dispatch of one frame");
    assert!(!holds(at(9, 101, 91)), "one in between that left nothing");
    assert!(!holds(at(8, 103, 93)), "a pause without dispatches");
    assert!(!holds(at(8, 99, 91)) && !holds(last));
    assert!(!history_holds(Some((last, size)), at(8, 101, 91), size, true), "a cut");
    assert!(!history_holds(Some((last, size)), at(8, 101, 91), [W, H - 2], false), "a new size");
    assert!(!history_holds(None, at(8, 101, 91), size, false));
}

#[test]
fn only_what_it_can_read_and_write_is_taken() {
    assert_eq!(writable(DXGI_FORMAT_R16G16_TYPELESS), Some(DXGI_FORMAT_R16G16_FLOAT));
    assert_eq!(writable(DXGI_FORMAT_R32G32_FLOAT), Some(DXGI_FORMAT_R32G32_FLOAT));
    assert_eq!(writable(DXGI_FORMAT_R16G16B16A16_FLOAT), None);
    assert_eq!(writable(DXGI_FORMAT_R16G16_SINT), None);
    assert_eq!(color_format(DXGI_FORMAT_R16G16B16A16_TYPELESS), Some(DXGI_FORMAT_R16G16B16A16_FLOAT));
    assert_eq!(color_format(DXGI_FORMAT_R11G11B10_FLOAT), Some(DXGI_FORMAT_R11G11B10_FLOAT));
    assert_eq!(color_format(DXGI_FORMAT_R32_FLOAT), None);
    assert_eq!(color_format(DXGI_FORMAT_R16G16B16A16_UINT), None);
    assert_eq!(CONSTANTS, 9);
}

/// The offset of the picture that a temporal upscaler asks of every frame, in render pixels (Halton 2, 3).
fn jitter(n: u32) -> [f32; 2] {
    let halton = |mut i: u32, base: u32| {
        let (mut f, mut r) = (1.0f32, 0.0f32);
        while i > 0 {
            f /= base as f32;
            r += f * (i % base) as f32;
            i /= base;
        }
        r - 0.5
    };
    [halton(n % 16 + 1, 2), halton(n % 16 + 1, 3)]
}

/// Eight frames of `scene` as they are, with the picture off its place by [`jitter`], and with the pass told of it: the
/// share, in per cent, of the pixels `is` gives a vector that have it (that do not, with `wrong`). The scene's edges lie
/// between pixels, where an offset shows.
fn as_the_upscaler_gets_it(
    what: &str,
    scene: &dyn Fn(f32, f32, f32) -> (f32, [f32; 2]),
    is: &dyn Fn(f32, f32, f32) -> Option<[f32; 2]>,
    wrong: bool,
) -> [f32; 3] {
    [(false, false), (true, false), (true, true)].map(|(off, told)| {
        let mut card = Card::new([1.0, 1.0]);
        let (mut hit, mut of) = (0, 0);
        for n in 0..8u32 {
            let [jx, jy] = if off { jitter(n) } else { [0.0; 2] };
            let (got, _) = card.frame(&|x, y| scene(n as f32, x - jx + 0.37, y - jy + 0.21), |f| {
                f.reset = n == 0;
                f.jitter = if told { [jx, jy] } else { [0.0; 2] };
            });
            for (i, got) in got.iter().enumerate().filter(|_| n > 0) {
                let (x, y) = ((i as u32 % W) as f32 + 0.5, (i as u32 / W) as f32 + 0.5);
                if let Some(want) = is(n as f32, x, y) {
                    of += 1;
                    hit += u32::from(near(*got, want) != wrong);
                }
            }
        }
        let share = 100.0 * hit as f32 / of.max(1) as f32;
        println!("{what}, picture off its place {off}, told {told}: {hit} of {of} ({share:.2} %)");
        share
    })
}

#[test]
fn a_shadow_is_followed_in_a_picture_with_the_upscalers_offset() {
    for (walk, least) in [(4.0, 90.0), (14.0, 98.0)] {
        let [_, _, told] = as_the_upscaler_gets_it(
            &format!("edges of a shadow that goes {walk} px"),
            &|n, x, y| walker(n, walk, 0.0, 1.0, SHORT)(x, y),
            &|n, x, y| {
                let (was, is) = (shadow(n - 1.0, walk, SHORT), shadow(n, walk, SHORT));
                let of = |a, b| inside(x, y, a, -1.0) && !inside(x, y, b, 1.0);
                (of(is, was) || of(was, is)).then_some([-walk, 0.0])
            },
            false,
        );
        assert!(told >= least, "{walk} px: {told} % of the shadow's edges go with the body");
    }
    // The camera goes sideways past posts: the paving between them keeps its own vector.
    let paving = |x: f32, y: f32| if (x / 24.0).floor() as i32 % 2 == (y / 18.0).floor() as i32 % 2 { 0.04 } else { 1.0 };
    let [_, _, told] = as_the_upscaler_gets_it(
        "paving behind posts that gets their vector",
        &|n, x, y| {
            let post = (x - 14.0 * n).rem_euclid(120.0) < 14.0;
            if post { (0.3, [-14.0, 0.0]) } else { (paving(x - 5.0 * n, y), [-5.0, 0.0]) }
        },
        &|n, x, _| ((x - 14.0 * n + 24.0).rem_euclid(120.0) > 62.0).then_some([-5.0, 0.0]),
        true,
    );
    assert!(told < 0.2, "{told} % of the paving goes with the posts");
}

#[test]
fn the_offset_is_the_last_pictures_less_this_ones() {
    assert_eq!((offset(0.25, -0.5), offset(-0.25, 0.0)), (0.75, -0.25));
    assert_eq!((offset(f32::NAN, 0.1), offset(0.1, f32::INFINITY), offset(300.0, 0.0)), (0.0, 0.0, 0.0));
}
