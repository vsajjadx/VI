//! The finished picture's whole way through [`super::painted`] on Windows' software device (WARP), with a stand-in for
//! NGX's model: no card is needed and nothing is shown. What comes out is compared, code by code, with the same sums done
//! here in 64 bits. Each test runs in a process of its own: what neural rendering is asked for is read once.

use super::super::whole_way::stand_in::{self, Answer};
use super::super::{DLL_NAME, FIRST, MADE, ask_scale, on, over_the_upscaler, scale, status};
use super::*;
use crate::barriers::{ACCESS_COPY_DEST, ACCESS_COPY_SOURCE, LAYOUT_COMMON, around, record_textures};
use crate::cardmem::isolated_gpu_test_env;
use crate::hudless;
use windows::Win32::Graphics::Dxgi::Common::*;

type Codes = [u32; 4];
type Paint<'a> = &'a dyn Fn(u32, u32) -> Codes;

const SDR: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UNORM;
const TEN: DXGI_FORMAT = DXGI_FORMAT_R10G10B10A2_UNORM;

/// The highest code of a channel of colour in `format`.
fn most(format: DXGI_FORMAT) -> u32 {
    if matches!(format.0, 23 | 24) { 1023 } else { 255 }
}

fn packed(format: DXGI_FORMAT, [r, g, b, a]: Codes) -> u32 {
    match format.0 {
        23 | 24 => r | g << 10 | b << 20 | a << 30,
        87 | 90 | 91 => b | g << 8 | r << 16 | a << 24,
        _ => r | g << 8 | b << 16 | a << 24,
    }
}

fn unpacked(format: DXGI_FORMAT, word: u32) -> Codes {
    let byte = |at: u32| word >> at & 255;
    match format.0 {
        23 | 24 => [word & 1023, word >> 10 & 1023, word >> 20 & 1023, word >> 30],
        87 | 90 | 91 => [byte(16), byte(8), byte(0), byte(24)],
        _ => [byte(0), byte(8), byte(16), byte(24)],
    }
}

/// What the shader does, in 64 bits.
mod sums {
    type Light = [f64; 3];

    pub const K: f64 = 0.05;
    pub const BLACK: f64 = 0.0005;
    const TO_709: [Light; 3] = [[1.6604910, -0.5876411, -0.0728499], [-0.1245505, 1.1328999, -0.0083494], [-0.0181508, -0.1005789, 1.1187297]];
    const TO_2020: [Light; 3] = [[0.6274040, 0.3292820, 0.0433136], [0.0690970, 0.9195400, 0.0113612], [0.0163916, 0.0880132, 0.8955950]];

    fn times(by: &[Light; 3], v: Light) -> Light {
        by.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
    }

    pub fn linear(code: f64) -> f64 {
        if code <= 0.04045 { code / 12.92 } else { ((code + 0.055) / 1.055).powf(2.4) }
    }

    pub fn srgb(light: f64) -> f64 {
        let v = light.clamp(0.0, 1.0);
        if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
    }

    pub fn nits(code: f64) -> f64 {
        let p = code.powf(1.0 / 78.84375);
        10000.0 * ((p - 0.8359375).max(0.0) / (18.8515625 - 18.6875 * p)).powf(1.0 / 0.1593017578125)
    }

    /// The picture's light, white at 1: `white` is HDR10's paper white, and none is SDR.
    pub fn light(code: Light, white: Option<f64>) -> Light {
        match white {
            Some(white) => times(&TO_709, code.map(nits)).map(|v| v / white),
            None => code.map(linear),
        }
    }

    pub fn code(light: Light, white: Option<f64>) -> Light {
        match white {
            Some(white) => times(&TO_2020, light).map(|v| crate::hdr::pq_encode(v.max(0.0) * white)),
            None => light.map(srgb),
        }
    }

    /// The model's picture of a pixel, as sRGB codes from 0 to 1.
    pub fn shown(code: Light, white: Option<f64>) -> Light {
        let v = light(code, white).map(|v| v.max(0.0));
        let most = v.into_iter().fold(0.0, f64::max);
        let pressed = if white.is_some() { (most * most + 1.0).sqrt() } else { 1.0 };
        v.map(|v| srgb(v / pressed))
    }

    fn smooth(part: f64) -> f64 {
        let part = part.clamp(0.0, 1.0);
        part * part * (3.0 - 2.0 * part)
    }

    /// `to`, with 95 % of each channel of a light left: one from a code of 0.6 on, whole from 0.9.
    fn kept(before: Light, to: Light, hdr10: bool) -> Light {
        let most = before.into_iter().fold(0.0, f64::max);
        let level = srgb(if hdr10 { most / (most * most + 1.0).sqrt() } else { most });
        let least = before.map(|v| v * 0.95 * smooth((level - 0.6) / 0.3));
        let part = |c: usize| if to[c] < least[c] { (least[c] - to[c]) / (before[c] - to[c]).max(1e-6) } else { 0.0 };
        let part = part(0).max(part(1)).max(part(2));
        std::array::from_fn(|c| to[c] + (before[c] - to[c]) * part)
    }

    /// The pixel with the model's change on it.
    pub fn laid(was: Light, shown: Light, given: Light, white: Option<f64>) -> Light {
        if given == shown {
            return was;
        }
        let from = light(was, white);
        let before = from.map(|v| v.max(0.0));
        let mut to: Light = std::array::from_fn(|c| (before[c] + K) * (linear(given[c]) + K) / (linear(shown[c]) + K) - K);
        if white.is_some() {
            let luma = |v: Light| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
            let (now, most) = (luma(to.map(|v| v.max(0.0))), luma(before) * 2.0 + 0.02);
            if now > most {
                to = to.map(|v| v * most / now);
            }
        }
        let to = kept(before, to.map(|v| v.max(0.0)), white.is_some());
        let there = smooth(before.into_iter().fold(0.0, f64::max) / BLACK);
        let to = std::array::from_fn(|c| from[c] + (to[c].max(0.0) + from[c].min(0.0) - from[c]) * there);
        // The published matrices undo each other to six digits, which on a dark channel of a strong colour is some codes
        // of PQ: only the difference counts.
        let (to, from) = (code(to, white), code(from, white));
        std::array::from_fn(|c| (was[c] + to[c] - from[c]).clamp(0.0, 1.0))
    }
}

/// The camera's in the frames of these tests, in render pixels.
const JITTER: [f32; 2] = [0.25, -0.375];

/// A picture the title presents, with a depth and vectors of nothing.
struct Stage {
    host: &'static Host,
    size: [u32; 2],
    shown: HostTexture,
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
}

impl Stage {
    fn new(host: &'static Host, size: [u32; 2], format: DXGI_FORMAT) -> Stage {
        let texture = |format, state| texture(&host.device, size, format, state).unwrap();
        Stage {
            host,
            size,
            shown: HostTexture::own(plain(host, size, format, D3D12_RESOURCE_STATE_COMMON), 0),
            depth: texture(DXGI_FORMAT_R32_FLOAT, READ),
            vectors: texture(DXGI_FORMAT_R16G16_FLOAT, READ),
        }
    }

    fn guides(&self, serial: u64, reset: bool) -> Guides {
        Guides {
            depth: self.depth.clone(),
            vectors: self.vectors.clone(),
            render: [self.size[0] / 2, self.size[1] / 2],
            vectors_size: self.size,
            vectors_scale: [1.0; 2],
            jitter: JITTER,
            reset,
            depth_inverted: true,
            serial,
            keep: Arc::new(()),
        }
    }

    /// The title presents `pixel`'s picture.
    fn show(&self, pixel: Paint) {
        write(self.host, &self.shown.texture, D3D12_RESOURCE_STATE_COMMON, pixel);
    }

    /// The present's hook as [`paint`] has it, with the stand-in for NGX's and the inputs of dispatch `serial`.
    fn paint(&self, serial: u64, reset: bool) -> Option<Arc<HostTexture>> {
        let (ngx, guides) = (stand_in::ngx(), self.guides(serial, reset));
        with_interface(&self.shown, false, |interface| painted(self.host, &ngx, &self.shown, interface, &guides))
    }

    /// The model's two pictures of the last frame, as codes from 0 to 1.
    fn models(&self) -> [Vec<[f64; 3]>; 2] {
        let (shown, given) = {
            let state = state();
            let pictures = state.pictures.as_ref().expect("the model's pictures");
            (pictures.shown.clone(), pictures.given.clone())
        };
        [(shown, READ), (given, WRITE)].map(|(picture, rest)| {
            // SAFETY: a plain query.
            if unsafe { picture.GetDesc() }.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                let light = |half: u16| f64::from(crate::primitive::half_to_f32(half));
                read_as(self.host, &picture, rest, |[r, g, b, _]: [u16; 4], _| [light(r), light(g), light(b)])
            } else {
                read(self.host, &picture, rest).into_iter().map(|p| part(p, SDR)).collect()
            }
        })
    }
}

/// A pixel's colour as codes from 0 to 1.
fn part(codes: Codes, format: DXGI_FORMAT) -> [f64; 3] {
    [0, 1, 2].map(|c| f64::from(codes[c]) / f64::from(most(format)))
}

/// A texture that shaders do not write, as the title's.
fn plain(host: &Host, [width, height]: [u32; 2], format: DXGI_FORMAT, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: width.into(),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a plain texture of these tests'.
    unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut made) }.unwrap();
    made.unwrap()
}

/// `texture`'s size, format, row pitch in a buffer, and its place in `buffer`.
fn placed(texture: &ID3D12Resource, buffer: &ID3D12Resource) -> ([u32; 2], DXGI_FORMAT, u32, D3D12_TEXTURE_COPY_LOCATION) {
    // SAFETY: a plain query.
    let desc = unsafe { texture.GetDesc() };
    let (size, pitch) = ([desc.Width as u32, desc.Height], (desc.Width as u32 * 4).next_multiple_of(256));
    assert_ne!(desc.Format, DXGI_FORMAT_R16G16B16A16_FLOAT, "pixels of four bytes");
    let typed = crate::host::swap_format(desc.Format).unwrap_or(desc.Format);
    let place = D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: a borrowed pointer, as the description takes it.
        pResource: unsafe { std::mem::transmute_copy(buffer) },
        Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
            PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                Offset: 0,
                Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: typed, Width: size[0], Height: size[1], Depth: 1, RowPitch: pitch },
            },
        },
    };
    (size, desc.Format, pitch, place)
}

fn whole(texture: &ID3D12Resource) -> D3D12_TEXTURE_COPY_LOCATION {
    D3D12_TEXTURE_COPY_LOCATION {
        // SAFETY: as in [`placed`].
        pResource: unsafe { std::mem::transmute_copy(texture) },
        Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
        Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
    }
}

/// `copy` on a list of its own, with `texture`, which rests in `rest`, in state `state` round it.
fn on_a_list(host: &Host, texture: &ID3D12Resource, rest: D3D12_RESOURCE_STATES, state: D3D12_RESOURCE_STATES, copy: impl FnOnce(&ID3D12GraphicsCommandList)) {
    let list = host.new_list().unwrap();
    list.mark_work();
    let l = &list.list;
    // The title's have a layout, as in play; ours a state.
    let titles = rest == D3D12_RESOURCE_STATE_COMMON;
    let access = if state == D3D12_RESOURCE_STATE_COPY_DEST { ACCESS_COPY_DEST } else { ACCESS_COPY_SOURCE };
    let [there, back] = around(texture, FIRST, LAYOUT_COMMON, access);
    // SAFETY: an open list and a live texture.
    unsafe {
        if titles {
            record_textures(l, &[there]);
        } else if rest != state {
            l.ResourceBarrier(&[transition(texture, rest, state)]);
        }
        copy(l);
        if titles {
            record_textures(l, &[back]);
        } else if rest != state {
            l.ResourceBarrier(&[transition(texture, state, rest)]);
        }
    }
    list.close();
    if host.debug_layer() {
        assert_eq!(host.log_messages(), None, "the debug layer's first error");
    }
    host.execute(&[&list]);
    // SAFETY: a plain query.
    unsafe { host.device.GetDeviceRemovedReason() }.expect("the device is well");
}

fn write(host: &Host, texture: &ID3D12Resource, rest: D3D12_RESOURCE_STATES, pixel: Paint) {
    // SAFETY: a plain query.
    let height = unsafe { texture.GetDesc() }.Height;
    let (upload, data) = host.upload_buffer(crate::hostmem::Pool::Upload, u64::from(height) * 64 * 1024).unwrap();
    let ([width, height], format, pitch, from) = placed(texture, &upload);
    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
        // SAFETY: the buffer holds `height` rows of `pitch` bytes.
        unsafe { data.add((y * pitch + x * 4) as usize).cast::<u32>().write(packed(format, pixel(x, y))) };
    }
    on_a_list(host, texture, rest, D3D12_RESOURCE_STATE_COPY_DEST, |l| {
        // SAFETY: two live resources, alive until the list has run.
        unsafe { l.CopyTextureRegion(&whole(texture), 0, 0, 0, &from, None) };
    });
}

fn read(host: &Host, texture: &ID3D12Resource, rest: D3D12_RESOURCE_STATES) -> Vec<Codes> {
    read_as(host, texture, rest, |word: u32, format| unpacked(format, word))
}

/// `pixel` of each of `texture`'s, which are `P`'s size.
fn read_as<P: Copy, T>(host: &Host, texture: &ID3D12Resource, rest: D3D12_RESOURCE_STATES, pixel: impl Fn(P, DXGI_FORMAT) -> T) -> Vec<T> {
    let mut back = None;
    on_a_list(host, texture, rest, D3D12_RESOURCE_STATE_COPY_SOURCE, |l| back = crate::capture::read_back(&host.device, l, texture));
    let (buffer, footprint) = back.expect("a read-back");
    let at = footprint.Footprint;
    // SAFETY: a plain query.
    let format = unsafe { texture.GetDesc() }.Format;
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy has run, and the buffer holds its rows.
    unsafe {
        buffer.Map(0, None, Some(&mut data)).unwrap();
        let places = (0..at.Height).flat_map(|y| (0..at.Width).map(move |x| y as usize * at.RowPitch as usize + x as usize * size_of::<P>()));
        let pixels = places.map(|i| pixel(data.cast::<u8>().add(i).cast::<P>().read(), format)).collect();
        buffer.Unmap(0, None);
        pixels
    }
}

/// Every code of each channel, in hues of all kinds, HDR10's far outside BT.709 among them.
fn codes(format: DXGI_FORMAT) -> impl Fn(u32, u32) -> Codes {
    let most = most(format);
    move |x, y| {
        let v = (x + y * 256) % (most + 1);
        let hue = [[1, 1, 1], [1, 0, 0], [0, 1, 0], [0, 0, 1], [4, 2, 1], [1, 3, 4], [4, 4, 1], [3, 4, 3]][(y / 4 % 8) as usize];
        let [r, g, b] = hue.map(|part| if part < 2 { v * part } else { v * part / 4 });
        [r, g, b, (x + y) % if most == 1023 { 4 } else { 256 }]
    }
}

fn answer(answer: Answer) {
    *stand_in::ANSWER.lock().unwrap() = answer;
}

/// Works at `scale` from the next frame on.
fn settle(at: f32) {
    ask_scale(Some(at.into()));
    while scale::now() != at {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// How many codes the result may be off by: half a one is the rounding, and PQ's sums in 32 bits are the rest, the most on
/// the dark channel of a strong colour.
fn allowed(hdr10: bool) -> f64 {
    if hdr10 { 1.0 } else { 0.6 }
}

/// How many codes a channel of the picture is off by. In HDR10 less than a thousandth of a nit is nothing: beside a strong
/// channel 32 bits do not hold a dark one finer, and near 0 PQ makes codes of it.
fn off(is: u32, wants: f64, format: DXGI_FORMAT, hdr10: bool) -> f64 {
    let most = f64::from(most(format));
    let is = f64::from(is) / most;
    if hdr10 && (sums::nits(is) - sums::nits(wants)).abs() < 0.001 { 0.0 } else { (is - wants).abs() * most }
}

/// A number the last evaluation was given.
fn given(name: &str) -> u64 {
    stand_in::GIVEN.lock().unwrap().as_ref().expect("an evaluation")[name.as_bytes()]
}

/// The title was told that `upscaler` answers, at half the size.
fn upscaled_by(upscaler: u32) {
    crate::dlss::set_taken_for_test(Some(upscaler), Some(0.5));
}

/// `test` in a process of its own on the software device, with neural rendering on over the finished picture.
fn on_warp(name: &str, test: impl FnOnce(&'static Host)) {
    on_warp_with_lights(name, None, test);
}

/// [`on_warp`] with this `SUSPECT_DLSS_NR_LIGHTS`.
fn on_warp_with_lights(name: &str, lights: Option<&str>, test: impl FnOnce(&'static Host)) {
    let folder = std::env::temp_dir().join(format!("suspect-nr-present-{}", name.rsplit("::").next().unwrap()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(DLL_NAME), b"stub").unwrap();
    let env = [
        ("SUSPECT_TEST_WARP", Some("1")),
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_PLACE", Some("picture")),
        ("SUSPECT_DLSS_NR_ROUTE", None),
        ("SUSPECT_DLSS_NR_PATH", None),
        ("SUSPECT_DLSS_NR_DIR", folder.to_str()),
        ("SUSPECT_DLSS_NR_LIGHTS", lights),
        // A PC short of memory would only wait.
        ("SUSPECT_DLSS_NR_COMMIT_MB", Some("0")),
        ("SUSPECT_HDR", Some("1")),
        ("SUSPECT_HDR_TONEMAP", None),
        ("SUSPECT_HDR_GAME_NITS", None),
        ("SUSPECT_FG_HUDLESS", None),
    ];
    isolated_gpu_test_env(name, None, &env, || {
        suspect_core::logging::init();
        let Some(host) = crate::host::host() else {
            eprintln!("skip: no D3D12 device");
            return;
        };
        if host.debug_layer() {
            // What it had to say of the device itself.
            host.log_messages();
        }
        assert!(on() && super::super::on_the_picture() && !over_the_upscaler());
        // A display of 1000 nits, whatever this PC's is, and DLSS as the title was last told.
        crate::tonemap::set(crate::tonemap::Field::Flags, 1.0);
        crate::tonemap::set(crate::tonemap::Field::PeakNits, 1000.0);
        upscaled_by(crate::dlss::DLSS);
        test(host);
    });
    let _ = std::fs::remove_dir_all(&folder);
}

/// The pictures a title may present: the format, and whether the display is sent HDR10.
const KINDS: [(DXGI_FORMAT, bool); 8] = [
    (SDR, false),
    (DXGI_FORMAT_R8G8B8A8_TYPELESS, false),
    (DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, false),
    (DXGI_FORMAT_B8G8R8A8_UNORM, false),
    (DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, false),
    (TEN, false),
    (TEN, true),
    (DXGI_FORMAT_R10G10B10A2_TYPELESS, true),
];

#[test]
fn only_its_own_word_chooses_the_finished_picture() {
    assert!(parse_place(Some("picture")) && parse_place(Some(" Picture ")));
    for other in [None, Some(""), Some("light"), Some("1"), Some("on"), Some("upscaler")] {
        assert!(!parse_place(other), "{other:?}");
    }
}

#[test]
fn the_pictures_it_is_run_over_are_sdr_and_hdr10() {
    let of = |format, hdr10| kind(DXGI_FORMAT(format), hdr10).map(|k| (k.view.0, k.decoded, k.codes.0));
    for (format, wanted) in [(27, (28, false, 28)), (28, (28, false, 28)), (29, (29, true, 28)), (87, (87, false, 87)), (90, (87, false, 87)), (91, (91, true, 87)), (23, (24, false, 24)), (24, (24, false, 24))] {
        assert_eq!(of(format, false), Some(wanted), "format {format}");
        assert_eq!(of(format, true), (wanted.2 == 24).then_some(wanted), "format {format}, HDR10");
        // What is written is what the present makes its swap chain of.
        assert_eq!(crate::host::swap_format(DXGI_FORMAT(format)), Some(DXGI_FORMAT(wanted.2)));
    }
    // Half floats inside for a picture of 10 bits, SDR or HDR10.
    for (format, hdr10) in KINDS {
        assert_eq!(kind(format, hdr10).unwrap().inside().0, if most(format) == 1023 { 10 } else { 28 }, "format {}", format.0);
    }
    // Half floats, whole numbers and unknown ones.
    for format in [0, 9, 10, 25, 30, 41, 88] {
        assert_eq!((of(format, false), of(format, true)), (None, None), "format {format}");
    }
}

/// With either of the two settings missing the present, the frame generators' inputs and the copies are asked for nothing.
#[test]
fn without_it_nothing_is_asked_of_the_present() {
    let name = concat!(module_path!(), "::without_it_nothing_is_asked_of_the_present");
    for (enabled, place) in [(None, None), (None, Some("picture")), (Some("1"), None), (Some("1"), Some("light"))] {
        let env = [("SUSPECT_DLSS_NR", enabled), ("SUSPECT_DLSS_NR_PLACE", place), ("SUSPECT_DLSS_NR_ROUTE", None)];
        isolated_gpu_test_env(name, None, &env, || {
            hudless::update_wanted();
            assert!(!super::super::on_the_picture());
            assert_eq!(over_the_upscaler(), std::env::var("SUSPECT_DLSS_NR").is_ok());
            assert!(!hudless::wanted() && !hudless::for_generators() && !crate::dlssfg::inputs_wanted_for_test());
            assert!(!kept());
        });
    }
}

#[test]
fn a_model_that_changes_nothing_gives_every_code_back() {
    on_warp(concat!(module_path!(), "::a_model_that_changes_nothing_gives_every_code_back"), |host| {
        let mut serial = 0;
        for (format, hdr10) in KINDS {
            crate::hdr::set_active(hdr10);
            let stage = Stage::new(host, [256, 128], format);
            stage.show(&codes(format));
            for at in [1.0, 0.75, 0.5, 0.25] {
                settle(at);
                serial += 1;
                let laid = stage.paint(serial, false).unwrap_or_else(|| panic!("format {} at {at}: {}", format.0, status()));
                for (i, is) in read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON).into_iter().enumerate() {
                    let was = codes(format)(i as u32 % 256, i as u32 / 256);
                    assert_eq!(is, was, "format {}, HDR10 {hdr10}, at {at}: pixel {i}", format.0);
                }
            }
        }
        // Codes of all kinds, and three of HDR10's near the edge of its colours, on which the sums alone are some codes off.
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut some = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for (format, hdr10) in [(SDR, false), (TEN, false), (TEN, true)] {
            crate::hdr::set_active(hdr10);
            let mut picture: Vec<Codes> = (0..256 * 128).map(|_| some()).map(|v| [v as u32 & most(format), (v >> 10) as u32 & most(format), (v >> 20) as u32 & most(format), 1]).collect();
            if most(format) == 1023 {
                picture[..3].copy_from_slice(&[[24, 1003, 795, 1], [1023, 0, 900, 1], [3, 1000, 2, 1]]);
            }
            let of = |x: u32, y: u32| picture[(y * 256 + x) as usize];
            let stage = Stage::new(host, [256, 128], format);
            stage.show(&of);
            for at in [1.0, 0.5] {
                settle(at);
                serial += 1;
                let laid = stage.paint(serial, false).unwrap_or_else(|| panic!("format {} at {at}: {}", format.0, status()));
                let moved = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON).into_iter().zip(&picture).position(|(is, was)| is != *was);
                assert_eq!(moved.map(|i| picture[i]), None, "format {}, HDR10 {hdr10}, at {at}", format.0);
            }
        }
        assert_eq!(RUNS.load(Relaxed), serial, "the model ran every time");
    });
}

/// The night, which 8 bits and a model that never answers black with black are hardest on.
#[test]
fn black_stays_black_and_a_dark_slope_has_no_steps() {
    on_warp(concat!(module_path!(), "::black_stays_black_and_a_dark_slope_has_no_steps"), |host| {
        let mut serial = 0;
        for (format, hdr10) in [(SDR, false), (TEN, false), (TEN, true)] {
            crate::hdr::set_active(hdr10);
            // A film's bars over a lit picture. The model answers with one code and a half of 255 all over.
            answer(Answer::Even(1.5 / 255.0));
            let bar = |y: u32| !(16..112).contains(&y);
            let film = move |x: u32, y: u32| if bar(y) { [0, 0, 0, 1] } else { [x % 200 + 40, y + 60, 90, 1] };
            let stage = Stage::new(host, [256, 128], format);
            stage.show(&film);
            for at in [1.0, 0.75, 0.5, 0.25] {
                settle(at);
                serial += 1;
                let laid = stage.paint(serial, false).unwrap_or_else(|| panic!("format {} at {at}: {}", format.0, status()));
                let out = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON);
                for (i, is) in out.iter().enumerate().filter(|(i, _)| bar(*i as u32 / 256)) {
                    assert_eq!(*is, [0, 0, 0, 1], "format {}, HDR10 {hdr10}, at {at}: pixel {i}", format.0);
                }
                assert!(out[256 * 64] != film(0, 64), "format {}, HDR10 {hdr10}, at {at}: the picture between them is changed", format.0);
            }
            if format != TEN {
                continue;
            }
            // A sky from black to some nits, every code of it, answered with one even code that half floats hold.
            settle(1.0);
            let even = 1.0 / 64.0;
            answer(Answer::Even(even));
            let sky = |x: u32, _: u32| [x / 2, x / 2, x / 2, 1];
            let stage = Stage::new(host, [640, 64], format);
            stage.show(&sky);
            serial += 1;
            let laid = stage.paint(serial, false).unwrap_or_else(|| panic!("format {}: {}", format.0, status()));
            let out = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON);
            let white = hdr10.then_some(203.0);
            let (mut worst, mut coarse) = (0.0f64, 0.0f64);
            for x in 0..640 {
                let code = part(sky(x, 0), format);
                let exact = sums::shown(code, white);
                let lays = |shown| sums::laid(code, shown, [f64::from(even); 3], white)[0] * 1023.0;
                worst = worst.max((f64::from(out[x as usize][0]) - lays(exact)).abs());
                // What 8 bits would have made of it: the test sees the steps it is here for.
                coarse = coarse.max((lays(exact.map(|v| (v * 255.0).round() / 255.0)) - lays(exact)).abs());
            }
            eprintln!("a dark slope, HDR10 {hdr10}: {worst:.2} of 1023 codes from the exact one at most, and {coarse:.2} with 8 bits between");
            // Half a code is the rounding; the rest is the half floats', where the model makes the most of the change.
            assert!(worst < 1.25 && coarse > 4.0, "HDR10 {hdr10}: {worst}, {coarse}");
        }
    });
}

#[test]
fn the_models_picture_and_its_change_are_right_in_sdr_and_hdr10() {
    on_warp(concat!(module_path!(), "::the_models_picture_and_its_change_are_right_in_sdr_and_hdr10"), |host| {
        answer(Answer::Grey);
        let mut serial = 0;
        for (format, hdr10) in KINDS {
            crate::hdr::set_active(hdr10);
            for nits in if hdr10 { &[203.0, 80.0, 400.0][..] } else { &[203.0] } {
                crate::tonemap::set(crate::tonemap::Field::GameNits, *nits);
                let white = hdr10.then_some(f64::from(*nits));
                let stage = Stage::new(host, [256, 128], format);
                stage.show(&codes(format));
                serial += 1;
                let laid = stage.paint(serial, false).unwrap_or_else(|| panic!("format {}: {}", format.0, status()));
                let [shown, given] = stage.models();
                let out = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON);
                let (mut worst_shown, mut worst_laid, mut worst_at) = (0.0f64, 0.0f64, String::new());
                for i in 0..out.len() {
                    let was = codes(format)(i as u32 % 256, i as u32 / 256);
                    let code = part(was, format);
                    assert_eq!(out[i][3], was[3], "the alpha stays");
                    let (wants, lays) = (sums::shown(code, white), sums::laid(code, shown[i], given[i], white));
                    for c in 0..3 {
                        worst_shown = worst_shown.max((shown[i][c] - wants[c]).abs() * 255.0);
                        let off = off(out[i][c], lays[c], format, hdr10);
                        if off > worst_laid {
                            (worst_laid, worst_at) = (off, format!("{was:?} became {:?}, not {lays:?}", out[i]));
                        }
                    }
                }
                eprintln!("format {}, HDR10 {hdr10}, white {nits}: the model's picture is off by {worst_shown:.3} codes at most, the result by {worst_laid:.3} ({worst_at})", format.0);
                // Half a code of 255 is the model's rounding in 8 bits, and far less in half floats.
                let shown_least = if most(format) == 1023 { 0.2 } else { 0.6 };
                assert!(worst_shown < shown_least && worst_laid < allowed(hdr10), "format {}, HDR10 {hdr10}, white {nits}: {worst_shown}, {worst_laid}", format.0);
            }
        }
        // In the player's words: the game's paper white is the same grey to the model whatever it is set to, and a light
        // of 4000 nits is not cut.
        for nits in [80.0, 203.0, 400.0] {
            let of = |nits_of: f64| sums::shown([crate::hdr::pq_encode(nits_of); 3], Some(nits))[0];
            assert!((of(nits) - 0.858).abs() < 0.002 && of(4000.0) < 1.0 && of(4000.0) > of(1000.0), "{nits}");
        }
    });
}

/// Every grey of an SDR picture answered with 160 of 255, and lights of HDR10 answered with 90: what is shown, and the
/// nits.
fn answered_with_a_grey(host: &'static Host) -> (Vec<u32>, Vec<f64>) {
    crate::hdr::set_active(false);
    answer(Answer::Even(160.0 / 255.0));
    let greys = Stage::new(host, [256, 64], SDR);
    greys.show(&|x, _| [x, x, x, 255]);
    let laid = greys.paint(1, false).unwrap_or_else(|| panic!("SDR: {}", status()));
    let shown = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON)[..256].iter().map(|p| p[0]).collect();
    crate::hdr::set_active(true);
    crate::tonemap::set(crate::tonemap::Field::GameNits, 200.0);
    answer(Answer::Even(90.0 / 255.0));
    let lights = Stage::new(host, [256, 64], TEN);
    let nits = |x: u32| [1000.0, 400.0, 20.0, 2.0][x as usize / 64];
    lights.show(&|x, _| {
        let code = (crate::hdr::pq_encode(nits(x)) * 1023.0).round() as u32;
        [code, code, code, 3]
    });
    let laid = lights.paint(2, false).unwrap_or_else(|| panic!("HDR10: {}", status()));
    let out = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON);
    (shown, [32, 96, 160, 224].map(|x| sums::nits(f64::from(out[x][1]) / 1023.0)).to_vec())
}

#[test]
fn a_light_the_model_turns_grey_keeps_its_brightness() {
    on_warp(concat!(module_path!(), "::a_light_the_model_turns_grey_keeps_its_brightness"), |host| {
        let (shown, nits) = answered_with_a_grey(host);
        assert!((248..=250).contains(&shown[255]), "255 answered with 160 is shown as {}", shown[255]);
        for (was, is) in shown.iter().enumerate().skip(8) {
            // Up to 0.6 of white, and where the model does not darken, the answer is shown as it is.
            assert!(*is >= 159 && (was > 160 || is.abs_diff(160) <= 1), "{was} is shown as {is}");
            assert!(is.abs_diff(shown[was - 1]) <= 6, "no edge between {} and {was}", was - 1);
        }
        assert!(nits[0] > 920.0 && nits[1] > 365.0, "{nits:?}");
        assert!(nits[2] < 45.0 && nits[3] < 25.0, "the rest keeps the answer, {nits:?}");
    });
}

#[test]
fn a_light_the_model_turns_grey_is_shown_grey_when_the_rule_is_off() {
    on_warp_with_lights(concat!(module_path!(), "::a_light_the_model_turns_grey_is_shown_grey_when_the_rule_is_off"), Some("0"), |host| {
        let (shown, nits) = answered_with_a_grey(host);
        assert!(shown[8..].iter().all(|is| is.abs_diff(160) <= 1), "{shown:?}");
        assert!(nits[0] < 250.0, "{nits:?}");
    });
}

#[test]
fn the_interface_stays_the_games_and_the_generators_get_a_pair() {
    on_warp(concat!(module_path!(), "::the_interface_stays_the_games_and_the_generators_get_a_pair"), |host| {
        answer(Answer::Grey);
        let mut serial = 0;
        for (format, hdr10, generators) in [(SDR, false, true), (SDR, false, false), (DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, false, true), (TEN, true, true)] {
            crate::hdr::set_active(hdr10);
            let what = format!("format {}, HDR10 {hdr10}, generators {generators}", format.0);
            let kind = kind(format, hdr10).unwrap();
            let step = most(format) / 255;
            let scene = move |x: u32, y: u32| [(40 + x / 2) * step, (30 + y) * step, 90 * step, 1];
            // White letters, and a panel that darkens the scene a little.
            let panel = |x: u32, y: u32| (100..180).contains(&x) && (40..90).contains(&y);
            let letter = |x: u32, y: u32| panel(x, y) && x % 8 < 3;
            let with = |x: u32, y: u32| {
                let [r, g, b, a] = scene(x, y);
                if letter(x, y) {
                    [most(format), most(format), most(format), a]
                } else if panel(x, y) {
                    [r - 20 * step, g - 20 * step, b - 20 * step, a]
                } else {
                    [r, g, b, a]
                }
            };
            let stage = Stage::new(host, [256, 128], format);
            stage.show(&with);
            let bare = Arc::new(plain(host, stage.size, kind.codes, COPY_REST));
            write(host, &bare, COPY_REST, &scene);
            hudless::as_if_copied(&stage.shown.texture, bare.clone(), generators);
            serial += 1;
            let laid = stage.paint(serial, false).unwrap_or_else(|| panic!("{what}: {}", status()));
            let [shown, given] = stage.models();
            let white = hdr10.then_some(203.0);
            let out = read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON);
            let pair = hudless::presented(&laid.texture);
            assert_eq!(pair.is_some(), generators, "{what}: only a generator gets the picture without the interface");
            assert!(hudless::presented(&stage.shown.texture).is_none(), "{what}: the title's is gone");
            let pair = pair.map(|pair| read(host, &pair, COPY_REST));
            let mut changed = 0;
            for i in 0..out.len() {
                let (x, y) = (i as u32 % 256, i as u32 / 256);
                let without = part(scene(x, y), format);
                // The model saw no interface.
                let wants = sums::shown(without, white);
                let lays = sums::laid(without, shown[i], given[i], white);
                for c in 0..3 {
                    assert!((shown[i][c] - wants[c]).abs() * 255.0 < 0.6, "{what}: the model is shown the scene, {x} {y}");
                }
                if panel(x, y) {
                    assert_eq!(out[i], with(x, y), "{what}: the interface, {x} {y}");
                } else {
                    for c in 0..3 {
                        assert!(off(out[i][c], lays[c], format, hdr10) < allowed(hdr10), "{what}: the scene, {x} {y}");
                    }
                    changed += u32::from(out[i] != with(x, y));
                    if let Some(pair) = &pair {
                        assert_eq!(pair[i], out[i], "{what}: the same scene in both, {x} {y}");
                    }
                }
            }
            assert!(changed > 20_000, "{what}: the model's change is there, {changed}");
            // Back in its place, where the next copy is made into it.
            assert_eq!(read(host, &bare, COPY_REST)[0], scene(0, 0));
        }
        // A frame the model does not run over: the title's copy goes back to the generators, and to nobody else.
        let stage = Stage::new(host, [256, 128], SDR);
        for generators in [true, false] {
            let bare = Arc::new(plain(host, stage.size, SDR, COPY_REST));
            hudless::as_if_copied(&stage.shown.texture, bare.clone(), generators);
            assert!(with_interface(&stage.shown, false, |interface| interface.apart().cloned().and(None)).is_none());
            assert_eq!(hudless::presented(&stage.shown.texture).is_some_and(|back| Arc::ptr_eq(&back, &bare)), generators);
        }
    });
}

#[test]
fn sizes_change_the_upscaler_goes_and_a_model_that_refuses_leaves_the_games_picture() {
    on_warp(concat!(module_path!(), "::sizes_change_the_upscaler_goes_and_a_model_that_refuses_leaves_the_games_picture"), |host| {
        let mut serial = 10;
        // A new resolution, parts of the size, HDR10 switched in play, and the first again.
        for (size, format, hdr10, at) in [([640, 360], SDR, false, 1.0), ([800, 450], SDR, false, 1.0), ([800, 450], SDR, false, 0.5), ([800, 450], TEN, true, 0.5), ([640, 360], SDR, false, 1.0)] {
            crate::hdr::set_active(hdr10);
            settle(at);
            let stage = Stage::new(host, size, format);
            stage.show(&codes(format));
            for n in 0..6 {
                serial += 1;
                let laid = stage.paint(serial, n == 4).unwrap_or_else(|| panic!("{size:?} at {at}: {}", status()));
                assert_eq!(given("DLSSNR.Reset"), u64::from(n == 0 || n == 4), "{size:?} at {at}, frame {n}");
                assert_eq!(LAST.load(Relaxed), serial);
                // SAFETY: a plain query.
                let desc = unsafe { laid.texture.GetDesc() };
                assert_eq!(([desc.Width as u32, desc.Height], desc.Format), (size, crate::host::swap_format(format).unwrap()));
            }
            let work = work_size(size, at);
            for (name, wanted) in [
                ("DLSSNR.ColorSubrectWidth", work[0]),
                ("DLSSNR.OutputSubrectHeight", work[1]),
                ("DLSSNR.DepthSubrectWidth", size[0] / 2),
                ("DLSSNR.MVecSubrectWidth", size[0]),
                ("DLSSNR.MVecSubrectHeight", size[1]),
                ("Jitter.Offset.X", JITTER[0].to_bits()),
                ("Jitter.Offset.Y", JITTER[1].to_bits()),
                ("DLSSNR.UICorrection", 1),
                ("DLSSNR.Enabled", 1),
            ] {
                assert_eq!(given(name), u64::from(wanted), "{name}");
            }
            assert!(state().lists.len() <= 6 && MADE.lock().unwrap().as_ref().is_some_and(|made| made.output == work));
        }
        // The last upscaler context goes, as at a change of its quality.
        super::super::clear();
        assert!(!kept() && MADE.lock().unwrap().is_none() && LAST.load(Relaxed) == 0 && on());
        let stage = Stage::new(host, [640, 360], SDR);
        stage.show(&codes(SDR));
        assert!(stage.paint(serial + 1, false).is_some());
        assert_eq!(given("DLSSNR.Reset"), 1, "its memory starts anew");
        // Pictures it is not run over: the game's stay, and it goes on with the next that it is.
        let runs = RUNS.load(Relaxed);
        assert!(Stage::new(host, [32, 32], SDR).paint(serial + 2, false).is_none());
        crate::hdr::set_active(true);
        assert!(stage.paint(serial + 2, false).is_none(), "8 bits are no HDR10");
        crate::hdr::set_active(false);
        assert!(on() && RUNS.load(Relaxed) == runs);
        assert!(stage.paint(serial + 2, false).is_some() && RUNS.load(Relaxed) == runs + 1);
        // Refused: nothing is sent, nothing is kept, and it is off for the run.
        answer(Answer::Refuses);
        assert!(stage.paint(serial + 3, false).is_none());
        assert_eq!(read(host, &stage.shown.texture, D3D12_RESOURCE_STATE_COMMON)[..256], (0..256).map(|x| codes(SDR)(x, 0)).collect::<Vec<_>>()[..]);
        assert!(!on() && !kept() && MADE.lock().unwrap().is_none() && RUNS.load(Relaxed) == runs + 1, "{}", status());
        assert!(!hudless::wanted() && !crate::dlssfg::inputs_wanted_for_test(), "and nothing is asked of the present any more");
        answer(Answer::Same);
        assert!(stage.paint(serial + 4, false).is_none() && !kept());
    });
}

/// Everything handed to `crate::host::retire` is let go of.
fn land(host: &Host) {
    for _ in 0..20 {
        let list = host.new_list().unwrap();
        list.mark_work();
        list.close();
        host.execute(&[&list]);
        crate::host::settle_now(0);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Records and submits the title's copy of `stage`'s picture without its interface.
fn copied(host: &Host, stage: &Stage) -> u64 {
    let list = host.new_list().unwrap();
    list.mark_work();
    let id = hudless::copy_presented(&list, &stage.shown.texture);
    list.close();
    host.execute(&[&list]);
    id
}

/// With an upscaler the model does not run after, the present is asked for nothing: no depth, no vectors, no copies.
#[test]
fn the_inputs_and_the_copies_follow_the_upscaler() {
    on_warp(concat!(module_path!(), "::the_inputs_and_the_copies_follow_the_upscaler"), |host| {
        use crate::dlss::{DITTO, DLSS, DLSS_RR, FSR, OWN, XESS};
        let stage = Stage::new(host, [256, 128], SDR);
        for (upscaler, reads) in [(DLSS, true), (FSR, false), (DLSS_RR, true), (XESS, false), (DLSS, true), (DITTO, false), (OWN, false), (DLSS_RR, true)] {
            upscaled_by(upscaler);
            // At the present, whatever the frame before had.
            assert!(crate::nr::paint(host, &stage.shown, false, false).is_none(), "no dispatch yet");
            assert_eq!((hudless::wanted(), crate::dlssfg::inputs_wanted_for_test()), (reads, reads), "upscaler {upscaler}");
            assert!(!hudless::for_generators() && on() && super::super::on_the_picture());
        }
    });
}

#[test]
fn what_was_made_for_the_model_goes_with_it() {
    on_warp(concat!(module_path!(), "::what_was_made_for_the_model_goes_with_it"), |host| {
        const ONE: u64 = 1280 * 720 * 4;
        let stage = Stage::new(host, [1280, 720], SDR);
        stage.show(&codes(SDR));
        // Another upscaler is chosen in play, and DLSS again.
        for _ in 0..2 {
            upscaled_by(crate::dlss::DLSS);
            hudless::follow_the_model();
            let ids: Vec<u64> = (0..6).map(|_| copied(host, &stage)).collect();
            assert!(hudless::wanted() && !hudless::for_generators() && ids.iter().all(|id| *id != 0));
            assert_eq!(hudless::estimated_vram_bytes(), 6 * ONE, "one for each frame in the air");
            upscaled_by(crate::dlss::FSR);
            hudless::follow_the_model();
            assert_eq!((hudless::wanted(), hudless::estimated_vram_bytes(), copied(host, &stage)), (false, 0, 0));
        }
        // With something else that reads them the copies stay, and only those that were added for the model go.
        crate::mv_flicker::set_mode(1);
        upscaled_by(crate::dlss::DLSS);
        hudless::update_wanted();
        for _ in 0..6 {
            assert_ne!(copied(host, &stage), 0);
        }
        assert!(hudless::for_generators() && hudless::estimated_vram_bytes() == 6 * ONE);
        upscaled_by(crate::dlss::XESS);
        hudless::follow_the_model();
        assert!(hudless::wanted() && hudless::estimated_vram_bytes() == 4 * ONE);
        crate::mv_flicker::set_mode(0);
        // The model refuses: it is off for the run.
        upscaled_by(crate::dlss::DLSS);
        hudless::update_wanted();
        assert!(hudless::wanted() && !hudless::for_generators() && hudless::estimated_vram_bytes() != 0);
        answer(Answer::Refuses);
        assert!(stage.paint(1, false).is_none() && !on() && !hudless::wanted(), "{}", status());
        assert_eq!((hudless::estimated_vram_bytes(), copied(host, &stage)), (0, 0));
        land(host);
        assert_eq!(crate::host::retired_waiting(), 0);
    });
}

/// A generator that holds the pair as long as its list flies, four presents on the card, and the title's copies recorded two
/// frames ahead, out of one pool.
#[test]
fn the_copies_do_for_four_frames_on_the_card_and_two_ahead() {
    on_warp(concat!(module_path!(), "::the_copies_do_for_four_frames_on_the_card_and_two_ahead"), |host| {
        const FRAMES: u64 = 60;
        answer(Answer::Grey);
        let stage = Stage::new(host, [1280, 720], SDR);
        stage.show(&codes(SDR));
        for (flying, ahead) in [(2usize, 1usize), (3, 2), (4, 2)] {
            let mut recorded = std::collections::VecDeque::new();
            let mut held = std::collections::VecDeque::new();
            let (mut titles, mut pairs, mut most) = (0, 0, 0);
            for n in 1..=FRAMES {
                hudless::as_if_copied(&stage.shown.texture, Arc::new(plain(host, stage.size, SDR, COPY_REST)), true);
                assert!(hudless::presented(&stage.shown.texture).is_some());
                while recorded.len() <= ahead {
                    let list = host.new_list().unwrap();
                    list.mark_work();
                    let id = hudless::copy_presented(&list, &stage.shown.texture);
                    list.close();
                    recorded.push_back((list, id));
                }
                let (list, id) = recorded.pop_front().unwrap();
                host.execute(&[&list]);
                hudless::submitted(id);
                titles += u64::from(id != 0);
                let laid = stage.paint(10_000 + n, false).expect("a picture");
                let pair = hudless::presented(&laid.texture);
                pairs += u64::from(pair.is_some());
                held.push_back((pair, list));
                if held.len() > flying {
                    held.pop_front();
                }
                most = most.max(hudless::estimated_vram_bytes() / (1280 * 720 * 4));
                while state().lists.iter().filter(|(_, flown)| *flown > crate::host::finished()).count() >= flying {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
            }
            eprintln!("{flying} on the card, {ahead} ahead: {most} textures at most");
            assert_eq!((titles, pairs), (FRAMES, FRAMES), "{flying} on the card, {ahead} ahead, {most} textures");
        }
    });
}

#[test]
fn many_changes_beside_a_thread_that_clears_leave_nothing() {
    on_warp(concat!(module_path!(), "::many_changes_beside_a_thread_that_clears_leave_nothing"), |host| {
        let there = || (crate::resource::HOST_TEXTURES[0].load(Relaxed), crate::hostmem::now().pools[crate::hostmem::Pool::Sharpen as usize][crate::hostmem::Place::Card as usize]);
        let before = there();
        let stop = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !stop.load(Relaxed) {
                    super::super::clear();
                    std::thread::sleep(std::time::Duration::from_millis(7));
                }
            });
            let stages = [([640, 360], SDR), ([800, 450], SDR), ([1280, 720], TEN), ([320, 180], SDR)].map(|(size, format)| {
                let stage = Stage::new(host, size, format);
                stage.show(&codes(format));
                (stage, format)
            });
            for n in 0..240u64 {
                let (stage, format) = &stages[(n / 5 % 4) as usize];
                crate::hdr::set_active(*format == TEN);
                if n % 40 == 0 {
                    ask_scale(Some(if n % 80 == 0 { 0.5 } else { 1.0 }));
                }
                let laid = stage.paint(n + 1, false);
                assert!(on() && state().lists.len() <= 6, "frame {n}: {}", status());
                if let Some(laid) = laid.filter(|_| n % 16 == 0) {
                    for (i, is) in read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON).into_iter().enumerate().step_by(97) {
                        assert_eq!(is, codes(*format)(i as u32 % stage.size[0], i as u32 / stage.size[0]), "frame {n}, pixel {i}");
                    }
                }
            }
            stop.store(true, Relaxed);
        });
        super::super::clear();
        land(host);
        assert_eq!(there(), before, "host textures, and bytes on the card");
    });
}

/// With the place left as it is the engine's start, which asks for the frame generators, reads none of the model's settings.
#[test]
fn the_start_reads_the_models_settings_only_for_the_finished_picture() {
    const WHAT: &str = "SUSPECT_TEST_NR_START";
    let name = concat!(module_path!(), "::the_start_reads_the_models_settings_only_for_the_finished_picture");
    for what in ["generator", "count"] {
        let env = [("SUSPECT_DLSS_NR", Some("1")), ("SUSPECT_DLSS_NR_PLACE", None), ("SUSPECT_DLSS_NR_BUILD", None), (WHAT, Some(what))];
        isolated_gpu_test_env(name, None, &env, || {
            if std::env::var(WHAT).as_deref() == Ok("generator") {
                crate::dlssfg::ask_generator(Some(1));
            } else {
                crate::dlssfg::ask(1);
            }
            assert!(crate::host::host_if_initialized().is_none(), "no device yet");
            // SAFETY: this process runs this test alone. Seen only if nobody read them before.
            unsafe { std::env::set_var("SUSPECT_DLSS_NR_BUILD", "fp8") };
            assert_eq!(super::super::settings().unwrap().build, "fp8", "after the {}", std::env::var(WHAT).unwrap());
        });
    }
}

/// The openNR model itself over a grey ramp and one of each channel, in SDR and in HDR10 up to 1000 nits.
#[test]
#[ignore = "needs an RTX 20, 30 or 40 card, a driver of 610.88 or newer and the openNR build beside the test program"]
fn opennr_runs_over_the_finished_picture() {
    let half = Some("0.5");
    let env = [
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_PLACE", Some("picture")),
        ("SUSPECT_DLSS_NR_ROUTE", Some("opennr")),
        ("SUSPECT_DLSS_NR_INTENSITY", Some("1")),
        ("SUSPECT_DLSS_NR_STRUCTURE", half),
        ("SUSPECT_DLSS_NR_TONE", half),
        ("SUSPECT_DLSS_NR_SKIN", half),
        ("SUSPECT_HDR_GAME_NITS", None),
        ("SUSPECT_TEST_WARP", None),
    ];
    isolated_gpu_test_env(concat!(module_path!(), "::opennr_runs_over_the_finished_picture"), None, &env, || {
        const STEPS: usize = 16;
        const SIZE: [u32; 2] = [1280, 720];
        const BANDS: [[u32; 3]; 4] = [[1, 1, 1], [1, 0, 0], [0, 1, 0], [0, 0, 1]];
        suspect_core::logging::init();
        let host = crate::host::host().expect("a D3D12 device");
        let ngx = crate::dlss::core_for_test().expect("NGX's core");
        let mut serial = 0;
        for (format, hdr10) in [(SDR, false), (TEN, true)] {
            crate::hdr::set_active(hdr10);
            // To 1000 nits in HDR10.
            let top = if hdr10 { (crate::hdr::pq_encode(1000.0) * 1023.0) as u32 } else { 255 };
            let ramp = move |x: u32, y: u32| {
                let [r, g, b] = BANDS[(y * 4 / SIZE[1]) as usize].map(|on| on * ((x * top + SIZE[0] / 2) / SIZE[0]));
                [r, g, b, 1]
            };
            let stage = Stage::new(host, SIZE, format);
            stage.show(&ramp);
            for at in [1.0, 0.5] {
                settle(at);
                let before = RUNS.load(Relaxed);
                let started = std::time::Instant::now();
                let mut waited = 0;
                let mut laid = None;
                while RUNS.load(Relaxed) < before + 8 {
                    // The card's figures, which tell the session its room.
                    let _ = crate::cardmem::figures();
                    serial += 1;
                    let guides = stage.guides(serial, false);
                    let painted = painted(host, &ngx, &stage.shown, Hud::Within, &guides);
                    assert!(on() && waited < 200, "{}", status());
                    if painted.is_none() {
                        waited += 1;
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    laid = painted;
                }
                let out = read(host, &laid.expect("the last frame").texture, D3D12_RESOURCE_STATE_COMMON);
                let black = (0..out.len()).filter(|i| ramp(*i as u32 % SIZE[0], *i as u32 / SIZE[0])[..3] == [0; 3]);
                assert!(black.clone().count() > 700 && black.into_iter().all(|i| out[i][..3] == [0; 3]), "black stays black");
                eprintln!("openNR over the finished picture, HDR10 {hdr10}, at {at}: 8 frames in {:.0} ms, {waited} waited", started.elapsed().as_secs_f64() * 1000.0);
                for (band, name) in ["grey", "red", "green", "blue"].into_iter().enumerate() {
                    let (mut is, mut was) = ([0.0f64; STEPS], [0.0f64; STEPS]);
                    let mut others = 0.0f64;
                    let rows = (band as u32 * SIZE[1] / 4)..((band as u32 + 1) * SIZE[1] / 4);
                    for (x, y) in rows.flat_map(|y| (0..SIZE[0]).map(move |x| (x, y))) {
                        let step = x as usize * STEPS / SIZE[0] as usize;
                        let (now, then) = (out[(y * SIZE[0] + x) as usize], ramp(x, y));
                        is[step] += f64::from(now[band.saturating_sub(1)]);
                        was[step] += f64::from(then[band.saturating_sub(1)]);
                        others = others.max((0..3).map(|c| f64::from(now[c].abs_diff(then[c]))).fold(0.0, f64::max));
                    }
                    let pixels = f64::from(SIZE[0] / STEPS as u32 * SIZE[1] / 4);
                    let means = |sums: [f64; STEPS]| sums.map(|sum| sum / pixels);
                    let (is, was) = (means(is), means(was));
                    let line = |means: [f64; STEPS]| means.map(|v| format!("{v:.0}")).join(" ");
                    eprintln!("  {name}: {} of {}; one channel moved by {others:.0} codes at most", line(is), line(was));
                    assert!(is.windows(2).all(|two| two[1] > two[0]), "{name}: the ramp keeps rising, {is:?}");
                    let off = is.iter().zip(was).map(|(is, was)| (is - was).abs()).fold(0.0, f64::max);
                    assert!(off < f64::from(top) * 0.25, "{name}: {off} codes away");
                }
            }
        }
        super::super::clear();
        assert!(!kept());
    });
}

/// Which of the look's values the openNR model reads at its making and which at its frames: one made with a look and run
/// with another has to answer as one made with that other, for [`super::super::Feature::outdated`] makes it anew for none.
#[test]
#[ignore = "needs an RTX 20, 30 or 40 card, a driver of 610.88 or newer and the openNR build beside the test program"]
fn opennr_reads_the_look_at_every_frame() {
    let env = [
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_PLACE", Some("picture")),
        ("SUSPECT_DLSS_NR_ROUTE", Some("opennr")),
        ("SUSPECT_HDR_GAME_NITS", None),
        ("SUSPECT_TEST_WARP", None),
    ];
    isolated_gpu_test_env(concat!(module_path!(), "::opennr_reads_the_look_at_every_frame"), None, &env, || {
        use super::super::{ask, clear};
        const SIZE: [u32; 2] = [1280, 720];
        suspect_core::logging::init();
        let host = crate::host::host().expect("a D3D12 device");
        let ngx = crate::dlss::core_for_test().expect("NGX's core");
        crate::hdr::set_active(false);
        let stage = Stage::new(host, SIZE, SDR);
        // Slopes of light with edges, blocks and a warm round thing, for the model to have something to change.
        stage.show(&|x: u32, y: u32| {
            let slope = 30 + x * 120 / SIZE[0] + y * 60 / SIZE[1];
            let block = if (x / 40 + y / 40) % 3 == 0 { 45 } else { 0 };
            let grain = (x * 7 + y * 13) % 11;
            let (dx, dy) = (x.abs_diff(640), y.abs_diff(360));
            if dx * dx + dy * dy < 150 * 150 {
                return [190 - dx / 4 - grain, 130 - dx / 4 - grain, 100 - dx / 4 - grain, 255];
            }
            [slope + block, slope + block / 2 + grain, slope + 20 - block / 3, 255]
        });
        let mut serial = 0;
        let mut ten = || {
            let before = RUNS.load(Relaxed);
            let mut waited = 0;
            loop {
                let _ = crate::cardmem::figures();
                serial += 1;
                let painted = painted(host, &ngx, &stage.shown, Hud::Within, &stage.guides(serial, false));
                assert!(on() && waited < 200, "{}", status());
                match painted {
                    Some(laid) if RUNS.load(Relaxed) >= before + 10 => break read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON),
                    Some(_) => {}
                    None => {
                        waited += 1;
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
        };
        const START: [f64; 6] = [1.0, 0.5, 0.5, 0.5, 2.0, 1.0];
        let look = |to: [f64; 6]| to.into_iter().enumerate().for_each(|(field, value)| ask(field as u8, Some(value)));
        let apart = |a: &[Codes], b: &[Codes]| a.iter().zip(b).map(|(a, b)| (0..3).map(|c| f64::from(a[c].abs_diff(b[c]))).sum::<f64>()).sum::<f64>() / (a.len() * 3) as f64;
        look(START);
        let first = ten();
        for (field, name, value) in [(0, "intensity", 0.2), (1, "structure", 1.0), (2, "tone", 0.0), (4, "standard", 0.0), (4, "natural", 1.0)] {
            let mut to = START;
            to[field] = value;
            // Made with the look of the start, run with the other; then made with the other too.
            clear();
            look(START);
            let _ = ten();
            look(to);
            let kept = ten();
            clear();
            let fresh = ten();
            let (moved, off) = (apart(&fresh, &first), apart(&kept, &fresh));
            eprintln!("openNR, {name}: {moved:.3} codes from the look of the start, {off:.3} between a model kept and one made anew");
            assert!(moved > 0.2, "{name} changes nothing in this picture, so this says nothing");
            assert!(off < moved * 0.1, "{name} is kept from the making: {off} of {moved}");
        }
        for field in 0..6 {
            ask(field, None);
        }
        clear();
        assert!(!kept());
    });
}

/// A card that is short of memory again right after the model's return gets the model's memory back, and the model comes
/// back by itself after the longer quiet ([`super::super::pause`]).
#[test]
#[ignore = "needs an RTX 20, 30 or 40 card, a driver of 610.88 or newer and the openNR build beside the test program"]
fn opennr_gives_its_memory_back_while_it_does_not_fit() {
    let env = [
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_PLACE", Some("picture")),
        ("SUSPECT_DLSS_NR_ROUTE", Some("opennr")),
        ("SUSPECT_DLSS_NR_BACKOFF", None),
        ("SUSPECT_HDR_GAME_NITS", None),
        ("SUSPECT_TEST_WARP", None),
    ];
    isolated_gpu_test_env(concat!(module_path!(), "::opennr_gives_its_memory_back_while_it_does_not_fit"), None, &env, || {
        use super::super::{MADE, clear};
        use crate::cardmem::pressure_for_test;
        suspect_core::logging::init();
        let host = crate::host::host().expect("a D3D12 device");
        let ngx = crate::dlss::core_for_test().expect("NGX's core");
        crate::hdr::set_active(false);
        let model = || MADE.lock().unwrap().as_ref().map(|made| Arc::as_ptr(made) as usize);
        let used = || crate::cardmem::figures_readonly(true).expect("the card's figures").used >> 20;
        // `land`: nothing is on the card's way when the model goes; without it the last frame still is, as in play.
        for (size, land) in [([1920, 1080], true), ([2560, 1440], true), ([1920, 1080], false)] {
            let stage = Stage::new(host, size, SDR);
            stage.show(&|x, y| [x * 255 / size[0], y * 255 / size[1], 90, 255]);
            let mut serial = 0;
            let mut frame = || {
                crate::frame::begin_next();
                let _ = crate::cardmem::figures();
                serial += 1;
                let laid = painted(host, &ngx, &stage.shown, Hud::Within, &stage.guides(serial, false));
                assert!(on(), "{}", status());
                laid
            };
            // Reading a picture waits for the card.
            let landed = |laid: &HostTexture| assert!(read(host, &laid.texture, D3D12_RESOURCE_STATE_COMMON).iter().any(|p| p[0] > 0));
            let bare = used();
            let mut waited = 0;
            let laid = loop {
                if let Some(laid) = frame() {
                    break laid;
                }
                waited += 1;
                assert!(waited < 200, "{}", status());
                std::thread::sleep(std::time::Duration::from_millis(100));
            };
            landed(&laid);
            let (first, with) = (model(), used());
            assert!(first.is_some() && with > bare + 100, "{with} MB of {bare}");

            // Once: it stands still and is back with the end of the shortage, the same one.
            pressure_for_test(3);
            assert!(frame().is_none() && frame().is_none() && model() == first, "{}", status());
            assert_eq!(super::super::opennr::paused_text(), Some("running.why.nr_paused_memory"));
            pressure_for_test(2);
            let laid = frame().expect("it is back");
            assert!(model() == first && super::super::opennr::paused().is_none());
            if land {
                landed(&laid);
            }
            drop(laid);

            // Again: it goes.
            pressure_for_test(3);
            assert!(frame().is_none() && model() == first, "not in the frame it stopped in");
            assert!(frame().is_none() && model().is_none() && !kept());
            let without = used();
            pressure_for_test(2);
            let quiet = (1..400).find_map(|n| frame().map(|laid| (n, laid)));
            let (quiet, laid) = quiet.expect("it is back");
            landed(&laid);
            let again = used();
            assert!(quiet == 300 && model().is_some(), "{quiet}");
            drop(laid);
            clear();
            assert!(!kept() && model().is_none());
            let _ = (landed(&stage.shown), stage);
            eprintln!(
                "openNR at {}x{}: the card holds {bare} MB before it, {with} with the model, {without} in the pause, {again} with \
                 the next model, {} at the end",
                size[0], size[1], used()
            );
            if land {
                assert!(without < bare + (with - bare) / 2, "its memory is the card's again: {without} MB of {with}");
            }
        }
        pressure_for_test(0);
    });
}
