//! A frame's whole way through [`super::record`] on this PC's card, which the passes' own tests leave out: the title's
//! picture copied, metered, shown, answered and laid in one list, with the engine's barriers around them. The model is a
//! stand-in for NGX's, or openNR where its build is beside the test program. Nothing is shown. With
//! `SUSPECT_D3D12_DEBUG=1` the debug layer must have no error to say of the lists; what it says as they run goes to the
//! log. Each test runs in a process of its own: whether neural rendering is on is read once, and giving up is for good.

use super::*;
use crate::cardmem::isolated_gpu_test_env;
use crate::host::{Host, transition};
use windows::Win32::Graphics::Dxgi::Common::*;

type Pixel = [f32; 4];

const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;

/// Functions with NGX's signatures: the maps keep what they are given, and the model answers as [`ANSWER`] says.
pub(super) mod stand_in {
    use super::*;
    use std::collections::HashMap;

    #[derive(Clone, Copy)]
    pub enum Answer {
        /// The picture it was shown.
        Same,
        /// [`GREY`] all over.
        Grey,
        /// This code all over.
        Even(f32),
        Refuses,
    }

    pub static ANSWER: Mutex<Answer> = Mutex::new(Answer::Same);
    /// The maps of the makings asked for, and whether one that says the model is on is refused.
    pub static MAKINGS: Mutex<Vec<HashMap<Vec<u8>, u64>>> = Mutex::new(Vec::new());
    pub static REFUSES_THE_WHOLE: AtomicBool = AtomicBool::new(false);
    /// Whether every making is refused.
    pub static REFUSES_ALL: AtomicBool = AtomicBool::new(false);
    /// What the last evaluation's map held.
    pub static GIVEN: Mutex<Option<HashMap<Vec<u8>, u64>>> = Mutex::new(None);
    pub const GREY: f32 = 0.5;
    const DONE: u32 = 1;
    const REFUSED: u32 = 0xBAD0_0001;

    #[repr(C)]
    struct Values {
        table: *const usize,
        kept: HashMap<Vec<u8>, u64>,
    }

    unsafe fn keep(map: *mut Params, name: *const u8, value: u64) {
        // SAFETY: a map of `made` and a terminated name.
        unsafe { (*map.cast::<Values>()).kept.insert(std::ffi::CStr::from_ptr(name.cast()).to_bytes().to_vec(), value) };
    }

    unsafe extern "C" fn whole(map: *mut Params, name: *const u8, value: u32) {
        unsafe { keep(map, name, value.into()) };
    }

    unsafe extern "C" fn real(map: *mut Params, name: *const u8, value: f32) {
        unsafe { keep(map, name, value.to_bits().into()) };
    }

    unsafe extern "C" fn pointer(map: *mut Params, name: *const u8, value: *mut c_void) {
        unsafe { keep(map, name, value as u64) };
    }

    unsafe extern "C" fn get(map: *const Params, name: *const u8, out: *mut u64) -> u32 {
        let value = unsafe { (*map.cast::<Values>()).kept.get(std::ffi::CStr::from_ptr(name.cast()).to_bytes()).copied() };
        value.map_or(REFUSED, |value| {
            unsafe { out.write(value) };
            DONE
        })
    }

    unsafe extern "C" fn made(out: *mut *mut Params) -> u32 {
        static TABLE: OnceLock<[usize; 17]> = OnceLock::new();
        let functions = [whole as *const () as usize, real as *const () as usize, pointer as *const () as usize, get as *const () as usize];
        let table = TABLE.get_or_init(|| crate::dlss::stand_in_table(functions));
        let map = Values { table: table.as_ptr(), kept: HashMap::from([(b"DLSSNR.Available".to_vec(), 1)]) };
        unsafe { out.write(Box::into_raw(Box::new(map)).cast()) };
        DONE
    }

    unsafe extern "C" fn destroy(map: *mut Params) -> u32 {
        drop(unsafe { Box::from_raw(map.cast::<Values>()) });
        DONE
    }

    unsafe extern "C" fn create(_: *mut c_void, _: i32, map: *mut Params, handle: *mut *mut c_void) -> u32 {
        // SAFETY: a map of `made`, and room for the handle.
        unsafe {
            let kept = (*map.cast::<Values>()).kept.clone();
            let whole = kept.contains_key(&b"DLSSNR.Enabled"[..]);
            MAKINGS.lock().unwrap().push(kept);
            if whole && REFUSES_THE_WHOLE.load(Relaxed) || REFUSES_ALL.load(Relaxed) {
                return REFUSED;
            }
            handle.write(std::ptr::dangling_mut::<u64>().cast());
        }
        DONE
    }

    unsafe extern "C" fn release(_: *mut c_void) -> u32 {
        DONE
    }

    unsafe extern "C" fn evaluate(list: *mut c_void, _: *const c_void, map: *const Params, _: *const c_void) -> u32 {
        // SAFETY: what `record` gives: an open list, and two pictures of one size and format in the states NGX takes them.
        unsafe {
            let kept = &(*map.cast::<Values>()).kept;
            *GIVEN.lock().unwrap() = Some(kept.clone());
            let [shown, given] = [&b"DLSSNR.Color"[..], &b"DLSSNR.Output"[..]].map(|name| kept[name] as *mut c_void);
            let list = ID3D12GraphicsCommandList::from_raw_borrowed(&list).expect("a list");
            let shown = ID3D12Resource::from_raw_borrowed(&shown).expect("a picture to read");
            let given = ID3D12Resource::from_raw_borrowed(&given).expect("a picture to write");
            let answer = *ANSWER.lock().unwrap();
            match answer {
                Answer::Same => {
                    let (from, to) = (D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST);
                    list.ResourceBarrier(&[transition(shown, READ, from), transition(given, WRITE, to)]);
                    list.CopyResource(given, shown);
                    list.ResourceBarrier(&[transition(shown, from, READ), transition(given, to, WRITE)]);
                }
                Answer::Grey | Answer::Even(_) => {
                    let code = if let Answer::Even(code) = answer { code } else { GREY };
                    // As NGX does, with views in a heap of its own.
                    let device = &crate::host::host().expect("a device").device;
                    let heap = |flags| -> ID3D12DescriptorHeap {
                        let desc = D3D12_DESCRIPTOR_HEAP_DESC { Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, NumDescriptors: 1, Flags: flags, NodeMask: 0 };
                        let heap: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&desc).unwrap();
                        device.CreateUnorderedAccessView(given, None::<&ID3D12Resource>, None, heap.GetCPUDescriptorHandleForHeapStart());
                        heap
                    };
                    let (seen, own) = (heap(D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE), heap(D3D12_DESCRIPTOR_HEAP_FLAG_NONE));
                    list.SetDescriptorHeaps(&[Some(seen.clone())]);
                    let (gpu, cpu) = (seen.GetGPUDescriptorHandleForHeapStart(), own.GetCPUDescriptorHandleForHeapStart());
                    list.ClearUnorderedAccessViewFloat(gpu, cpu, given, &[code; 4], &[]);
                    // They last as long as the process, and so past the list.
                    std::mem::forget((seen, own));
                }
                Answer::Refuses => return REFUSED,
            }
        }
        DONE
    }

    pub fn ngx() -> Ngx {
        crate::dlss::stand_in((made, destroy, create, evaluate, release))
    }
}

/// This PC's card with the title's own picture, as the upscaler leaves it, and a depth and vectors of nothing.
struct Card {
    host: &'static Host,
    size: [u32; 2],
    output: ID3D12Resource,
    depth: ID3D12Resource,
    vectors: ID3D12Resource,
}

impl Card {
    fn new(size: [u32; 2]) -> Card {
        suspect_core::logging::init();
        let host = crate::host::host().expect("a D3D12 device");
        if host.debug_layer() {
            // What it had to say of the device itself, on a PC without developer mode.
            host.log_messages();
        }
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let texture = |format| {
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(size[0]),
                Height: size[1],
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                ..Default::default()
            };
            let mut made: Option<ID3D12Resource> = None;
            // SAFETY: a plain texture of this test's.
            unsafe { host.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, READ, None, &mut made) }.unwrap();
            made.unwrap()
        };
        // In a layout, as the title's pictures are.
        let desc = D3D12_RESOURCE_DESC1 {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(size[0]),
            Height: size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let device: ID3D12Device10 = host.device.cast().unwrap();
        let mut output: Option<ID3D12Resource> = None;
        // SAFETY: as above.
        unsafe { device.CreateCommittedResource3(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_BARRIER_LAYOUT_UNORDERED_ACCESS, None, None, None, &mut output) }.unwrap();
        Card { host, size, output: output.unwrap(), depth: texture(DXGI_FORMAT_R32_FLOAT), vectors: texture(DXGI_FORMAT_R16G16_FLOAT) }
    }

    /// One frame: the upscaler leaves `pixel`'s picture, `record` runs over it, and what is there then.
    fn frame(&self, ngx: &Ngx, reset: bool, pixel: &dyn Fn(u32, u32) -> Pixel) -> Vec<Pixel> {
        let [width, height] = self.size;
        let pitch = (width * 8).next_multiple_of(256);
        let (upload, data) = self.host.upload_buffer(crate::hostmem::Pool::Upload, u64::from(pitch * height)).unwrap();
        let list = self.host.new_list().unwrap();
        let l = &list.list;
        let around = |access| crate::barriers::around(&self.output, FIRST, LAYOUT_UNORDERED_ACCESS, access);
        let ([write_there, write_back], [read_there, read_back]) = (around(ACCESS_COPY_DEST), around(ACCESS_COPY_SOURCE));
        // SAFETY: pictures of this test, alive until the list has run; the upload holds `height` rows of `pitch` bytes.
        let (buffer, placed) = unsafe {
            for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))) {
                data.add((y * pitch + x * 8) as usize).cast::<[u16; 4]>().write(pixel(x, y).map(crate::primitive::f32_to_half));
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&upload),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R16G16B16A16_FLOAT, Width: width, Height: height, Depth: 1, RowPitch: pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.output),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            crate::barriers::record_textures(l, &[write_there]);
            l.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            crate::barriers::record_textures(l, &[write_back]);
            let frame = Frame {
                output: self.output.as_raw(),
                hdr: true,
                depth: self.depth.as_raw(),
                vectors: self.vectors.as_raw(),
                render: self.size,
                upscale: self.size,
                vectors_scale: [1.0; 2],
                jitter: [0.0; 2],
                reset,
                depth_inverted: true,
            };
            record(&list, &mut crate::draw::State::default(), ngx, &frame);
            crate::barriers::record_textures(l, &[read_there]);
            let back = crate::capture::read_back(&self.host.device, l, &self.output).unwrap();
            crate::barriers::record_textures(l, &[read_back]);
            back
        };
        list.close();
        // Before it runs: `execute` empties the messages into the log.
        if self.host.debug_layer() {
            assert_eq!(self.host.log_messages(), None, "the debug layer's first error");
        }
        self.host.execute(&[&list]);
        // SAFETY: a plain query.
        unsafe { self.host.device.GetDeviceRemovedReason() }.expect("the device is well");
        let mut at = std::ptr::null_mut();
        // SAFETY: the copy has run; the buffer holds its rows.
        unsafe {
            buffer.Map(0, None, Some(&mut at)).unwrap();
            let row = placed.Footprint.RowPitch;
            let places = (0..height).flat_map(|y| (0..width).map(move |x| (y * row + x * 8) as usize));
            let pixels = places.map(|i| at.cast::<u8>().add(i).cast::<[u16; 4]>().read().map(crate::primitive::half_to_f32)).collect();
            buffer.Unmap(0, None);
            pixels
        }
    }
}

/// Works at `scale` from the next frame on.
fn settle(scale: f32) {
    ask_scale(Some(scale.into()));
    while scale::now() != scale {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A night: lamps far above white, of three hues, on a dark ground, with an alpha of its own.
fn night(x: u32, y: u32) -> Pixel {
    let light = if x % 40 < 6 && y % 30 < 6 { 40.0 } else { 0.01 + x as f32 / 4000.0 };
    let hue = [[1.0, 0.6, 0.2], [0.2, 0.4, 1.0], [1.0, 1.0, 1.0]][(x / 40 % 3) as usize];
    [light * hue[0], light * hue[1], light * hue[2], (y % 5) as f32 * 0.25]
}

fn is(out: &[Pixel], size: [u32; 2], picture: impl Fn(u32, u32) -> Pixel, what: &str) {
    for (i, pixel) in out.iter().enumerate() {
        let was = picture(i as u32 % size[0], i as u32 / size[0]);
        for c in 0..4 {
            assert!((pixel[c] - was[c]).abs() <= 2e-3 * was[c].abs(), "{what}: pixel {i}, channel {c}: {} was {}", pixel[c], was[c]);
        }
    }
}

#[test]
#[ignore = "requires a D3D12 device"]
fn a_frame_comes_through_and_a_model_that_refuses_leaves_nothing_behind() {
    let folder = std::env::temp_dir().join("suspect-nr-whole-way");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(DLL_NAME), b"stub").unwrap();
    let env = [
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_ROUTE", None),
        ("SUSPECT_DLSS_NR_ENCODE", None),
        ("SUSPECT_DLSS_NR_PATH", None),
        ("SUSPECT_DLSS_NR_DIR", folder.to_str()),
        // A PC short of memory would only wait.
        ("SUSPECT_DLSS_NR_COMMIT_MB", Some("0")),
    ];
    let name = concat!(module_path!(), "::a_frame_comes_through_and_a_model_that_refuses_leaves_nothing_behind");
    isolated_gpu_test_env(name, None, &env, || {
        let ngx = stand_in::ngx();
        let answer = |answer| *stand_in::ANSWER.lock().unwrap() = answer;
        let mut frames = 0;
        let cards = [Card::new([640, 360]), Card::new([800, 450])];
        prewarm_in_background(true);
        // A new resolution on the way, then parts of the size, then back.
        for (card, scale) in [(&cards[0], 1.0), (&cards[1], 1.0), (&cards[1], 0.5), (&cards[0], 0.75), (&cards[0], 1.0)] {
            settle(scale);
            let what = format!("{:?} at {scale}", card.size);
            answer(stand_in::Answer::Same);
            for n in 0..3 {
                is(&card.frame(&ngx, n == 0, &night), card.size, night, &what);
                frames += 1;
                assert_eq!(RUNS.load(Relaxed), frames, "{what}: the model ran, {}", status());
            }
            assert!(scale::kept() && MADE.lock().unwrap().as_ref().is_some_and(|made| made.output == scale::work_size(card.size, scale)));
            // A grey of 0.4 is shown at 0.18, pressed; the answer comes back as a factor on it, and the alpha as it was.
            answer(stand_in::Answer::Grey);
            let shown = 0.18 / 1.0324f32.sqrt();
            let wanted = 0.4 * (((stand_in::GREY + 0.055) / 1.055).powf(2.4) + 0.01) / (shown + 0.01);
            let out = card.frame(&ngx, true, &|_, _| [0.4, 0.4, 0.4, 0.3]);
            frames += 1;
            is(&out, card.size, |_, _| [wanted, wanted, wanted, 0.3], &format!("{what}, a grey answer"));
        }
        answer(stand_in::Answer::Refuses);
        is(&cards[0].frame(&ngx, false, &night), cards[0].size, night, "refused");
        assert!(!on() && !scale::kept() && RUNS.load(Relaxed) == frames, "{}", status());
        is(&cards[0].frame(&ngx, false, &night), cards[0].size, night, "off");
        assert!(!scale::kept(), "nothing is made for a model that is off");
    });
    let _ = std::fs::remove_dir_all(&folder);
}

/// `then` in a process of its own with the stand-in for NVIDIA's model, the settings being `more`.
fn alone(name: &str, folder: &str, more: &[(&str, Option<&str>)], then: impl FnOnce(&Card, &Ngx)) {
    let folder = std::env::temp_dir().join(folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(DLL_NAME), b"stub").unwrap();
    let mut env = vec![
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_ROUTE", None),
        ("SUSPECT_DLSS_NR_ENCODE", None),
        ("SUSPECT_DLSS_NR_PATH", None),
        ("SUSPECT_DLSS_NR_DIR", folder.to_str()),
    ];
    env.extend_from_slice(more);
    isolated_gpu_test_env(name, None, &env, || {
        let ngx = stand_in::ngx();
        let card = Card::new([640, 360]);
        prewarm_in_background(true);
        settle(1.0);
        then(&card, &ngx);
    });
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
#[ignore = "requires a D3D12 device"]
fn a_driver_that_refuses_the_whole_making_gets_the_one_of_before() {
    let name = concat!(module_path!(), "::a_driver_that_refuses_the_whole_making_gets_the_one_of_before");
    let env = [("SUSPECT_DLSS_NR_CREATE", None), ("SUSPECT_DLSS_NR_COMMIT_MB", Some("0"))];
    alone(name, "suspect-nr-whole-making", &env, |card, ngx| {
        let makings = || std::mem::take(&mut *stand_in::MAKINGS.lock().unwrap());
        is(&card.frame(ngx, true, &night), card.size, night, "made whole");
        let whole = makings();
        assert_eq!((whole.len(), made_as(), RUNS.load(Relaxed)), (1, Some(Making::Whole), 1), "{}", status());
        assert_eq!(whole[0].get(&b"DLSSNR.UICorrection"[..]), Some(&1));
        // Another size on a driver that refuses it: made as before at once, and the model goes on.
        stand_in::REFUSES_THE_WHOLE.store(true, Relaxed);
        settle(0.5);
        is(&card.frame(ngx, true, &night), card.size, night, "made as before");
        let tried = makings();
        assert_eq!((tried.len(), made_as(), RUNS.load(Relaxed)), (2, Some(Making::AsBefore), 2), "{}", status());
        assert!(tried[0].contains_key(&b"DLSSNR.Enabled"[..]) && !tried[1].contains_key(&b"DLSSNR.Enabled"[..]));
    });
}

#[test]
#[ignore = "requires a D3D12 device"]
fn a_model_with_too_little_room_waits_and_leaves_the_picture() {
    let name = concat!(module_path!(), "::a_model_with_too_little_room_waits_and_leaves_the_picture");
    alone(name, "suspect-nr-room", &[("SUSPECT_DLSS_NR_COMMIT_MB", None)], |card, ngx| {
        let makings = || stand_in::MAKINGS.lock().unwrap().len();
        *room::SAYS.lock().unwrap() = Some(207);
        for n in 0..3 {
            is(&card.frame(ngx, n == 0, &night), card.size, night, "it waits");
        }
        assert!(on() && room::waits() && status().contains("waits"), "a wait gives nothing up: {}", status());
        assert!(!scale::kept(), "nothing is made for a model that waits");
        assert_eq!((makings(), RUNS.load(Relaxed)), (0, 0));
        // Room again: made at the next look, and what there is stays when it gets short once more.
        *room::SAYS.lock().unwrap() = Some(4096);
        std::thread::sleep(std::time::Duration::from_millis(600));
        is(&card.frame(ngx, true, &night), card.size, night, "made");
        assert_eq!((makings(), RUNS.load(Relaxed), room::waits()), (1, 1, false), "{}", status());
        *room::SAYS.lock().unwrap() = Some(207);
        is(&card.frame(ngx, false, &night), card.size, night, "goes on");
        assert_eq!((makings(), RUNS.load(Relaxed), room::waits()), (1, 2, false), "{}", status());
    });
}

/// A look changed in play reaches the frame at once and a new making once it stands, and never costs the model that runs.
#[test]
#[ignore = "requires a D3D12 device"]
fn a_look_changed_in_play_is_what_the_model_is_made_with() {
    let name = concat!(module_path!(), "::a_look_changed_in_play_is_what_the_model_is_made_with");
    let env = [
        ("SUSPECT_DLSS_NR_COMMIT_MB", None),
        ("SUSPECT_DLSS_NR_REMAKE", None),
        ("SUSPECT_DLSS_NR_CREATE", None),
        ("SUSPECT_DLSS_NR_MODEL", None),
        ("SUSPECT_DLSS_NR_TONE", None),
    ];
    alone(name, "suspect-nr-look", &env, |card, ngx| {
        const STYLE: &[u8] = b"DLSSNR.Style";
        const TONE: &[u8] = b"DLSSNR.LocalToneStrength";
        let made = || stand_in::MAKINGS.lock().unwrap().iter().map(|map| (map[STYLE], f32::from_bits(map[TONE] as u32))).collect::<Vec<_>>();
        let given = || stand_in::GIVEN.lock().unwrap().as_ref().map(|map| (map[STYLE], f32::from_bits(map[TONE] as u32))).unwrap();
        let mut frames = 0;
        let mut frame = |what: &str| {
            is(&card.frame(ngx, false, &night), card.size, night, what);
            frames += 1;
            assert_eq!(RUNS.load(Relaxed), frames, "{what}: {}", status());
        };
        let stand = || std::thread::sleep(std::time::Duration::from_millis(300));
        let says = |key: &str| match standing() {
            crate::running::State::On(words) => assert_eq!(words, suspect_core::i18n::own::text(key)),
            other => panic!("{other:?}"),
        };
        *room::SAYS.lock().unwrap() = Some(9000);
        frame("the look of the start");
        assert_eq!((made(), given()), (vec![(2, 0.5)], (2, 0.5)));
        // A slider on its way: each frame has it, and no model is made for a step.
        for tone in [0.4, 0.3] {
            ask(2, Some(tone));
            frame("on its way");
            assert_eq!((made().len(), given()), (1, (2, tone as f32)));
        }
        ask(4, Some(1.0));
        frame("another style");
        assert_eq!((made().len(), given()), (1, (1, 0.3)));
        stand();
        frame("it stands");
        frame("and is made once");
        assert_eq!(made(), [(2, 0.5), (1, 0.3)]);
        // With no room for a second model the first goes on, and nothing says that it waits.
        *room::SAYS.lock().unwrap() = Some(207);
        ask(4, Some(0.0));
        frame("no room");
        stand();
        frame("no room still");
        assert_eq!((made().len(), given(), room::waits()), (2, (0, 0.3), false));
        says("running.nr_look_memory");
        *room::SAYS.lock().unwrap() = Some(9000);
        std::thread::sleep(std::time::Duration::from_millis(600));
        frame("room again");
        assert_eq!(made(), [(2, 0.5), (1, 0.3), (0, 0.3)]);
        says("menu.choice.on");
        // Refused: the model there is goes on, and is asked for no other.
        stand_in::REFUSES_ALL.store(true, Relaxed);
        ask(2, None);
        frame("refused");
        stand();
        frame("refused still");
        // Both ways to make it, once.
        let tried = || stand_in::MAKINGS.lock().unwrap().len();
        assert!(tried() == 5 && on(), "{}: {}", tried(), status());
        ask(2, Some(0.0));
        frame("the next look");
        stand();
        frame("the next look, which stands");
        assert_eq!((tried(), given()), (5, (0, 0.0)));
        // The player is told, until the look is the one it was made with.
        says("running.nr_look_restart");
        ask(2, Some(0.3));
        frame("back");
        stand();
        frame("back at the look it has");
        assert_eq!(tried(), 5);
        says("menu.choice.on");
    });
}

/// As [`super::tests::runs_over_a_picture`], through `record`: light from 0 to 8 across, as grey and in each channel.
#[test]
#[ignore = "needs an RTX 20, 30 or 40 card, a driver of 610.88 or newer and the openNR build beside the test program"]
fn opennr_comes_through_and_every_light_keeps_rising() {
    let half = Some("0.5");
    let env = [
        ("SUSPECT_DLSS_NR", Some("1")),
        ("SUSPECT_DLSS_NR_ROUTE", Some("opennr")),
        ("SUSPECT_DLSS_NR_ENCODE", None),
        ("SUSPECT_DLSS_NR_INTENSITY", Some("1")),
        ("SUSPECT_DLSS_NR_STRUCTURE", half),
        ("SUSPECT_DLSS_NR_TONE", half),
        ("SUSPECT_DLSS_NR_SKIN", half),
    ];
    isolated_gpu_test_env(concat!(module_path!(), "::opennr_comes_through_and_every_light_keeps_rising"), None, &env, || {
        const STEPS: usize = 16;
        const BANDS: [[f32; 3]; 4] = [[1.0, 1.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let card = Card::new([1280, 720]);
        let [width, height] = card.size;
        let ramp = |x: u32, y: u32| {
            let [r, g, b] = BANDS[(y * 4 / height) as usize].map(|on| on * (x as f32 + 0.5) / width as f32 * 8.0);
            [r, g, b, 1.0]
        };
        let ngx = crate::dlss::core_for_test().expect("NGX's core");
        // While its file is checked the title's picture stays, and nothing is made for the model.
        let mut waited = 0;
        while RUNS.load(Relaxed) == 0 {
            // The card's figures, which tell the session its room.
            let _ = crate::cardmem::figures();
            let out = card.frame(&ngx, true, &ramp);
            assert!(on() && waited < 200, "{}", status());
            if RUNS.load(Relaxed) == 0 {
                is(&out, card.size, ramp, "it waits");
                assert!(!scale::kept(), "{}", status());
                waited += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        eprintln!("openNR waited {waited} frames");
        for scale in [1.0, 0.5] {
            settle(scale);
            let before = RUNS.load(Relaxed);
            let out = (0..8).map(|n| card.frame(&ngx, n == 0, &ramp)).last().unwrap();
            assert_eq!(RUNS.load(Relaxed), before + 8, "{}", status());
            for (band, name) in ["grey", "red", "green", "blue"].into_iter().enumerate() {
                let mut sums = [0.0f64; STEPS];
                for y in (band as u32 * height / 4)..((band as u32 + 1) * height / 4) {
                    for x in 0..width {
                        sums[x as usize * STEPS / width as usize] += f64::from(out[(y * width + x) as usize][band.saturating_sub(1)]);
                    }
                }
                let means = sums.map(|sum| sum / f64::from(width / STEPS as u32 * height / 4));
                eprintln!("openNR through the whole way at {scale}, {name}: {}", means.map(|v| format!("{v:.3}")).join(" "));
                assert!(means.windows(2).all(|two| two[1] > two[0]) && means[STEPS - 1] > 4.0, "{scale}, {name}: {means:?}");
            }
        }
        super::clear();
        assert!(!scale::kept());
    });
}
