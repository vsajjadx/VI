// Copyright (C) 2026 the Kelvaroq contributors.
// SPDX-License-Identifier: GPL-3.0-or-later
//
// Adapted for VIctory Suspect on 2026-12-24 from Kelvaroq-Resurrectum's build 19, pipeline/shader_replace/probes/tests/card.rs.
// What was changed here: pictures of any size, the tests that need none of the title's shaders, which run on Windows'
// software card, and the comparison with the title's program on the computer's own card, whose waves have 32 lanes.

//! The engine's resolve run on pictures made here: alone, and beside the title's own.

use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::super::*;
use super::run::{Made, Slot, device, floats, pipeline, run};
use super::title_container;

/// The tangents of half the view, and the near plane.
const TAN: [f32; 2] = [1.0, 0.5];
const NEAR: f32 = 0.1;
/// What the targets hold before the pass, so that what it leaves alone shows.
const LEFT: f32 = 7.5;

type Colour = [f32; 3];

/// The pixels of a picture, a multiple of 16 each way.
#[derive(Clone, Copy)]
struct Size {
    w: u32,
    h: u32,
}

const SMALL: Size = Size { w: 256, h: 64 };

impl Size {
    /// Across and down, from 0 to 1, of the middle of pixel `i`.
    fn place(self, i: usize) -> [f32; 2] {
        [((i as u32 % self.w) as f32 + 0.5) / self.w as f32, ((i as u32 / self.w) as f32 + 0.5) / self.h as f32]
    }
    fn count(self) -> usize {
        (self.w * self.h) as usize
    }
    fn pixels<T>(self, f: impl FnMut(usize) -> T) -> Vec<T> {
        (0..self.count()).map(f).collect()
    }
    /// One for each 2 x 2 pixels.
    fn quarters<T>(self, f: impl FnMut(usize) -> T) -> Vec<T> {
        (0..self.count() / 4).map(f).collect()
    }
}

/// What a frame gives the program: a value for each pixel, for each 2 x 2 of them in `half`, `half_before` and `around`,
/// for each 16 x 16 in `masked`.
#[derive(Clone)]
struct Scene {
    size: Size,
    main: Vec<u32>,
    tonemap: Vec<u32>,
    tiles: Vec<u32>,
    camera: Vec<u32>,
    /// The camera's move since the frame before, along its axes.
    moved: [f32; 3],
    exposure: [f32; 2],
    exposure_before: f32,
    /// The distance along the view's axis; 0 for the sky.
    distance: Vec<f32>,
    /// What each pixel moved by beside the camera's move, in parts of the screen.
    own_motion: Vec<[f32; 2]>,
    material: Vec<u8>,
    normal: Vec<Colour>,
    rough: Vec<u8>,
    lit: Vec<u8>,
    /// Diffuse, specular, seen through.
    light: [Vec<Colour>; 3],
    light_before: [Vec<Colour>; 3],
    /// Below zero where the probes gave the specular light.
    distance_before: Vec<f32>,
    normal_before: Vec<Colour>,
    known_before: Vec<u8>,
    half: Vec<u16>,
    half_before: Vec<u16>,
    around: Vec<[f32; 2]>,
    masked: Vec<u8>,
    /// The pictures in formats of the size a game has them in, for the time they take to read; else in floats, exact.
    compact: bool,
}

/// What the program wrote.
struct Lit {
    distance: Vec<f32>,
    known: Vec<u32>,
    normal: Vec<f32>,
    light: [Vec<Colour>; 3],
    /// The specular light once more, always as floats.
    specular: Vec<Colour>,
    half: Vec<u32>,
}

struct Random(u32);

impl Random {
    fn below(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((u64::from(self.0) * u64::from(n)) >> 32) as u32
    }
    /// From `low` to `high`.
    fn within(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.below(1 << 20) as f32 / (1 << 20) as f32
    }
    fn colour(&mut self, low: f32, high: f32) -> Colour {
        [0; 3].map(|_| self.within(low, high))
    }
}

fn normalized(v: Colour) -> Colour {
    let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.map(|x| x / l)
}

/// A normal's two octahedral coordinates, from 0 to 1.
fn octahedral(n: Colour) -> [f32; 2] {
    let l = 1.0 / n.iter().map(|x| x.abs()).sum::<f32>();
    let under = (-n[2] * l).clamp(0.0, 1.0);
    [n[0], n[1]].map(|x| {
        let o = x * l;
        (o + if o >= 0.0 { under } else { -under }) * 0.5 + 0.5
    })
}

/// The bits of a half float near `x`, which is none of the smallest.
fn half_float(x: f32) -> u16 {
    let bits = x.to_bits();
    let exponent = (bits >> 23 & 255) as i32 - 112;
    let size = if exponent <= 0 { 0 } else { (exponent as u32) << 10 | bits >> 13 & 1023 };
    (bits >> 16 & 0x8000 | size) as u16
}

/// A colour as `R9G9B9E5_SHAREDEXP` holds it, less than the 512th of its brightest channel away.
fn shared_exponent(c: Colour) -> u32 {
    let brightest = c.iter().fold(1.0 / 65536.0, |m: f32, x| m.max(*x)) * (512.0 / 511.0);
    let exponent = (brightest.to_bits() >> 23) as i32 - 111;
    let [r, g, b] = c.map(|x| (x * 2f32.powi(24 - exponent)).round() as u32);
    (exponent as u32) << 27 | b << 18 | g << 9 | r
}

/// The kinds of surface the title keeps histories apart by.
fn class(material: u8) -> u8 {
    match (material & 3, material & 7) {
        (1, _) => 1,
        (_, 2) => 2,
        (_, 3) => 3,
        _ if material & 64 != 0 => 3,
        _ => 0,
    }
}

impl Scene {
    /// A room of every kind of surface, the camera moving forward, every history five frames old or more.
    fn settled(size: Size, seed: u32) -> Scene {
        let mut random = Random(seed);
        let (w, h) = (size.w as f32, size.h as f32);
        let material = |i: usize| [0u8, 1, 2, 3, 19, 5, 64, 7][(i as u32 % size.w / 16 % 8) as usize];
        let normal = |i: usize| {
            let band = i as u32 / size.w / 8 % 8;
            normalized([0.1 * band as f32 - 0.3, 0.25, if band % 3 == 0 { 1.0 } else { -1.0 }])
        };
        let distance = size.pixels(|_| 10.0 * random.within(0.985, 1.015));
        let words = |n: usize, set: &[(usize, u32)]| {
            let mut words = vec![0u32; n];
            for &(at, value) in set {
                assert_eq!(at % 4, 0);
                words[at / 4] = value;
            }
            words
        };
        let f = f32::to_bits;
        let main = words(160, &[
            (16, f(w)), (20, f(h)), (24, f(1.0 / w)), (28, f(1.0 / h)),
            (32, 1),
            (124, f(12.0)),
            (132, 12), (136, 8), (140, f(0.4)),
            (184, f(0.35)), (188, f(0.1)),
            (220, f(1.0)),
            (264, f(6.0)), (268, f(0.05)),
            (336, f(TAN[0])), (356, f(TAN[1])), (376, f(1.0)),
            (400, f(1.0)), (404, f(0.5)),
            (488, f(0.8765)),
            (512, f(w / 2.0)), (516, f(h / 2.0)), (520, f(0.3)),
        ]);
        let camera = words(32, &[
            (8, f(-NEAR)), (12, f(-1.0)), (16, f(TAN[0])),
            (32, f(TAN[1])),
            (48, f(1.0)),
            (56, f(5000.0)),
            (76, f(1.0)), (80, f(1.0)),
        ]);
        Scene {
            size,
            main,
            tonemap: words(200, &[(144, f(0.05))]),
            tiles: words(700, &[]),
            camera,
            moved: [0.0, 0.0, 0.3],
            exposure: [2.0, 0.5],
            exposure_before: 1.9,
            own_motion: size.pixels(|_| if random.below(4) == 0 { [0; 2].map(|_| random.within(-0.003, 0.003)) } else { [0.0; 2] }),
            material: size.pixels(material),
            normal: size.pixels(normal),
            rough: size.pixels(|_| random.below(256) as u8),
            lit: size.pixels(|_| random.below(16) as u8),
            light: [0; 3].map(|_| size.pixels(|_| random.colour(0.0, 2.0))),
            light_before: [0, 1, 2].map(|k| size.pixels(|_| if k == 2 && random.below(5) == 0 { [0.0; 3] } else { random.colour(2.5, 9.0) })),
            distance_before: size.pixels(|_| 10.3 * random.within(0.985, 1.015) * if random.below(2) == 0 { 1.0 } else { -1.0 }),
            normal_before: size.pixels(|i| {
                let n = normal(i);
                normalized(n.map(|x| x + random.within(-0.05, 0.05)))
            }),
            known_before: size.pixels(|i| class(material(i)) << 6 | (random.below(4) as u8) << 4 | (5 + random.below(11)) as u8),
            half: size.quarters(|_| random.below(65536) as u16),
            half_before: size.quarters(|_| random.below(65536) as u16),
            around: size.quarters(|_| [random.within(0.6, 1.0), 10.0 * random.within(0.93, 1.07)]),
            masked: vec![0; size.count() / 256],
            compact: false,
            distance,
        }
    }

    fn set(&mut self, byte: usize, value: u32) {
        self.main[byte / 4] = value;
    }

    /// Where the point seen at pixel `i` was in the frame before, had it stood still.
    fn stood(&self, i: usize) -> [f32; 2] {
        let (at, z) = (self.size.place(i), if self.distance[i] == 0.0 { 1e6 } else { self.distance[i] });
        let (x, y) = ((2.0 * at[0] - 1.0) * z, (1.0 - 2.0 * at[1]) * z);
        let w = z + self.moved[2];
        let (x, y) = ((x + self.moved[0] / TAN[0]) / w, (y + self.moved[1] / TAN[1]) / w);
        [0.5 * x + 0.5, 0.5 - 0.5 * y]
    }

    fn motion(&self, i: usize) -> [f32; 2] {
        let (from, to) = (self.size.place(i), self.stood(i));
        [0, 1].map(|k| to[k] - from[k] + self.own_motion[i][k])
    }

    /// The views, those of the first table and then of the second in the order of their entries, the null one after them.
    fn slots(&self, null_slot: u32) -> Vec<Slot> {
        let count = self.size.count();
        let size = [self.size.w, self.size.h];
        let half = size.map(|n| n / 2);
        let of = |v: &[f32]| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() };
        let colours = |v: &[Colour]| match self.compact {
            true => Slot::Texture {
                format: DXGI_FORMAT_R9G9B9E5_SHAREDEXP,
                size,
                texels: v.iter().flat_map(|&c| shared_exponent(c).to_le_bytes()).collect(),
            },
            false => Slot::Texture {
                format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                size,
                texels: v.iter().flat_map(|c| [c[0], c[1], c[2], 0.0]).flat_map(f32::to_le_bytes).collect(),
            },
        };
        let one = |v: &[f32]| Slot::Texture { format: DXGI_FORMAT_R32_FLOAT, size, texels: of(v) };
        let two = |v: Vec<[f32; 2]>, size| match self.compact {
            true => Slot::Texture {
                format: DXGI_FORMAT_R16G16_FLOAT,
                size,
                texels: v.iter().flatten().flat_map(|&x| half_float(x).to_le_bytes()).collect(),
            },
            false => Slot::Texture { format: DXGI_FORMAT_R32G32_FLOAT, size, texels: of(&v.concat()) },
        };
        let second = |v: &[u8]| Slot::Texture {
            format: DXGI_FORMAT_R8G8B8A8_UINT,
            size,
            texels: v.iter().flat_map(|&b| [0xEE, b, 0xEE, 0xEE]).collect(),
        };
        let short = |v: &[u16]| Slot::Texture {
            format: DXGI_FORMAT_R16_UINT,
            size: half,
            texels: v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        };
        let f = f32::to_bits;
        // The frame before's projection: rows of x, y, z, w for each axis of the view, then the move.
        let mut before = vec![0u32; 160];
        for (byte, value) in [
            (416, 1.0 / TAN[0]), (436, 1.0 / TAN[1]), (460, 1.0),
            (464, self.moved[0] / TAN[0]), (468, self.moved[1] / TAN[1]), (476, self.moved[2]),
        ] {
            before[byte / 4] = f(value);
        }
        let coded = |n: Colour| {
            let q = octahedral(n).map(|x| (x * 4095.0).round() as u32);
            let bits = q[0] | q[1] << 12;
            [bits as u8, (bits >> 8) as u8, (bits >> 16) as u8, 0xEE]
        };
        let over = |format, value: [u8; 4], times: usize| Slot::Over { format, size, texels: value.repeat(times * count) };
        let wide = || over(DXGI_FORMAT_R32G32B32A32_FLOAT, LEFT.to_le_bytes(), 4);
        let packed = || over(DXGI_FORMAT_R32_UINT, [0; 4], 1);
        vec![
            Slot::Nothing,
            // 1 to 9: the first table's.
            Slot::Bytes(self.tonemap.clone()),
            one(&self.distance.iter().map(|&z| if z == 0.0 { 0.0 } else { NEAR / z }).collect::<Vec<_>>()),
            Slot::Bytes(self.tiles.clone()),
            Slot::Texture { format: DXGI_FORMAT_R8_UINT, size: size.map(|n| n / 16), texels: self.masked.clone() },
            second(&self.material),
            two(self.size.pixels(|i| self.motion(i)), size),
            Slot::Bytes(self.exposure.map(f).to_vec()),
            Slot::Bytes(vec![f(self.exposure_before); 2]),
            Slot::Texture { format: DXGI_FORMAT_R32_FLOAT, size: [1, 1], texels: 1.3f32.to_le_bytes().to_vec() },
            // 10 to 38: the second's.
            Slot::Bytes(self.camera.clone()),
            one(&self.distance_before),
            Slot::Texture { format: DXGI_FORMAT_R8G8B8A8_UNORM, size, texels: self.normal.iter().flat_map(|&n| coded(n)).collect() },
            colours(&self.light[2]),
            Slot::Texture { format: DXGI_FORMAT_R8_UINT, size, texels: self.known_before.clone() },
            colours(&self.light_before[1]),
            Slot::Texture { format: DXGI_FORMAT_R8_UINT, size, texels: self.rough.clone() },
            two(self.around.clone(), half),
            second(&self.lit),
            colours(&self.light_before[0]),
            short(&self.half_before),
            colours(&self.light[1]),
            short(&self.half),
            colours(&self.light_before[2]),
            two(self.normal_before.iter().map(|&n| octahedral(n)).collect(), size),
            colours(&self.light[0]),
            over(DXGI_FORMAT_R32_FLOAT, LEFT.to_le_bytes(), 1),
            Slot::Over { format: DXGI_FORMAT_R8_UINT, size, texels: vec![0xEE; count] },
            over(DXGI_FORMAT_R32G32_FLOAT, LEFT.to_le_bytes(), 2),
            packed(),
            packed(),
            wide(),
            wide(),
            packed(),
            wide(),
            wide(),
            Slot::Over { format: DXGI_FORMAT_R16_UINT, size: half, texels: vec![0; count / 2] },
            Slot::Bytes(before),
            Slot::Bytes(self.main.clone()),
            Slot::NullAt(null_slot),
        ]
    }
}

/// The entries of the program's two tables, the slots of the first's in [`Scene::slots`]'s order.
const FIRST: [usize; 9] = [120, 86, 123, 56, 58, 65, 23, 38, 80];
const SECOND: usize = 29;

/// A program and where it takes its two tables and its raw buffers from.
struct Resolve {
    made: Made,
    /// The user-data dword of each table, and how many dwords there are.
    tables: [u32; 2],
    dwords: u32,
    buffers: Vec<u8>,
}

struct Card {
    device: ID3D12Device,
    null_slot: u32,
    ours: Resolve,
    title: Option<Resolve>,
}

/// The sampler the title gives the program: `filter`, up to the picture's edge.
pub(super) fn clamped(filter: u32) -> StaticSampler {
    StaticSampler {
        filter,
        address: [3; 3],
        mip_lod_bias: 0.0,
        max_anisotropy: 1,
        comparison: 1,
        border: 0,
        min_lod: 0.0,
        max_lod: 15.0,
    }
}

impl Card {
    /// Windows' software card with the engine's program alone, in the form that is not held to waves of 32 lanes, which
    /// that card does not have.
    fn software() -> Card {
        let device = device(false);
        let any_wave = include_bytes!(concat!(env!("OUT_DIR"), "/probe_resolve.any-wave.dxil")).to_vec();
        let file = checked(Path::new("any-wave"), any_wave, STAGE, ShaderKind::Compute).expect("the program");
        let buffers = vec![SLOT_TABLES, crate::shader_replace::SLOT_SHIFTS];
        let made = pipeline(&device, &file.bytes, 8, &buffers, &[clamped(0), clamped(0x14)]).expect("its pipeline");
        Card { device, null_slot: 999_999, ours: Resolve { made, tables: [4, 5], dwords: 8, buffers }, title: None }
    }

    /// The computer's own card with the program as the engine takes it, and the title's.
    fn own() -> Card {
        let device = device(true);
        // (Without the views that a translation has at registers of their own, which the root made here does not have.)
        let container = title_container();
        let translate = || crate::pipeline::translate_for_replacement(&container, "");
        let translated = suspect_shader::emit::with_static_view_promo(false, translate).expect("a translation").host;
        let null_slot = heap_slots().0;
        let file = choose(&translated, heap_slots(), (32, 32)).expect("the engine's program");
        // Another build of the program, to try a change of it without one of the engine.
        let tried = std::env::var_os("SUSPECT_TEST_PROBE_RESOLVE").map(|path| {
            checked(Path::new(&path), std::fs::read(&path).unwrap(), STAGE, ShaderKind::Compute).expect("a usable program")
        });
        let file = tried.as_ref().unwrap_or(file);
        let mut host = translated.clone();
        let applied = crate::shader_replace::apply_file(PROGRAM, STAGE, &mut host, file).expect("it fits");
        let made = |host: &HostShader, dxil: &[u8]| {
            assert!(host.root_cbvs.is_empty() && host.root_uavs.is_empty());
            assert!(host.flat_tables.is_empty() && host.promo_cbvs.is_empty() && host.static_views.is_empty());
            assert_eq!(host.user_data.len(), 2, "{:?}", host.user_data);
            let table = |slot| host.user_data.iter().find(|u| u.root == RootType::Table && u.slot == slot).expect("a table").index;
            let dwords = host.user_data_dwords();
            Resolve {
                made: pipeline(&device, dxil, dwords, &host.root_srvs, &host.static_samplers).expect("a pipeline"),
                tables: [table(0), table(1)],
                dwords,
                buffers: host.root_srvs.clone(),
            }
        };
        let (title, ours) = (made(&translated, &translated.dxil), made(&host, &applied.bytes));
        assert_eq!(ours.tables, TABLES.map(|(_, dword)| dword));
        Card { device, null_slot, ours, title: Some(title) }
    }

    fn title(&self) -> &Resolve {
        self.title.as_ref().expect("the title's program")
    }

    /// The bytes written to each slot, and the times of so many dispatches.
    fn send(&self, resolve: &Resolve, scene: &Scene, times: u32) -> (Vec<Vec<u8>>, [f64; 2]) {
        let mut lists = vec![0u32; 128 + SECOND];
        for (slot, entry) in FIRST.into_iter().enumerate() {
            lists[entry] = 1 + slot as u32;
        }
        for entry in 0..SECOND {
            lists[128 + entry] = (1 + FIRST.len() + entry) as u32;
        }
        let mut constants = vec![0u32; resolve.dwords as usize];
        constants[resolve.tables[0] as usize] = 0;
        constants[resolve.tables[1] as usize] = 128 * 32;
        let zeros = vec![0u32; 256];
        let buffers: Vec<&[u32]> = resolve.buffers.iter().map(|&b| if b == SLOT_TABLES { &lists[..] } else { &zeros[..] }).collect();
        let slots = scene.slots(self.null_slot);
        assert_eq!(slots.len(), 2 + FIRST.len() + SECOND);
        run(&self.device, &resolve.made, &constants, &buffers, &slots, [scene.size.w / 8, scene.size.h / 4], times)
    }

    fn run(&self, resolve: &Resolve, scene: &Scene) -> Lit {
        let (out, _) = self.send(resolve, scene, 1);
        let out = &out[1 + FIRST.len()..];
        let wide = |k: usize| -> Vec<Colour> { floats(&out[k]).chunks_exact(4).map(|c| [c[0], c[1], c[2]]).collect() };
        let packed = |k: usize| -> Vec<Colour> {
            out[k]
                .chunks_exact(4)
                .map(|b| {
                    let w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    let scale = 2f32.powi((w >> 27) as i32 - 24);
                    [w & 511, w >> 9 & 511, w >> 18 & 511].map(|m| m as f32 * scale)
                })
                .collect()
        };
        let (diffuse_packed, specular_packed) = (scene.main[11] != 0, scene.tonemap[168] != 0);
        Lit {
            distance: floats(&out[16]),
            known: out[17].iter().map(|&b| u32::from(b)).collect(),
            normal: floats(&out[18]),
            light: [
                if diffuse_packed { packed(23) } else { wide(22) },
                if specular_packed { packed(19) } else { wide(25) },
                if specular_packed { packed(20) } else { wide(21) },
            ],
            specular: wide(24),
            half: out[26].chunks_exact(2).map(|b| u32::from(u16::from_le_bytes([b[0], b[1]]))).collect(),
        }
    }

    /// The title's own, then the engine's.
    fn both(&self, scene: &Scene) -> [Lit; 2] {
        [self.run(self.title(), scene), self.run(&self.ours, scene)]
    }
}

/// How far apart two colours are, as a part of the brightest channel (a packed colour's three share its scale).
fn apart(a: Colour, b: Colour) -> f32 {
    let brightest = a.iter().chain(&b).fold(0.01f32, |m, x| m.max(x.abs()));
    a.iter().zip(b).map(|(a, b)| (a - b).abs() / brightest).fold(0.0, f32::max)
}

/// The largest difference of each output over the pixels of `of`, and how many pixels that is.
fn compare(size: Size, title: &Lit, ours: &Lit, of: impl Fn(usize) -> bool) -> ([f32; 7], usize) {
    let mut most = [0f32; 7];
    let mut count = 0;
    for i in (0..size.count()).filter(|&i| of(i)) {
        count += 1;
        let half = (i as u32 / size.w / 2 * (size.w / 2) + i as u32 % size.w / 2) as usize;
        let fields = |v: u32| [v & 63, v >> 6 & 31, v >> 11 & 31];
        let halves = fields(title.half[half]).into_iter().zip(fields(ours.half[half])).map(|(a, b)| a.abs_diff(b)).max();
        let differences = [
            (title.distance[i] - ours.distance[i]).abs() / title.distance[i].abs().max(1.0),
            title.known[i].abs_diff(ours.known[i]) as f32,
            [0, 1].map(|k| (title.normal[2 * i + k] - ours.normal[2 * i + k]).abs()).into_iter().fold(0.0, f32::max),
            apart(title.light[0][i], ours.light[0][i]),
            apart(title.light[1][i], ours.light[1][i]).max(apart(title.specular[i], ours.specular[i])),
            apart(title.light[2][i], ours.light[2][i]),
            halves.unwrap() as f32,
        ];
        for (most, d) in most.iter_mut().zip(differences) {
            assert!(d.is_finite(), "pixel {i}: {differences:?}");
            *most = most.max(d);
        }
    }
    (most, count)
}

/// The two are the same to rounding: floats to a ten-thousandth, packed colours to two of their steps. The light in 6, 5 and
/// 5 bits is the same to the bit.
fn alike(what: &str, (most, count): ([f32; 7], usize), packed: bool) {
    let colour = if packed { 2.0 / 256.0 } else { 1e-4 };
    let limits = [1e-5, 0.0, 1e-5, colour, colour, colour, 0.0];
    println!("{what}: {count} pixels, apart by {most:?} at most");
    assert!(most.iter().zip(limits).all(|(m, l)| *m <= l), "{what}: {most:?}");
}

/// Whether the title's program took some of each pixel's earlier light: its diffuse, as floats, is not this frame's alone.
fn kept(scene: &Scene, title: &Lit) -> Vec<bool> {
    assert_eq!(scene.main[11], 0);
    let now = |i: usize| scene.light[0][i].map(|x| x * scene.exposure[0] * scene.exposure[1]);
    scene.size.pixels(|i| apart(title.light[0][i], now(i)) > 1e-5)
}

/// A pale wall behind a dark post, while the camera slides to the side: what the wall's light should be is 1, and the
/// function says whether pixel `i` has just come into view (its whole footprint in the frame before was the post).
fn behind_a_post(size: Size, seed: u32) -> (Scene, impl Fn(usize) -> bool) {
    const WALL: f32 = 10.0;
    const POST: f32 = 4.0;
    let mut random = Random(seed);
    // (The places are for a picture 256 pixels wide.)
    let wide = size.w as f32 / 256.0;
    let column = move |i: usize| (i as u32 % size.w) as f32 / wide;
    let mut scene = Scene::settled(size, seed);
    scene.moved = [0.25, 0.0, 0.0];
    let post = move |i: usize| (48.0..64.0).contains(&column(i));
    // The post is 8 pixels to the right in the frame before; the wall, 3.2.
    let post_before = |i: usize| (56.0..72.0).contains(&column(i));
    scene.distance = size.pixels(|i| if post(i) { POST } else { WALL });
    scene.distance_before = size.pixels(|i| if post_before(i) { -POST } else { -WALL });
    scene.own_motion = size.pixels(|_| [0.0; 2]);
    scene.material = size.pixels(|i| if post(i) { 2 } else { 0 });
    scene.normal = size.pixels(|_| normalized([0.05, 0.02, -1.0]));
    scene.normal_before.clone_from(&scene.normal);
    scene.known_before = size.pixels(|i| if post_before(i) { 2 << 6 | 15 } else { 15 });
    scene.lit = size.pixels(|_| 4);
    // One sample in four finds the light: the mean is 1.
    let settled = 1.0 / (scene.exposure_before * scene.exposure[1]);
    for k in 0..2 {
        scene.light[k] = size.pixels(|i| match post(i) {
            true => [0.1; 3],
            false if random.below(4) == 0 => [4.0; 3],
            false => [0.0; 3],
        });
        scene.light_before[k] = size.pixels(|i| if post_before(i) { [0.1; 3] } else { [settled; 3] });
    }
    let stood: Vec<f32> = size.pixels(|i| scene.stood(i)[0] * size.w as f32 - 0.5);
    (scene, move |i| !post(i) && stood[i] >= 56.0 * wide && stood[i] < 72.0 * wide - 1.0)
}

/// How far the light of the pixels of `of` is from the wall's, on the whole.
fn error(light: &[Colour], of: impl Fn(usize) -> bool) -> f32 {
    let errors: Vec<f32> = (0..light.len()).filter(|&i| of(i)).map(|i| (light[i][0] - 1.0).powi(2)).collect();
    assert!(errors.len() > 200, "{}", errors.len());
    (errors.iter().sum::<f32>() / errors.len() as f32).sqrt()
}

/// How many of the pixels of `of` have a history of `seen` frames after the pass.
fn starts(lit: &Lit, of: impl Fn(usize) -> bool, seen: u32) -> usize {
    (0..lit.known.len()).filter(|&i| of(i) && lit.known[i] & 15 == seen).count()
}

/// The wall as the engine's program makes it where it comes into view; `raw` is how far one sample a pixel is from it.
fn starts_settled(ours: &Lit, new: &impl Fn(usize) -> bool, raw: [f32; 2]) {
    for (name, k) in [("diffuse", 0), ("specular", 1)] {
        let after = error(&ours.light[k], new);
        println!("{name}: a sample is {} from the wall's, the engine's {after}", raw[k]);
        assert!(after < raw[k] / 4.0, "{name}: {}, {after}", raw[k]);
    }
    // As if nine frames had been seen, but where no look met the post, whose standing still is what lets the light be
    // borrowed.
    let all = (0..ours.known.len()).filter(|&i| new(i)).count();
    let settled = starts(ours, new, 9);
    println!("{settled} of {all} pixels start settled");
    assert!(settled * 10 > all * 8 && settled + starts(ours, new, 1) == all);
}

/// The post moves in the world, and all of the frame before is far brighter than this one.
fn behind_what_moves(seed: u32) -> (Scene, impl Fn(usize) -> bool) {
    let (mut scene, new) = behind_a_post(SMALL, seed);
    for i in 0..scene.distance.len() {
        if scene.distance[i] < 5.0 {
            scene.own_motion[i] = [0.02, 0.0];
        }
    }
    for k in 0..2 {
        scene.light_before[k].iter_mut().for_each(|c| *c = [500.0; 3]);
    }
    (scene, new)
}

/// Where what stood in front moves in the world, the light beside it may have been its shadow's: none of the frame
/// before's is taken, and the pixel has this frame's, from the same surface close by.
fn takes_this_frame_alone(ours: &Lit, new: &impl Fn(usize) -> bool, raw: f32) {
    let brighter = |k: usize| (0..ours.known.len()).filter(|&i| new(i) && ours.light[k][i][0] > 4.001).count();
    assert_eq!([brighter(0), brighter(1)], [0; 2], "nothing of the frame before");
    let after = error(&ours.light[0], new);
    println!("diffuse: a sample is {raw} from the wall's, the engine's {after}");
    assert!(after < 0.6 * raw, "{raw}, {after}");
}

/// The sky down to row `rows`, and a tile left out.
fn with_sky(rows: u32) -> (Scene, impl Fn(usize) -> bool) {
    let size = SMALL;
    let mut scene = Scene::settled(size, 5);
    (0..(rows * size.w) as usize).for_each(|i| scene.distance[i] = 0.0);
    (scene.tiles[630], scene.tiles[631]) = (1, 1);
    scene.masked[(2 * size.w / 16 + 3) as usize] = 1;
    (scene, move |i| {
        let (x, y) = (i as u32 % size.w, i as u32 / size.w);
        y < rows || (x / 16, y / 16) == (3, 2)
    })
}

fn is_cleared(lit: &Lit, cleared: &impl Fn(usize) -> bool) {
    for i in (0..lit.known.len()).filter(|&i| cleared(i)) {
        assert_eq!(lit.light[0][i], [0.0; 3], "{i}");
        assert_eq!(lit.light[2][i], [0.0; 3], "{i}: the light through it");
        assert_eq!((lit.distance[i], lit.normal[2 * i], lit.normal[2 * i + 1]), (5000.0, 0.0, 0.0), "{i}");
        assert_eq!((lit.known[i], lit.specular[i], lit.light[1][i]), (0xEE, [LEFT; 3], [LEFT; 3]), "{i}: left alone");
    }
}

/// On Windows' software card, without the title's shaders.
mod alone {
    use super::*;

    #[test]
    fn a_wall_that_comes_into_view_starts_from_the_light_beside_it() {
        let card = Card::software();
        let (scene, new) = behind_a_post(SMALL, 7);
        // (The exposures make 1 of this frame's light.)
        let raw = [0, 1].map(|k| error(&scene.light[k], &new));
        assert!(raw.iter().all(|r| *r > 1.5), "{raw:?}");
        starts_settled(&card.run(&card.ours, &scene), &new, raw);
    }

    #[test]
    fn a_wall_behind_something_that_moves_takes_this_frame_s_light_alone() {
        let card = Card::software();
        let (scene, new) = behind_what_moves(8);
        takes_this_frame_alone(&card.run(&card.ours, &scene), &new, error(&scene.light[0], &new));
    }

    /// A pixel with a settled history is held to that and not to its neighbours: its light is between its own sample and
    /// its own past.
    #[test]
    fn a_settled_pixel_keeps_its_own_past() {
        let card = Card::software();
        let (mut scene, new) = behind_a_post(SMALL, 9);
        // (Rough, so that the title's rule lets every frame of the history count.)
        scene.rough = SMALL.pixels(|_| 0x8F);
        let lit = card.run(&card.ours, &scene);
        // Away from the post, the wall's history is of 15 frames and its light 1.
        let far = |i: usize| (100..200).contains(&(i as u32 % SMALL.w)) && (4..60).contains(&(i as u32 / SMALL.w)) && !new(i);
        let after = error(&lit.light[0], far);
        assert!(after < 0.35, "{after}");
        assert!(starts(&lit, far, 1) == 0 && (0..SMALL.count()).filter(|&i| far(i)).all(|i| lit.known[i] >> 6 == 0));
        let blended = (0..SMALL.count())
            .filter(|&i| far(i))
            .all(|i| if scene.light[0][i][0] == 0.0 { lit.light[0][i][0] < 1.0 } else { lit.light[0][i][0] > 1.0 });
        assert!(blended, "each pixel's own sample shows in it");
    }

    /// A pixel whose history is of a few frames takes this frame's light as a mean of what is close by: it is nearer to the
    /// wall's than its own sample would make it, four frames weighed as one.
    #[test]
    fn a_young_history_takes_this_frame_s_light_as_a_mean() {
        let card = Card::software();
        let (mut scene, _) = behind_a_post(SMALL, 10);
        scene.rough = SMALL.pixels(|_| 0x8F);
        scene.known_before = SMALL.pixels(|_| 3);
        let lit = card.run(&card.ours, &scene);
        let far = |i: usize| (100..200).contains(&(i as u32 % SMALL.w)) && (4..60).contains(&(i as u32 / SMALL.w));
        assert_eq!(starts(&lit, far, 4), 100 * 56);
        // Blended by their roots above 1, as the title does: 0 or 4 with three times 1.
        let alone: Vec<Colour> = scene.light[0].iter().map(|c| [if c[0] == 0.0 { 0.75 } else { 1.25f32.powi(2) }; 3]).collect();
        let (alone, after) = (error(&alone, far), error(&lit.light[0], far));
        println!("its own sample leaves it {alone} from the wall's, the mean {after}");
        assert!(after < 0.6 * alone, "{alone}, {after}");
    }

    #[test]
    fn what_has_no_surface_is_cleared_whole() {
        let card = Card::software();
        let (scene, cleared) = with_sky(9);
        let lit = card.run(&card.ours, &scene);
        is_cleared(&lit, &cleared);
        // From row 10: a texel of half the resolution is written by the first of its rows.
        for i in (10 * SMALL.w as usize..SMALL.count()).filter(|&i| !cleared(i)) {
            assert!((9.0..11.0).contains(&lit.distance[i].abs()) && lit.normal[2 * i] != 0.0, "{i}: a surface of the scene's");
        }
    }
}

/// Beside the title's own program, on the computer's own card.
mod beside {
    use super::*;

    const EVERY: fn(usize) -> bool = |_| true;

    #[test]
    #[ignore = "needs the title's shaders (SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin) and a card with waves of 32 lanes"]
    fn a_pixel_with_a_settled_history_has_the_title_s_light() {
        let card = Card::own();
        for seed in 1..=4 {
            let mut scene = Scene::settled(SMALL, seed);
            let kept = kept(&scene, &card.run(card.title(), &scene));
            let packed = seed % 2 == 0;
            if packed {
                scene.set(44, 1);
                scene.tonemap[168] = 1;
            }
            let mut still = scene.clone();
            still.set(32, 0);
            let [title, ours] = card.both(&still);
            alike("without the frame before", compare(SMALL, &title, &ours, EVERY), packed);

            let [title, ours] = card.both(&scene);
            let with = compare(SMALL, &title, &ours, |i| kept[i]);
            assert!(with.1 > 8000, "{}", with.1);
            alike("with it", with, packed);
            // A pixel with none is given this frame's light from close by, and all else as the title has it.
            let (most, count) = compare(SMALL, &title, &ours, |i| !kept[i]);
            assert!(count > 1000 && most[3] > 0.1, "{most:?}");
            alike("the rest of a pixel without", ([most[0], most[1], most[2], 0.0, most[4], most[5], most[6]], count), packed);
        }
    }

    #[test]
    #[ignore = "needs the title's shaders (SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin) and a card with waves of 32 lanes"]
    fn what_the_title_clears_is_cleared_whole() {
        let card = Card::own();
        for rows in [8, 9] {
            let (scene, cleared) = with_sky(rows);
            let [title, ours] = card.both(&scene);
            is_cleared(&title, &cleared);
            is_cleared(&ours, &cleared);
            let kept = kept(&scene, &title);
            alike("the others", compare(SMALL, &title, &ours, |i| i >= 10 * SMALL.w as usize && !cleared(i) && kept[i]), false);
        }
    }

    #[test]
    #[ignore = "needs the title's shaders (SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin) and a card with waves of 32 lanes"]
    fn a_wall_that_comes_into_view_is_four_times_nearer_its_light() {
        let card = Card::own();
        let (scene, new) = behind_a_post(SMALL, 7);
        let [title, ours] = card.both(&scene);
        let all = (0..SMALL.count()).filter(|&i| new(i)).count();
        assert_eq!((starts(&title, &new, 1), starts(&title, &new, 9)), (all, 0), "the title's starts with the one frame");
        starts_settled(&ours, &new, [0, 1].map(|k| error(&title.light[k], &new)));

        let (scene, new) = behind_what_moves(8);
        let [title, ours] = card.both(&scene);
        takes_this_frame_alone(&ours, &new, error(&title.light[0], &new));
    }

    /// What it costs: `[median, least]` milliseconds of the title's and of the engine's, at the sizes the light is made at for
    /// 1080p and 1440p with DLSS Quality, and for 1440p without. A wall and a post in front of it, with pictures as small in
    /// memory as a game's. `SUSPECT_TEST_PROBE_RESOLVE` names another build of the program to time ([`Card::own`]).
    #[test]
    #[ignore = "needs the title's shaders (SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin) and a card with waves of 32 lanes"]
    fn its_time_beside_the_title_s() {
        let card = Card::own();
        for size in [Size { w: 1280, h: 720 }, Size { w: 1712, h: 960 }, Size { w: 2560, h: 1440 }] {
            let mut sliding = behind_a_post(size, 1).0;
            sliding.compact = true;
            sliding.set(44, 1);
            sliding.tonemap[168] = 1;
            let mut still = sliding.clone();
            still.moved = [0.0; 3];
            still.distance_before.clone_from(&still.distance);
            still.known_before = size.pixels(|i| class(still.material[i]) << 6 | 15);
            let across = |i: usize| (i as u32 % size.w) as f32 / size.w as f32;
            let with_history = |of: &dyn Fn(usize, u8) -> u8| {
                let mut scene = still.clone();
                scene.known_before = still.known_before.iter().enumerate().map(|(i, &k)| of(i, k)).collect();
                scene
            };
            // (The other class: nothing of the pixel's own to go on from.)
            let turning = with_history(&|i, k| match across(i) {
                x if x > 0.95 => k ^ 64,
                x if x > 0.8 => k & 0xF0 | 3,
                _ => k,
            });
            let young = with_history(&|_, k| k & 0xF0 | 3);
            let nothing = with_history(&|_, k| k ^ 64);
            for (what, scene) in [
                ("standing still", &still),
                ("sliding, a 64th of the picture new", &sliding),
                ("turning fast, a 20th new and three behind it", &turning),
                ("all of it three frames old", &young),
                ("all of it new", &nothing),
            ] {
                let [title, ours] = [card.title(), &card.ours].map(|resolve| card.send(resolve, scene, 60).1);
                println!("{}x{} {what}: the title's {title:.3?} ms, the engine's {ours:.3?} ms", size.w, size.h);
                assert!(title[1] > 0.0 && ours[1] > 0.0);
            }
        }
    }
}