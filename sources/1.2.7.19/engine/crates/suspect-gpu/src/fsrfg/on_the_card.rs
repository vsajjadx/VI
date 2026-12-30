// SPDX-License-Identifier: GPL-3.0-or-later
//! What AMD's runtime makes of a moving shadow and of a drive, on this PC's card and off the screen: scenes drawn here, so
//! that the true picture half way between two of the title's is known. They need the runtime (`SUSPECT_FSR_PATH`) and are
//! run by name: `cargo test -p suspect-gpu --lib -- --ignored --nocapture fsrfg::on_the_card`.
//!
//! `SUSPECT_TEST_SCENES` and `SUSPECT_TEST_GIVEN` (names, with commas) pick some of them, `SUSPECT_TEST_PICTURES` is a folder
//! for the pictures, and `SUSPECT_TEST_SHADOW_HLSL` a file read in place of `shadowmotion.hlsl`. `SUSPECT_TEST_FILMED` is a
//! folder of more scenes, each a folder of files ([`Filmed`]). With `SUSPECT_TEST_ZOOM=2` all is at twice the size, 1280x720
//! before the upscaler and 1920x1080 shown. `SUSPECT_TEST_CAMERA=still` tells the runtime of a camera that never moves, as up
//! to 2.3.0; with 3.1.6 the pictures of the drives are as good with either.
//!
//! `what_the_shadow_passes_cost` measures the card's time in `crate::shadowmotion`, without AMD's runtime.

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::*;
use crate::host::{HostList, transition};

/// The size scenes and the places in them are given in.
const W: u32 = 960;
const H: u32 = 540;
/// The pictures' size, times [`zoom`] that.
fn shown() -> [u32; 2] {
    [W, H].map(|v| v * zoom())
}
/// The inputs' size, at the upscaler's "quality" (two thirds).
fn rendered() -> [u32; 2] {
    [W, H].map(|v| v * 2 / 3 * zoom())
}
/// Pixels of a picture to one of a scene's (`SUSPECT_TEST_ZOOM`).
fn zoom() -> u32 {
    static ZOOM: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *ZOOM.get_or_init(|| std::env::var("SUSPECT_TEST_ZOOM").ok().and_then(|n| n.parse().ok()).unwrap_or(1).clamp(1, 4))
}
const REST: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
/// The title's frames given before the picture that is measured is made (`SUSPECT_TEST_FRAMES`). In the ten after a reset
/// the runtime goes by the vectors alone and leaves its optical flow out: with fewer than 11 that is what is measured.
fn frames() -> u32 {
    static FRAMES: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *FRAMES.get_or_init(|| std::env::var("SUSPECT_TEST_FRAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(13))
}
/// The time of the picture that is measured, in frames of the title.
fn half_way() -> f32 {
    frames() as f32 - 1.5
}
/// What is left of the light in the shadow.
const DARK: f32 = 0.4;
/// The near plane of the depth given.
const NEAR: f32 = 0.1;

fn half(v: f32) -> u16 {
    let b = v.to_bits();
    let (sign, exponent) = ((b >> 16) as u16 & 0x8000, (b >> 23 & 255) as i32 - 112);
    if exponent <= 0 { sign } else { sign | ((exponent.min(30) as u16) << 10) | ((b >> 13) as u16 & 0x3FF) }
}

fn grain(x: i64, y: i64) -> f32 {
    let mut h = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFFFF) as f32 / 65535.0
}

fn noise(x: f32, y: f32) -> f32 {
    let at = |x: f32, y: f32| grain(x as i64, y as i64);
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (x - i, y - j);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    mix(mix(at(i, j), at(i + 1.0, j), u), mix(at(i, j + 1.0), at(i + 1.0, j + 1.0), u), v)
}

/// The offset of the picture an upscaler asks of a frame, in render pixels (Halton 2, 3).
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

/// How the vectors and the depth of the shadow are given.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Given {
    /// As the title gives them: the ground's.
    Title,
    /// The body's vector where the shadow came or went (what `crate::shadowmotion` does at its best).
    Edges,
    /// As the title gives them, and then `crate::shadowmotion`'s own passes over them.
    Found,
}

type Rect = [f32; 4];

fn inside(x: f32, y: f32, [left, top, right, bottom]: Rect) -> bool {
    x > left && x < right && y > top && y < bottom
}

/// A scene: times are in frames of the title, places and moves in pixels of a picture of [`W`] by [`H`].
trait World: Sync {
    fn light(&self, n: f32, x: f32, y: f32) -> f32;
    /// The depth (reversed) and the move to the last frame, as the title gives them.
    fn input(&self, n: f32, x: f32, y: f32) -> (f32, [f32; 2]);
    /// The move of what casts the shadow, where one came to or left that place of the ground since the last frame.
    fn caster(&self, n: f32, x: f32, y: f32) -> Option<[f32; 2]>;
    /// How much the light of a pixel changes by itself from frame to frame before the upscaler.
    fn grain(&self) -> f32 {
        0.0
    }
    /// What the light before the upscaler is multiplied by in a frame, as with a pre-exposure; the pictures shown are not.
    fn exposure(&self, _n: u32) -> f32 {
        1.0
    }
    /// The camera of a frame in the world: its place, and which way its right and its forward are.
    fn camera(&self, _n: f32) -> [[f32; 3]; 3] {
        STILL
    }
    /// The places that are measured.
    fn watched(&self) -> Vec<(&'static str, Rect)>;
}

/// A camera that does not move: what the title's frames were given with up to 2.3.0 (`SUSPECT_FG_CAMERA=projection`).
const STILL: [[f32; 3]; 3] = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

/// A body before a flat ground, and its shadow.
#[derive(Clone, Copy)]
struct Flat {
    /// What the body and the ground move by in a frame, to the right.
    walk: f32,
    scroll: f32,
    /// How strong the ground's own pattern is.
    texture: f32,
    /// Slabs of two shades, this far apart.
    slabs: f32,
    /// The pixels over which the shadow's edge fades.
    soft: f32,
    grain: f32,
    /// The body has an arm that swings and whose light changes as it goes; or the ground mirrored in it.
    arm: bool,
    mirror: bool,
    /// The body's shadow is there.
    casts: bool,
    /// What the exposure before the upscaler goes up by in a frame.
    gain: f32,
}

const FLAT: Flat = Flat {
    walk: 0.0,
    scroll: 0.0,
    texture: 0.05,
    slabs: 0.0,
    soft: 0.0,
    grain: 0.0,
    arm: false,
    mirror: false,
    casts: true,
    gain: 1.0,
};
/// What the arm moves by in a frame against the body.
const SWING: f32 = 9.0;

impl Flat {
    fn body(&self, n: f32) -> Rect {
        let at = 380.0 + self.walk * n;
        [at, 120.0, at + 160.0, 260.0]
    }
    fn shadow(&self, n: f32) -> Rect {
        let at = 340.0 + self.walk * n;
        [at, 262.0, at + 240.0, 340.0]
    }
    fn arm_at(&self, n: f32) -> Option<Rect> {
        let at = self.body(n)[0] - 125.0 + SWING * n;
        self.arm.then_some([at, 150.0, at + 18.0, 240.0])
    }
    fn ground(&self, n: f32, x: f32, y: f32) -> f32 {
        let at = x - self.scroll * n + 4000.0;
        let slab = if ((at / 42.0).floor() + (y / 26.0).floor()) as i64 % 2 == 0 { 0.5 } else { -0.5 };
        let joint = if self.slabs > 0.0 && (at.rem_euclid(42.0) < 3.0 || y.rem_euclid(26.0) < 3.0) { -0.6 * self.slabs } else { 0.0 };
        let fine = self.texture * (noise(at / 5.0, y / 5.0) - 0.5);
        (0.55 + fine + 0.1 * (noise(at / 60.0, y / 60.0) - 0.5) + self.slabs * slab + joint).max(0.03)
    }
    /// How much of the light the shadow takes at a place, 0 to 1.
    fn shade(&self, n: f32, x: f32, y: f32) -> f32 {
        let [left, top, right, bottom] = self.shadow(n);
        let deep = (x - left).min(right - x).min(y - top).min(bottom - y);
        match (self.casts, self.soft) {
            (false, _) => 0.0,
            (_, 0.0) => f32::from(u8::from(deep > 0.0)),
            (_, soft) => (deep / soft + 0.5).clamp(0.0, 1.0),
        }
    }
}

impl World for Flat {
    fn light(&self, n: f32, x: f32, y: f32) -> f32 {
        if let Some(arm) = self.arm_at(n).filter(|arm| inside(x, y, *arm)) {
            return (0.12 + 0.3 * noise((x - arm[0] + 900.0) / 7.0, y / 7.0)) * (1.0 + 0.5 * (n * 2.1 + y / 23.0).sin());
        }
        if inside(x, y, self.body(n)) {
            let own = 0.15 + 0.5 * noise((x - self.walk * n + 4000.0) / 8.0, y / 8.0);
            return if self.mirror { 0.3 * own + 0.7 * self.ground(n, x, 520.0 - y) } else { own };
        }
        self.ground(n, x, y) * (1.0 - (1.0 - DARK) * self.shade(n, x, y))
    }
    fn input(&self, n: f32, x: f32, y: f32) -> (f32, [f32; 2]) {
        if self.arm_at(n).is_some_and(|arm| inside(x, y, arm)) {
            (0.0068, [-self.walk - SWING, 0.0])
        } else if inside(x, y, self.body(n)) {
            (0.0067, [-self.walk, 0.0])
        } else {
            (0.005, [-self.scroll, 0.0])
        }
    }
    fn caster(&self, n: f32, x: f32, y: f32) -> Option<[f32; 2]> {
        let on_ground = !inside(x, y, self.body(n)) && !self.arm_at(n).is_some_and(|arm| inside(x, y, arm));
        let changed = (self.shade(n, x, y) - self.shade(n - 1.0, x - self.scroll, y)).abs() > 0.02;
        (on_ground && changed).then_some([-self.walk, 0.0])
    }
    fn grain(&self) -> f32 {
        self.grain
    }
    fn exposure(&self, n: u32) -> f32 {
        if self.gain == 1.0 { 1.0 } else { 0.2 * self.gain.powi(n as i32) }
    }
    fn watched(&self) -> Vec<(&'static str, Rect)> {
        let ([bl, bt, br, bb], [sl, st, sr, sb]) = (self.body(half_way()), self.shadow(half_way()));
        let around = (self.scroll - self.walk).abs() / 2.0 + 6.0;
        let left = self.arm_at(half_way()).map_or(bl, |arm| arm[0] - 12.0);
        vec![
            ("shadow", [sl - around, st, sr + around, sb]),
            ("body", [left, bt, br, bb]),
            ("ground", [40.0, 380.0, 920.0, 520.0]),
        ]
    }
}

/// A drive: the camera follows a car along a road between two walls.
#[derive(Clone, Copy)]
struct Drive {
    /// Metres a frame, and radians the camera turns to the right in one.
    speed: f32,
    turn: f32,
    /// How bright the marks and joints of the road are against it.
    marks: f32,
    grain: f32,
    /// How high the camera is and how far off the car's back, in metres.
    eye: f32,
    car: f32,
    /// The shadow under the car, in metres on the road from the camera's place.
    under: Rect,
    /// The metres over which its edge fades.
    soft: f32,
    /// All of it lies in the shade of something else: no shadow of the car's own, and little light.
    shade: bool,
    /// White lines across the road, as at a crossing.
    lines: bool,
}

const DRIVE: Drive =
    Drive { speed: 0.55, turn: 0.0, marks: 0.45, grain: 0.0, eye: 1.6, car: 6.0, under: [-1.25, 5.5, 1.05, 10.4], soft: 0.0, shade: false, lines: false };
const DRIVE_TURNING: Drive = Drive { turn: 0.05, grain: 0.1, ..DRIVE };
/// As the game shows it with the sun high: the car's back is low in the picture and of its shadow a strip looks out from under
/// it, 19 pixels high, while the road there goes by 25 in a frame at 30 km/h and 75 at 90.
const DRIVE_NEAR: Drive = Drive { eye: 2.3, car: 4.7, under: [-0.95, 4.95, 0.9, 9.0], soft: 0.06, grain: 0.1, ..DRIVE };

const FOCAL: f32 = 620.0;
const HORIZON: f32 = 230.0;
const WALL: f32 = 6.5;
/// The car's back is as wide on either side, and goes from this height to that one.
const CAR_HALF: f32 = 0.95;
const CAR_LOW: f32 = 0.32;
const CAR_TOP: f32 = 1.45;

enum Hit {
    Car(f32, f32),
    Road(f32, f32),
    Wall(f32, f32, f32),
    Sky(f32),
}

impl Drive {
    /// What a pixel of frame `n` shows, in metres from the camera's place, along the road.
    fn hit(&self, n: f32, x: f32, y: f32) -> Hit {
        // The car turns with the camera; the road and the walls do not.
        let car = [(x - W as f32 / 2.0) * self.car / FOCAL, self.eye - (y - HORIZON) * self.car / FOCAL];
        if car[0].abs() < CAR_HALF && car[1] > CAR_LOW && car[1] < CAR_TOP {
            return Hit::Car(car[0], car[1]);
        }
        let (sin, cos) = (self.turn * (n - half_way())).sin_cos();
        let ahead = [(x - W as f32 / 2.0) / FOCAL, 1.0];
        let way = [ahead[0] * cos + sin, cos - ahead[0] * sin];
        let down = (y - HORIZON) / FOCAL;
        let road = if down > 1e-4 { self.eye / down } else { f32::MAX };
        let wall = if way[0].abs() > 1e-4 { WALL / way[0].abs() } else { f32::MAX };
        if road.min(wall) > 400.0 {
            Hit::Sky((x + self.turn * (n - half_way()) * FOCAL) / 90.0 + y / 40.0)
        } else if road <= wall {
            Hit::Road(way[0] * road, way[1] * road)
        } else {
            Hit::Wall(way[0].signum() * WALL, self.eye - down * wall, way[1] * wall)
        }
    }
    /// Where frame `n` shows a place that lies there from the camera's place, and how far off.
    fn seen(&self, n: f32, [x, up, ahead]: [f32; 3]) -> ([f32; 2], f32) {
        let (sin, cos) = (self.turn * (n - half_way())).sin_cos();
        let (side, far) = (x * cos - ahead * sin, x * sin + ahead * cos);
        ([W as f32 / 2.0 + side * FOCAL / far, HORIZON + (self.eye - up) * FOCAL / far], far)
    }
    /// How much of the light the shadow takes at a place of the road, 0 to 1.
    fn shaded(&self, n: f32, x: f32, ahead: f32) -> f32 {
        // The shadow goes with the car, which turns with the camera.
        let (sin, cos) = (self.turn * (n - half_way())).sin_cos();
        let ([left, near, right, far], x, ahead) = (self.under, x * cos - ahead * sin, x * sin + ahead * cos);
        let deep = (x - left).min(right - x).min(ahead - near).min(far - ahead);
        if self.soft == 0.0 { f32::from(u8::from(deep > 0.0)) } else { (deep / self.soft + 0.5).clamp(0.0, 1.0) }
    }
    fn road(&self, x: f32, z: f32) -> f32 {
        let line = (x.abs() - 1.9).abs() < 0.08 && z.rem_euclid(6.0) < 3.0 || (x.abs() - 5.6).abs() < 0.08;
        let joint = z.rem_euclid(4.0) < 0.1;
        let plain = 0.32 + 0.10 * (noise(x * 14.0 + 900.0, z * 14.0 + 900.0) - 0.5) + 0.08 * (noise(x * 1.3 + 90.0, z * 1.3 + 90.0) - 0.5);
        let across = self.lines && (z + 0.25 * x).rem_euclid(2.6) < 0.22;
        plain + if line || across { self.marks } else { 0.0 } - if joint { 0.3 * self.marks } else { 0.0 }
    }
}

impl World for Drive {
    fn light(&self, n: f32, x: f32, y: f32) -> f32 {
        let gone = self.speed * n;
        match self.hit(n, x, y) {
            Hit::Car(side, up) => {
                let lamp = side.abs() > 0.65 && (0.75..0.95).contains(&up);
                let glass = side.abs() < 0.75 && up > 1.05;
                let mirrored = 0.12 * noise(side * 6.0 + 50.0, gone * 0.9 + up * 5.0 + 50.0);
                if lamp { 0.85 } else if glass { 0.10 + 2.0 * mirrored } else { 0.42 + mirrored + 0.1 * (noise(side * 20.0 + 90.0, up * 20.0) - 0.5) }
            }
            Hit::Road(x, ahead) => {
                self.road(x, ahead + gone) * if self.shade { 0.3 } else { 1.0 - 0.75 * self.shaded(n, x, ahead) }
            }
            Hit::Wall(side, up, ahead) => {
                let z = ahead + gone;
                let post = z.rem_euclid(5.0) < 0.5;
                let bricks = 0.25 * (noise(z * 5.0 + 900.0, up * 9.0 + 90.0) - 0.5);
                if up > 4.0 { 0.75 } else if post { 0.18 } else { 0.5 + bricks + 0.04 * side.signum() }
            }
            Hit::Sky(at) => 0.8 + 0.1 * (noise(at + 90.0, at * 0.7 + 90.0) - 0.5),
        }
    }
    fn input(&self, n: f32, x: f32, y: f32) -> (f32, [f32; 2]) {
        let place = match self.hit(n, x, y) {
            Hit::Car(..) => return (NEAR / self.car, [0.0; 2]),
            Hit::Sky(_) => return (0.0, [self.turn * FOCAL, 0.0]),
            Hit::Road(x, ahead) => [x, 0.0, ahead],
            Hit::Wall(side, up, ahead) => [side, up, ahead],
        };
        let far = self.seen(n, place).1;
        let ([was_x, was_y], _) = self.seen(n - 1.0, [place[0], place[1], place[2] + self.speed]);
        (NEAR / far, [was_x - x, was_y - y])
    }
    fn caster(&self, n: f32, x: f32, y: f32) -> Option<[f32; 2]> {
        let Hit::Road(side, ahead) = self.hit(n, x, y) else { return None };
        if self.shade {
            return None;
        }
        ((self.shaded(n, side, ahead) - self.shaded(n - 1.0, side, ahead + self.speed)).abs() > 0.02).then_some([0.0; 2])
    }
    fn grain(&self) -> f32 {
        self.grain
    }
    fn camera(&self, n: f32) -> [[f32; 3]; 3] {
        let (sin, cos) = (self.turn * (n - half_way())).sin_cos();
        [[0.0, self.eye, self.speed * n], [cos, 0.0, -sin], [sin, 0.0, cos]]
    }
    fn watched(&self) -> Vec<(&'static str, Rect)> {
        let of = |far: f32, up: f32| HORIZON + (self.eye - up) * FOCAL / far;
        let (wide, car) = (CAR_HALF * FOCAL / self.car, self.car);
        let middle = W as f32 / 2.0;
        vec![
            ("shadow", [middle - 1.5 * wide, of(car, CAR_LOW), middle + 1.5 * wide, of(self.under[1] - 0.9, 0.0).min(H as f32)]),
            ("body", [middle - wide - 4.0, of(car, CAR_TOP) - 4.0, middle + wide + 4.0, of(car, CAR_LOW)]),
            ("beside the car", [middle - wide - 60.0, of(car, CAR_TOP), middle - wide, of(car, CAR_LOW)]),
            ("road", [120.0, 420.0, 840.0, 530.0]),
            ("walls", [0.0, 120.0, 260.0, 400.0]),
        ]
    }
}

/// `h` rows of `w` texels, drawn on some threads.
fn drawn<T: Copy + Default + Send>(w: u32, h: u32, texel: impl Fn(f32, f32) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); (w * h) as usize];
    std::thread::scope(|threads| {
        for (part, rows) in out.chunks_mut((w * h.div_ceil(6)) as usize).enumerate() {
            let texel = &texel;
            threads.spawn(move || {
                for (i, to) in rows.iter_mut().enumerate() {
                    let at = part as u32 * h.div_ceil(6) + i as u32 / w;
                    *to = texel((i as u32 % w) as f32 + 0.5, at as f32 + 0.5);
                }
            });
        }
    });
    out
}

/// What the title gives of a frame at the render size.
struct Inputs {
    /// The light before the upscaler, which `crate::shadowmotion` alone reads: empty without it.
    before: Vec<[u16; 4]>,
    depths: Vec<f32>,
    /// The move to the last frame, in render pixels.
    moves: Vec<[u16; 2]>,
}

fn gray(light: f32) -> [u16; 4] {
    let v = half(light.max(0.0));
    [v, v, v, half(1.0)]
}

/// Frame `n` of a scene drawn here, at a render size.
fn painted(scene: &dyn World, given: Given, n: u32, [w, h]: [u32; 2]) -> Inputs {
    let (at, [jx, jy], to_picture) = (n as f32, jitter(n), W as f32 / w as f32);
    let place = |x: f32, y: f32| ((x - jx) * to_picture, (y - jy) * to_picture);
    let before = |x: f32, y: f32| {
        let own = 1.0 + scene.grain() * 2.0 * (grain(x as i64 + 7919 * i64::from(n), y as i64 + 104_729) - 0.5);
        let (x, y) = place(x, y);
        gray(scene.light(at, x, y).max(0.0) * own * scene.exposure(n))
    };
    Inputs {
        before: if given == Given::Found { drawn(w, h, before) } else { Vec::new() },
        depths: drawn(w, h, |x, y| {
            let (x, y) = place(x, y);
            scene.input(at, x, y).0
        }),
        moves: drawn(w, h, |x, y| {
            let (x, y) = place(x, y);
            let caster = (given == Given::Edges).then(|| scene.caster(at, x, y)).flatten();
            caster.unwrap_or_else(|| scene.input(at, x, y).1).map(|v| half(v / to_picture))
        }),
    }
}

/// A scene's frames as the runtime gets them, and the true picture half way between the last two.
trait Film {
    fn frames(&self) -> u32;
    /// The picture of a frame, a byte of gray a pixel.
    fn shown(&self, n: u32) -> Vec<u8>;
    fn inputs(&self, n: u32, given: Given) -> Inputs;
    fn truth(&self) -> Vec<f32>;
    /// Whether it has the vectors for that.
    fn has(&self, _: Given) -> bool {
        true
    }
    /// As [`World::camera`].
    fn camera(&self, _n: u32) -> [[f32; 3]; 3] {
        STILL
    }
    /// The places that are measured.
    fn watched(&self) -> Vec<(String, Rect)>;
}

/// A scene drawn here.
struct Painted(Box<dyn World>);

impl Film for Painted {
    fn frames(&self) -> u32 {
        frames()
    }
    fn shown(&self, n: u32) -> Vec<u8> {
        let ([w, h], by) = (shown(), zoom() as f32);
        drawn(w, h, |x, y| (self.0.light(n as f32, x / by, y / by).clamp(0.0, 1.0) * 255.0 + 0.5) as u8)
    }
    fn inputs(&self, n: u32, given: Given) -> Inputs {
        painted(self.0.as_ref(), given, n, rendered())
    }
    fn truth(&self) -> Vec<f32> {
        let ([w, h], by) = (shown(), zoom() as f32);
        drawn(w, h, |x, y| self.0.light(half_way(), x / by, y / by).clamp(0.0, 1.0))
    }
    fn camera(&self, n: u32) -> [[f32; 3]; 3] {
        if std::env::var("SUSPECT_TEST_CAMERA").is_ok_and(|how| how == "still") { STILL } else { self.0.camera(n as f32) }
    }
    fn watched(&self) -> Vec<(String, Rect)> {
        self.0.watched().into_iter().map(|(place, rect)| (place.to_owned(), rect)).collect()
    }
}

/// The frames of a scene in files.
const FILMED: u32 = 13;

/// A scene in a folder of files without headers, little-endian, row by row. For each frame `NN` from 00 to 12: `pic-NN.u8`,
/// the picture presented (a byte of gray a pixel, [`shown`]); and at the render size ([`rendered`]) `before-NN.f32`, the light before
/// the upscaler, `depth-NN.f32`, reversed and without an end, and `move-NN.f32`, the move to the last frame as the title gives
/// it (x and y, in render pixels), all three with [`jitter`]'s offset. `edges-NN.f32` is `move-NN.f32` with the vectors a
/// shadow should have; without it there is no [`Given::Edges`]. `true.u8` is the true picture half way between the last two,
/// and `lugares.txt` has a line for each place measured: `name;left;top;right;bottom`, in pixels of a picture of W x H.
struct Filmed {
    folder: std::path::PathBuf,
    edges: bool,
    watched: Vec<(String, Rect)>,
}

impl Filmed {
    /// The scene, every file of it read once, or what is wrong with it.
    fn open(folder: &std::path::Path) -> Result<Filmed, String> {
        let list = folder.join("lugares.txt");
        let text = std::fs::read_to_string(&list).map_err(|e| format!("{} could not be read ({e})", list.display()))?;
        let mut watched = Vec::new();
        for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
            let parts: Vec<&str> = line.split(';').map(str::trim).collect();
            let sides: Vec<f32> = parts.iter().skip(1).filter_map(|side| side.parse().ok()).collect();
            let some = |from: f32, to: f32, of: u32| (from.max(0.0) as u32) < (to as u32).min(of);
            match (&parts[..], &sides[..]) {
                (&[name, _, _, _, _], &[left, top, right, bottom]) if some(left, right, W) && some(top, bottom, H) => {
                    watched.push((name.to_owned(), [left, top, right, bottom]));
                }
                _ => {
                    let line = format!("{}, line {}: \"{line}\"", list.display(), i + 1);
                    return Err(format!("{line} is no name;left;top;right;bottom of a place in a picture of {W}x{H}"));
                }
            }
        }
        if watched.is_empty() {
            return Err(format!("{} names no place", list.display()));
        }
        let edges = (0..FILMED).any(|n| folder.join(format!("edges-{n:02}.f32")).exists());
        let film = Filmed { folder: folder.to_owned(), edges, watched };
        let mut wrong = Vec::new();
        let pixels = shown()[0] * shown()[1];
        for n in 0..FILMED {
            wrong.extend(film.bytes(&format!("pic-{n:02}.u8"), pixels).err());
            for (name, channels) in [("before", 1), ("depth", 1), ("move", 2)].into_iter().chain(edges.then_some(("edges", 2))) {
                wrong.extend(film.floats(name, n, channels).err());
            }
        }
        wrong.extend(film.bytes("true.u8", pixels).err());
        match &wrong[..] {
            [] => Ok(film),
            [only] => Err(only.clone()),
            [first, others @ ..] => Err(format!("{first}; and {} more of its files are missing or wrong", others.len())),
        }
    }
    fn bytes(&self, name: &str, size: u32) -> Result<Vec<u8>, String> {
        let file = self.folder.join(name);
        let data = std::fs::read(&file).map_err(|e| format!("{} could not be read ({e})", file.display()))?;
        if data.len() != size as usize {
            return Err(format!("{} has {} bytes and should have {size}", file.display(), data.len()));
        }
        Ok(data)
    }
    fn floats(&self, name: &str, n: u32, channels: u32) -> Result<Vec<f32>, String> {
        let file = format!("{name}-{n:02}.f32");
        let data = self.bytes(&file, rendered()[0] * rendered()[1] * channels * 4)?;
        let values: Vec<f32> = data.chunks_exact(4).map(|v| f32::from_le_bytes([v[0], v[1], v[2], v[3]])).collect();
        match values.iter().position(|v| !v.is_finite()) {
            Some(at) => Err(format!("{}: its value {at} is {}", self.folder.join(file).display(), values[at])),
            None => Ok(values),
        }
    }
}

impl Film for Filmed {
    fn frames(&self) -> u32 {
        FILMED
    }
    fn shown(&self, n: u32) -> Vec<u8> {
        self.bytes(&format!("pic-{n:02}.u8"), shown()[0] * shown()[1]).unwrap_or_else(|e| panic!("{e}"))
    }
    fn inputs(&self, n: u32, given: Given) -> Inputs {
        let read = |name: &str, channels: u32| self.floats(name, n, channels).unwrap_or_else(|e| panic!("{e}"));
        let moves = read(if given == Given::Edges { "edges" } else { "move" }, 2);
        Inputs {
            before: if given == Given::Found { read("before", 1).into_iter().map(gray).collect() } else { Vec::new() },
            depths: read("depth", 1),
            moves: moves.chunks_exact(2).map(|v| [half(v[0]), half(v[1])]).collect(),
        }
    }
    fn truth(&self) -> Vec<f32> {
        let truth = self.bytes("true.u8", shown()[0] * shown()[1]).unwrap_or_else(|e| panic!("{e}"));
        truth.into_iter().map(|v| f32::from(v) / 255.0).collect()
    }
    fn has(&self, given: Given) -> bool {
        given != Given::Edges || self.edges
    }
    fn watched(&self) -> Vec<(String, Rect)> {
        self.watched.clone()
    }
}

fn texture(format: DXGI_FORMAT, w: u32, h: u32, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(w),
        Height: h,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    crate::dlssfg::texture(&desc, state).expect("a texture")
}

fn bytes<T: Copy>(of: &[T]) -> &[u8] {
    // SAFETY: plain numbers without gaps, read as the bytes they are.
    unsafe { std::slice::from_raw_parts(of.as_ptr().cast(), size_of_val(of)) }
}

/// Records the copy of `texels`, row by row, into a texture in its state of rest. `uploads` keeps what the copy reads until
/// the list has run.
fn upload(list: &HostList, target: &ID3D12Resource, texels: &[u8], uploads: &mut Vec<ID3D12Resource>) {
    let host = crate::host::host().expect("a D3D12 device");
    // SAFETY: a live resource.
    let desc = unsafe { target.GetDesc() };
    let (w, h) = (desc.Width as u32, desc.Height);
    let row = texels.len() / h as usize;
    let pitch = row.next_multiple_of(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT as usize);
    let (upload, data) = host.upload_buffer(crate::hostmem::Pool::Upload, (pitch * h as usize) as u64).unwrap();
    for y in 0..h as usize {
        // SAFETY: inside the buffer of `h` rows of `pitch` bytes, a row's texels no longer than that.
        unsafe { data.add(y * pitch).copy_from_nonoverlapping(texels[y * row..].as_ptr(), row) };
    }
    let from = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer the location never releases.
        pResource: unsafe { std::mem::transmute_copy(&upload) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: desc.Format, Width: w, Height: h, Depth: 1, RowPitch: pitch as u32 },
            },
        },
    };
    let to = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as above.
        pResource: unsafe { std::mem::transmute_copy(target) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    };
    // SAFETY: an open list and live resources, the texture in its state of rest.
    unsafe {
        list.list.ResourceBarrier(&[transition(target, REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
        list.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        list.list.ResourceBarrier(&[transition(target, D3D12_RESOURCE_STATE_COPY_DEST, REST)]);
    }
    uploads.push(upload);
}

/// The texels, of so many bytes, of a texture in `state`, row by row.
fn read(texture: &ID3D12Resource, state: D3D12_RESOURCE_STATES, texel: usize) -> Vec<u8> {
    let host = crate::host::host().expect("a D3D12 device");
    let list = host.new_list().unwrap();
    // SAFETY: an open list and a live texture, taken from its state and back to it.
    let (buffer, footprint) = unsafe {
        list.list.ResourceBarrier(&[transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        let back = crate::capture::read_back(&host.device, &list.list, texture).unwrap();
        list.list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
        back
    };
    list.close();
    host.execute(&[&list]);
    let (footprint, mut out) = (footprint.Footprint, Vec::new());
    // SAFETY: the copy finished; the mapping spans the footprint's rows.
    unsafe {
        let mut data = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut data)).unwrap();
        for y in 0..footprint.Height as usize {
            let row = data.cast::<u8>().add(footprint.RowPitch as usize * y);
            out.extend_from_slice(std::slice::from_raw_parts(row, footprint.Width as usize * texel));
        }
        buffer.Unmap(0, None);
    }
    out
}

/// The textures of [`Inputs`].
struct Textures {
    size: [u32; 2],
    color: ID3D12Resource,
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
}

impl Textures {
    fn new(size: [u32; 2]) -> Textures {
        let make = |format| texture(format, size[0], size[1], REST);
        Textures {
            size,
            color: make(DXGI_FORMAT_R16G16B16A16_FLOAT),
            depth: make(DXGI_FORMAT_R32_FLOAT),
            vectors: make(DXGI_FORMAT_R16G16_FLOAT),
        }
    }
    fn fill(&self, list: &HostList, inputs: &Inputs, uploads: &mut Vec<ID3D12Resource>) {
        upload(list, &self.depth, bytes(&inputs.depths), uploads);
        upload(list, &self.vectors, bytes(&inputs.moves), uploads);
        if !inputs.before.is_empty() {
            upload(list, &self.color, bytes(&inputs.before), uploads);
        }
    }
    /// `crate::shadowmotion`'s passes over the vectors of frame `n`; a `first` frame has none before it.
    fn correct(&self, list: &HostList, n: u32, first: bool) {
        static DISPATCH: AtomicU64 = AtomicU64::new(1_000_000);
        let by = if first { 100 } else { 1 };
        let now = DISPATCH.fetch_add(by, Relaxed) + by;
        let corrected = crate::shadowmotion::record(
            list,
            &mut crate::draw::State::default(),
            &crate::shadowmotion::Frame {
                color: Some(&self.color),
                vectors: &self.vectors,
                vectors_scale: [1.0; 2],
                vectors_at_output: false,
                depth: Some(&self.depth),
                depth_inverted: true,
                render: self.size,
                reset: first,
                jitter: jitter(n),
                now: crate::shadowmotion::At { dispatch: now, frame: now, presented: now },
            },
        );
        assert_eq!(corrected, !first, "frame {n}");
    }
}

/// What a frame leaves `crate::shadowmotion` for the next is one for the program: one test at a time.
static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The generated picture between the title's last two frames, as light, row by row.
fn generated(film: &dyn Film, given: Given) -> Vec<f32> {
    let host = crate::host::host().expect("a D3D12 device (its runtime beside the program, in D3D12\\)");
    ffx::prepare(ffx::Library::Amd).expect("AMD's runtime (SUSPECT_FSR_PATH)");
    let format = DXGI_FORMAT_R8G8B8A8_UNORM;
    let (size, render) = (shown(), rendered());
    let context = Context::make(ffx::Library::Amd, size, format, render, flags(true, false, false, format)).expect("a context");
    let picture = texture(format, size[0], size[1], REST);
    let output = texture(format, size[0], size[1], D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
    let textures = Textures::new(render);
    for n in 0..film.frames() {
        let list = host.new_list().unwrap();
        let mut uploads = Vec::new();
        let shown: Vec<u32> = film.shown(n).iter().map(|v| u32::from(*v) * 0x01_0101 | 0xFF00_0000).collect();
        upload(&list, &picture, bytes(&shown), &mut uploads);
        textures.fill(&list, &film.inputs(n, given), &mut uploads);
        if given == Given::Found {
            textures.correct(&list, n, n == 0);
        }
        let [position, right, forward] = film.camera(n);
        let frame = Frame {
            swap_chain: std::ptr::null_mut(),
            depth: &textures.depth,
            vectors: &textures.vectors,
            picture: &picture,
            output: &output,
            size,
            format,
            render,
            jitter: jitter(n),
            vectors_scale: [1.0; 2],
            planes: [NEAR, 5000.0],
            fov: 2.0 * (H as f32 / 2.0 / FOCAL).atan(),
            frame_ms: 38.0,
            reset: n == 0,
            position,
            up: [0.0, 1.0, 0.0],
            right,
            forward,
            hudless: None,
        };
        context.generate(&list.list, &frame).expect("a generated picture");
        list.close();
        host.execute(&[&list]);
        drop(uploads);
    }
    let out = read(&output, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, 4);
    out.chunks_exact(4).map(|texel| f32::from(texel[0]) / 255.0).collect()
}

fn picture_file(name: &str, out: &[f32]) {
    if let Ok(folder) = std::env::var("SUSPECT_TEST_PICTURES") {
        let [w, h] = shown();
        let mut file = format!("P5\n{w} {h}\n255\n").into_bytes();
        file.extend(out.iter().map(|v| (v * 255.0 + 0.5) as u8));
        std::fs::write(std::path::Path::new(&folder).join(format!("{name}.pgm")), file).unwrap();
    }
}

/// The mean error to the true picture and the pixels, in per cent, that are off by more than a tenth of the white.
fn error(truth: &[f32], out: &[f32], place: Rect) -> (f32, f32) {
    let ([w, h], [left, top, right, bottom]) = (shown(), place.map(|v| v * zoom() as f32));
    let (mut sum, mut bad, mut of) = (0.0, 0, 0);
    for y in top.max(0.0) as u32..(bottom as u32).min(h) {
        for x in left.max(0.0) as u32..(right as u32).min(w) {
            let by = (truth[(y * w + x) as usize] - out[(y * w + x) as usize]).abs();
            sum += by * 255.0;
            bad += u32::from(by > 0.1);
            of += 1;
        }
    }
    (sum / of.max(1) as f32, 100.0 * bad as f32 / of.max(1) as f32)
}

#[test]
#[ignore = "requires a D3D12 card and AMD's runtime (SUSPECT_FSR_PATH)"]
fn what_fsr_makes_of_moving_shadows_and_a_drive() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let asked = |name: &str| std::env::var(name).ok();
    let picked = |name: &str, what: &str| {
        asked(name).is_none_or(|asked| asked.split(',').any(|one| one.trim().eq_ignore_ascii_case(what)))
    };
    let slabs = Flat { texture: 0.2, slabs: 0.25, ..FLAT };
    let hard = Flat { soft: 14.0, grain: 0.15, ..slabs };
    let painted: Vec<(&str, Box<dyn World>)> = vec![
        ("follow-asphalt", Box::new(Flat { scroll: -36.0, ..FLAT })),
        ("follow-slabs", Box::new(Flat { scroll: -36.0, ..slabs })),
        ("follow-slabs-soft-grain", Box::new(Flat { scroll: -36.0, ..hard })),
        ("pass-asphalt", Box::new(Flat { walk: 24.0, ..FLAT })),
        ("pass-slabs-soft-grain", Box::new(Flat { walk: 24.0, ..hard })),
        ("arm", Box::new(Flat { walk: 6.0, scroll: -8.0, arm: true, grain: 0.1, ..slabs })),
        ("mirror", Box::new(Flat { scroll: -24.0, mirror: true, grain: 0.1, ..slabs })),
        ("no-shadow", Box::new(Flat { scroll: -24.0, casts: false, grain: 0.15, ..slabs })),
        ("exposure-slabs", Box::new(Flat { scroll: -36.0, gain: 1.2, ..slabs })),
        ("drive-50", Box::new(DRIVE)),
        ("drive-100", Box::new(Drive { speed: 1.1, ..DRIVE })),
        ("drive-50-turn", Box::new(DRIVE_TURNING)),
        ("near-30", Box::new(Drive { speed: 0.33, ..DRIVE_NEAR })),
        ("near-60", Box::new(Drive { speed: 0.66, ..DRIVE_NEAR })),
        ("near-90", Box::new(Drive { speed: 1.0, ..DRIVE_NEAR })),
        ("lines-30", Box::new(Drive { speed: 0.33, lines: true, ..DRIVE_NEAR })),
        ("lines-60", Box::new(Drive { speed: 0.66, lines: true, ..DRIVE_NEAR })),
        ("shade-30", Box::new(Drive { speed: 0.33, lines: true, shade: true, ..DRIVE_NEAR })),
        ("shade-60", Box::new(Drive { speed: 0.66, lines: true, shade: true, ..DRIVE_NEAR })),
        ("near-60-turn", Box::new(Drive { speed: 0.66, turn: 0.03, ..DRIVE_NEAR })),
    ];
    let mut scenes: Vec<(String, Box<dyn Film>)> = Vec::new();
    for (what, world) in painted.into_iter().filter(|(what, _)| picked("SUSPECT_TEST_SCENES", what)) {
        scenes.push((what.to_owned(), Box::new(Painted(world))));
    }
    // What was asked for and cannot be shown: said here, and the rest runs.
    let mut wrong: Vec<(String, String)> = Vec::new();
    if let Some(folder) = asked("SUSPECT_TEST_FILMED") {
        let inside = std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("SUSPECT_TEST_FILMED: {folder} could not be read ({e})"));
        let mut folders: Vec<_> = inside.map(|one| one.unwrap().path()).filter(|one| one.join("lugares.txt").is_file()).collect();
        folders.sort();
        for folder in folders {
            let what = folder.file_name().unwrap().to_string_lossy().into_owned();
            if picked("SUSPECT_TEST_SCENES", &what) {
                match Filmed::open(&folder) {
                    Ok(film) => scenes.push((what, Box::new(film))),
                    Err(why) => wrong.push((what, why)),
                }
            }
        }
    }
    for what in asked("SUSPECT_TEST_SCENES").iter().flat_map(|asked| asked.split(',')).map(str::trim) {
        let mut known = scenes.iter().map(|(name, _)| name).chain(wrong.iter().map(|(name, _)| name));
        if !known.any(|name| name.eq_ignore_ascii_case(what)) {
            let why = "no scene of that name (one in files is a folder with lugares.txt in SUSPECT_TEST_FILMED)";
            wrong.push((what.to_owned(), why.to_owned()));
        }
    }
    for (what, why) in &wrong {
        println!("LEFT OUT: {what}: {why}");
    }
    let ([w, h], [rw, rh]) = (shown(), rendered());
    println!("{rw}x{rh} before the upscaler, {w}x{h} shown");
    println!("scene, vectors: place: mean error of 255 to the true picture, % of its pixels off by more than a tenth");
    for (what, film) in &scenes {
        let truth = film.truth();
        picture_file(&format!("{what}-true"), &truth);
        for given in [Given::Title, Given::Edges, Given::Found] {
            if !picked("SUSPECT_TEST_GIVEN", &format!("{given:?}")) {
                continue;
            }
            if !film.has(given) {
                println!("{what}, {given:?}: not run, the scene has no edges-NN.f32");
                continue;
            }
            let out = generated(film.as_ref(), given);
            let places: Vec<String> = (film.watched().into_iter())
                .map(|(place, rect)| {
                    let (mean, bad) = error(&truth, &out, rect);
                    format!("{place} {mean:.1} ({bad:.1} %)")
                })
                .collect();
            println!("{what}, {given:?}: {}", places.join(", "));
            picture_file(&format!("{what}-{given:?}"), &out);
        }
    }
    assert!(wrong.is_empty(), "scenes left out: {wrong:?}");
}

/// Pairs of frames recorded into one list: `crate::shadowmotion` has views for 32 frames in flight.
const PAIRS: u32 = 15;
/// Times it is measured.
const REPEATS: u32 = 30;

/// The milliseconds the card takes for `crate::shadowmotion::record` in a scene's last frame at a render size, each of
/// [`REPEATS`] times and in order of size, and the vectors that are others after it, in per cent.
fn cost(scene: &dyn World, size: [u32; 2]) -> (Vec<f64>, f64) {
    let host = crate::host::host().expect("a D3D12 device (its runtime beside the program, in D3D12\\)");
    let frames = [frames() - 2, frames() - 1];
    let given = frames.map(|n| painted(scene, Given::Found, n, size));
    let [last, this] = frames.map(|_| Textures::new(size));
    let titles = texture(DXGI_FORMAT_R16G16_FLOAT, size[0], size[1], REST);
    let (list, mut uploads) = (host.new_list().unwrap(), Vec::new());
    last.fill(&list, &given[0], &mut uploads);
    this.fill(&list, &given[1], &mut uploads);
    upload(&list, &titles, bytes(&given[1].moves), &mut uploads);
    // SAFETY: an open list and a live texture, in its state of rest.
    unsafe { list.list.ResourceBarrier(&[transition(&titles, REST, D3D12_RESOURCE_STATE_COPY_SOURCE)]) };
    list.close();
    host.execute(&[&list]);
    drop(uploads);

    let count = 2 * PAIRS;
    let mut stamps: Option<ID3D12QueryHeap> = None;
    // SAFETY: plain creation.
    unsafe {
        let desc = D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: count, NodeMask: 0 };
        host.device.CreateQueryHeap(&desc, &mut stamps).expect("a query heap");
    }
    let stamps = stamps.expect("a query heap");
    let back = host.read_back_buffer(crate::hostmem::Pool::Diagnostics, u64::from(count) * 8).expect("a read-back buffer");
    let (_, hertz) = host.queue_clock(crate::queues::GRAPHICS).expect("the card's clock");
    let round = || -> Vec<f64> {
        let list = host.new_list().unwrap();
        for pair in 0..PAIRS {
            last.correct(&list, frames[0], true);
            // SAFETY: an open list, two live textures alike in the states they are taken from, and queries inside the heap.
            unsafe {
                list.list.ResourceBarrier(&[transition(&this.vectors, REST, D3D12_RESOURCE_STATE_COPY_DEST)]);
                list.list.CopyResource(&this.vectors, &titles);
                list.list.ResourceBarrier(&[transition(&this.vectors, D3D12_RESOURCE_STATE_COPY_DEST, REST)]);
                list.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2 * pair);
            }
            this.correct(&list, frames[1], false);
            // SAFETY: as above.
            unsafe { list.list.EndQuery(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 2 * pair + 1) };
        }
        // SAFETY: as above; the buffer holds as many ticks as there are queries.
        unsafe { list.list.ResolveQueryData(&stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, count, &back, 0) };
        list.close();
        host.execute(&[&list]);
        // SAFETY: the card is done with the buffer, which holds that many ticks.
        let ticks = unsafe {
            let mut data = std::ptr::null_mut();
            back.Map(0, None, Some(&mut data)).unwrap();
            let ticks = std::slice::from_raw_parts(data.cast::<u64>(), count as usize).to_vec();
            back.Unmap(0, None);
            ticks
        };
        ticks.chunks_exact(2).map(|t| t[1].saturating_sub(t[0]) as f64 * 1000.0 / hertz as f64).collect()
    };
    // A card at rest runs slowly: it gets work until its clock is up. The first round may wait for the shader's compiler.
    round();
    let started = std::time::Instant::now();
    while started.elapsed().as_millis() < 1000 {
        round();
    }
    let mut each: Vec<f64> = (0..REPEATS.div_ceil(PAIRS)).flat_map(|_| round()).collect();
    each.sort_by(f64::total_cmp);
    let after = read(&this.vectors, REST, 4);
    let others = after.chunks_exact(4).zip(bytes(&given[1].moves).chunks_exact(4)).filter(|(a, b)| a != b).count();
    (each, 100.0 * others as f64 / f64::from(size[0] * size[1]))
}

#[test]
#[ignore = "requires a D3D12 card; measures its time"]
fn what_the_shadow_passes_cost() {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    println!("scene, render size: ms of the card (median of {REPEATS}, least, most), vectors changed");
    for (what, scene) in [("driving", DRIVE_TURNING), ("still", Drive { speed: 0.0, turn: 0.0, ..DRIVE_TURNING })] {
        for size in [[1280, 720], [1920, 1080], [2560, 1440]] {
            let (each, changed) = cost(&scene, size);
            let (least, most) = (each[0], each[each.len() - 1]);
            let median = (each[(each.len() - 1) / 2] + each[each.len() / 2]) / 2.0;
            println!("{what}, {}x{}: {median:.3} ms ({least:.3} to {most:.3}), {changed:.2} %", size[0], size[1]);
        }
    }
}
