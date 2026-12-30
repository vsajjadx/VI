use std::sync::atomic::AtomicUsize;
use std::time::{Duration, Instant};

use suspect_ui::raster::Image;
use suspect_ui_d3d12::device::{DeviceOwnership, Gpu};
use suspect_ui_d3d12::probe::{Offscreen, OffscreenFormat};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

use super::scene::area;
use super::*;
use crate::overlay::ingame::tests::run_in_child_of;

fn run_in_child(test: &str) -> bool {
    run_in_child_of("overlay::suspect::tests", test)
}

/// A buffer of `output` in a window of `client`, as `planes::aspect_viewport` squeezes it.
fn target(output: (u32, u32), client: (u32, u32)) -> Target {
    let (buffer, window) = (output.0 as f32 / output.1 as f32, client.0 as f32 / client.1 as f32);
    let of = |f: f32| (f.min(1.0) * 4096.0).round() as u32;
    Target { output, squeeze: (of(buffer / window), of(window / buffer)) }
}

/// Where the red of `drawing`, where the menu goes on `output`, has its middle: a share of the output.
fn middle_of_red(scene: &Scene, drawing: &Drawing, output: (u32, u32)) -> [f32; 2] {
    let (width, height, pixels) = drawing;
    let (mut sum, mut count) = ([0f64; 2], 0f64);
    for (i, p) in pixels.iter().enumerate() {
        if p[0] > 200 && p[1] < 60 {
            sum[0] += (i as u32 % width) as f64 + 0.5;
            sum[1] += (i as u32 / width) as f64 + 0.5;
            count += 1.0;
        }
    }
    assert!(count > 0.0, "the mark was drawn");
    let origin = origin(scene.at, (*width, *height), output);
    [
        (f64::from(origin.0) + sum[0] / count) as f32 / output.0 as f32,
        (f64::from(origin.1) + sum[1] / count) as f32 / output.1 as f32,
    ]
}

#[test]
fn a_click_lands_on_what_is_drawn_under_it_whatever_the_windows_shape() {
    let mut scene = Scene::new(950.0, 1080.0);
    scene.rect(area(700.0, 60.0, 40.0, 40.0), 0.0, [255, 0, 0]);
    for (output, client) in [
        ((1920, 1080), (1920, 1080)),
        ((1280, 720), (1920, 1080)),
        ((3840, 2160), (3440, 1440)),
        ((1920, 1080), (5120, 1440)),
        ((3840, 2160), (1920, 1200)),
        ((1920, 1080), (1280, 1024)),
    ] {
        let target = target(output, client);
        let drawing = draw(Kind::Menu, &scene, target).expect("the menu fits");
        assert_eq!((drawing.0, drawing.1), squeezed(scene.pixels(scene::side_scale(&scene, output.0, output.1)), target));
        let [x, y] = point_on(&scene, target, middle_of_red(&scene, &drawing, output)).unwrap();
        assert!((x - 720.0).abs() < 1.5 && (y - 80.0).abs() < 1.5, "{output:?} in {client:?}: {x} {y}");
        assert_eq!(point_on(&scene, target, [0.0, 0.5]).unwrap()[0], 0.0, "against the left side");
        let beside = point_on(&scene, target, [0.999, 0.5]).unwrap();
        assert!(beside[0] > scene.width, "beside the menu is outside its scene");
    }
    assert_eq!(target((1920, 1080), (1920, 1080)).squeeze, (4096, 4096));
    assert_eq!(target((3840, 2160), (3440, 1440)).squeeze.1, 4096);
}

#[test]
fn a_small_card_keeps_its_size_and_its_place_and_takes_the_clicks_on_it() {
    let mut scene = Scene::new(560.0, 116.0);
    scene.at = Some([0.5, 0.9]);
    scene.rect(area(500.0, 80.0, 20.0, 20.0), 0.0, [255, 0, 0]);
    for (output, client, size) in [
        ((1920, 1080), (1920, 1080), (560, 116)),
        ((1280, 720), (1920, 1080), (373, 77)),
        ((3840, 2160), (3840, 2160), (1120, 232)),
        ((3440, 1440), (3440, 1440), (747, 155)),
        ((3840, 2160), (3440, 1440), (833, 232)),
    ] {
        let target = target(output, client);
        let drawing = draw(Kind::Menu, &scene, target).expect("the card fits");
        assert_eq!((drawing.0, drawing.1), size, "{output:?} in {client:?}");
        let (x, y) = origin(scene.at, size, output);
        assert_eq!(x, (output.0 - size.0).div_ceil(2), "in the middle, across");
        assert!(y + size.1 < output.1 && y > output.1 * 3 / 4, "near the bottom: {y} of {output:?}");
        let [x, y] = point_on(&scene, target, middle_of_red(&scene, &drawing, output)).unwrap();
        assert!((x - 510.0).abs() < 1.5 && (y - 90.0).abs() < 1.5, "{output:?} in {client:?}: {x} {y}");
    }
    // Narrower than the card is at its size.
    assert!(draw(Kind::Menu, &scene, target((400, 1080), (400, 1080))).is_some_and(|drawing| drawing.0 <= 400));
}

#[test]
fn the_monitor_sits_in_its_corner_or_below_the_progress_at_the_top_centre() {
    // The compact monitor and the progress above it at 0.75 and 1.5, with their insets.
    for (width, height, w, h, inset, below) in [(1280u32, 720u32, 324u32, 75u32, 12u32, 51u32), (3840, 2160, 648, 150, 24, 102)] {
        for below in [0, below] {
            let at = |corner| place(corner, (w, h), (width, height), (inset, inset), below);
            assert_eq!(at(0), (inset, inset), "{width}x{height}");
            assert_eq!(at(1), (width - w - inset, inset));
            assert_eq!(at(2), (inset, height - h - inset));
            assert_eq!(at(3), (width - w - inset, height - h - inset));
            assert_eq!(at(TOP_CENTRE), ((width - w) / 2, inset + below), "{width}x{height} below {below}");
        }
        // Too tall to go below the progress, it goes over it rather than past the bottom edge.
        let room = height - 2 * inset - below;
        let y = |h| place(TOP_CENTRE, (w, h), (width, height), (inset, inset), below).1;
        assert_eq!((y(room), y(room + 1)), (inset + below, inset));
    }
}

#[test]
fn the_monitor_follows_the_desktops_text_size_and_keeps_to_the_output() {
    for (percent, expected) in [(75, 0.5625), (100, 0.75), (125, 0.9375), (150, 1.125), (200, 1.5)] {
        assert_eq!(asked_scale(96, 1080, 1080, percent), expected);
    }
    assert_eq!(asked_scale(120, 1080, 1080, 100), 1.0);
    assert_eq!(asked_scale(144, 2160, 2160, 200), 2.25);
    assert_eq!(asked_scale(144, 2160, 1080, 200), 1.125);
    assert_eq!(asked_scale(96, 2160, 720, 75), 0.5);
    assert_eq!(asked_scale(96, 0, 720, 100), 0.75);

    let tall = Scene::new(384.0, 904.0);
    // Even 75 % at a desktop scale of 200 % would pass a 720p output.
    for percent in [75, 100, 200] {
        let s = monitor_scale(&tall, (1280, 720), percent, 192, 720).unwrap();
        let (w, h) = tall.pixels(s);
        assert!(w + 32 <= 1280 && h + 24 <= 720, "{percent} %: {w} x {h} at {s}");
    }
    assert!(monitor_scale(&tall, (640, 360), 200, 96, 360).is_none());
}

#[test]
fn a_panel_is_drawn_off_the_present_and_its_pixels_are_given_once() {
    if run_in_child("a_panel_is_drawn_off_the_present_and_its_pixels_are_given_once") {
        return;
    }
    // One present: the picture the overlay takes for the panel numbered after `drawn`.
    let present = |place: Place, drawn: u64, output| {
        assert!(super::super::shown());
        super::super::picture(place, drawn, output, |_| panic!("a picture, not text"))
    };
    let until_drawn = |place, drawn, output| {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some((number, picture, _)) = present(place, drawn, output) {
                return (number, picture);
            }
            assert!(Instant::now() < deadline, "the panel was never drawn");
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    let menu = || {
        let mut scene = Scene::new(800.0, 1080.0);
        scene.rect(area(100.0, 100.0, 50.0, 50.0), 0.0, theme::WHITE);
        scene
    };
    assert!(scene_point(0.5, 0.5).is_none());
    show_menu(menu());
    assert!(present(Place::Middle, 0, (1920, 1080)).is_none(), "the present that asks first does not wait");
    let (first, picture) = until_drawn(Place::Middle, 0, (1920, 1080));
    assert_eq!((picture.width, picture.height), (800, 1080));
    let pixels = picture.rgba.unwrap();
    let ground = pixels[0];
    assert_eq!(ground[..3], theme::GROUND, "straight alpha: the colour as it is");
    assert_eq!(ground[3], (MENU_OPACITY * 255 / 100) as u8);
    assert_eq!(pixels[120 * 800 + 120], [theme::WHITE[0], theme::WHITE[1], theme::WHITE[2], 255]);
    let middle = scene_point(0.5, 0.5).unwrap();
    assert!((middle[0] - 960.0).abs() < 0.01 && (middle[1] - 540.0).abs() < 0.01, "{middle:?}");
    assert!(present(Place::Middle, first, (1920, 1080)).is_none(), "drawn already");

    // The upload failed or the output changed: drawn again for the one asked for now.
    let (again, _) = until_drawn(Place::Middle, 0, (1920, 1080));
    let (larger, picture) = until_drawn(Place::Middle, 0, (3840, 2160));
    assert_eq!((picture.width, picture.height), (1600, 2160));
    assert!(first < again && again < larger);

    // A card in the menu's place: the picture before it stays where it was until a present takes the card's.
    let card = |at: Option<[f32; 2]>| {
        let mut scene = Scene::new(400.0, 100.0);
        (scene.at, scene.glass) = (at, at.is_none());
        scene
    };
    let output = (3840, 2160);
    assert_eq!((menu_at((1600, 2160), output), menu_on_glass()), ((0, 0), false));
    show_menu(card(Some([0.5, 0.25])));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(menu_at((1600, 2000), output), (0, 80), "not taken yet");
    let (small, picture) = until_drawn(Place::Middle, larger, output);
    assert_eq!((picture.width, picture.height), (800, 200));
    assert_eq!(menu_at((800, 200), output), (1520, 490));
    show_menu(card(None));
    let (larger, _) = until_drawn(Place::Middle, small, output);
    assert_eq!((menu_at((800, 200), output), menu_on_glass()), ((0, 980), false), "at the side again, and on plain glass");
    // Only where the blur is asked for does a scene that wants it have the game softened behind it.
    ask_menu_blur(true);
    let (larger, _) = until_drawn(Place::Middle, larger, output);
    assert!(menu_on_glass());
    ask_menu_blur(false);
    let (larger, _) = until_drawn(Place::Middle, larger, output);
    assert!(!menu_on_glass());

    // The monitor beside it, and drawn again as its look changes.
    ask_monitor_opacity(100);
    show_monitor(Scene::new(300.0, 100.0));
    let (number, picture) = until_drawn(Place::Corner, 0, (1920, 1080));
    assert_eq!((picture.width, picture.height), (225, 75));
    assert_eq!(picture.rgba.unwrap()[0][3], 255);
    assert_eq!(monitor_at((225, 75), (1920, 1080)), (12, 12));
    ask_monitor_scale(200);
    let (number, picture) = until_drawn(Place::Corner, number, (1920, 1080));
    assert_eq!((picture.width, picture.height), (450, 150));
    ask_monitor_corner(9);
    assert_eq!(monitor_at((450, 150), (1920, 1080)), (735, 24), "past the places is the top centre");
    // One that fits nowhere takes the one before it away.
    show_monitor(Scene::new(9000.0, 100.0));
    std::thread::sleep(Duration::from_millis(100));
    assert!(present(Place::Corner, number, (1920, 1080)).is_none());

    hide_menu();
    assert!(scene_point(0.5, 0.5).is_none());
    assert!(super::super::shown(), "the monitor stays");
    hide_monitor();
    assert!(!super::super::shown());
    // Shown again, it is drawn for the output known from before.
    let first = show_menu(menu());
    until_drawn(Place::Middle, larger, (3840, 2160));
    // Who takes its own card away leaves the one that came after it.
    let second = show_menu(card(None));
    assert!(!hide_shown(&first) && super::super::shown());
    assert!(hide_shown(&second) && !super::super::shown());
    assert!(!hide_shown(&second));
}

#[test]
fn the_monitors_key_runs_its_owner_once_a_press() {
    if run_in_child("the_monitors_key_runs_its_owner_once_a_press") {
        return;
    }
    static PRESSES: AtomicUsize = AtomicUsize::new(0);
    use crate::overlay::perf::key;
    let settle = || std::thread::sleep(Duration::from_millis(40));
    key(true);
    key(false);
    on_monitor_key(|| {
        PRESSES.fetch_add(1, Ordering::Relaxed);
    });
    // The input's poll and the present's see the same press, one of them a moment late.
    settle();
    for held in [true, true, false, true, false, false] {
        key(held);
    }
    assert_eq!(PRESSES.load(Ordering::Relaxed), 1);
    settle();
    key(true);
    key(false);
    assert_eq!(PRESSES.load(Ordering::Relaxed), 2);
}

/// The menu over an even picture on a real device, against what each output should hold: display values,
/// PQ at the paper white, linear light and linear light at the paper white. Then the same over glass: what its
/// grounds let through is the picture softened (even as it was) and dimmed.
#[test]
fn a_panel_has_the_right_light_in_sdr_hdr10_and_scrgb() {
    if run_in_child("a_panel_has_the_right_light_in_sdr_hdr10_and_scrgb") {
        return;
    }
    const NITS: f32 = 203.0;
    const SIZE: (u32, u32) = (1280, 720);
    ask_menu_blur(true);
    let host = crate::host::host().expect("a D3D12 device");
    let queue = host.with_queue(crate::queues::GRAPHICS, |q| q.clone());
    let mut gpu = Gpu::from_queue(&host.device, &queue, DeviceOwnership::SharedEngine).unwrap();
    crate::hdr::set_paper_white(NITS);
    let linear = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    const RGB10: (OffscreenFormat, DXGI_FORMAT) = (OffscreenFormat::Rgb10, DXGI_FORMAT_R10G10B10A2_UNORM);
    const FP16: (OffscreenFormat, DXGI_FORMAT) = (OffscreenFormat::Fp16 { scale: 1.0 }, DXGI_FORMAT_R16G16B16A16_FLOAT);
    // How much of the light behind it glass leaves, in the steps each output has.
    for ((offscreen, format), hdr, glass) in [
        (RGB10, false, None),
        (RGB10, true, None),
        (FP16, false, None),
        (FP16, true, None),
        (RGB10, false, Some(0.62)),
        (RGB10, true, Some(0.87)),
        (FP16, false, Some(0.35)),
        (FP16, true, Some(0.35)),
    ] {
        let shade: u8 = if glass.is_some() { 128 } else { 0 };
        let dim: f32 = glass.unwrap_or(1.0);
        crate::hdr::set_active(hdr);
        let mut target = Offscreen::new(&gpu, SIZE.0, SIZE.1, offscreen).unwrap();
        let rgba = [shade, shade, shade, 255].repeat((SIZE.0 * SIZE.1) as usize);
        target.set_backdrop(&mut gpu, &Image { width: SIZE.0, height: SIZE.1, rgba }, 0).unwrap();
        let back = target.keep_alive().0;
        // 1000 by 720 pixels: its left half is a field of the accent, its right one its ground.
        let mut scene = Scene::new(1500.0, 1080.0);
        scene.rect(area(0.0, 0.0, 750.0, 1080.0), 0.0, theme::ACCENT);
        scene.glass = glass.is_some();
        show_menu(scene);
        let deadline = Instant::now() + Duration::from_secs(20);
        // Kept until the picture was read back, when all of them have run.
        let mut lists = Vec::new();
        let kept = loop {
            let list = host.new_list().unwrap();
            target.restore(&list.list, D3D12_RESOURCE_STATE_COMMON);
            let to = |from, to| unsafe { list.list.ResourceBarrier(&[crate::host::transition(&back, from, to)]) };
            to(D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST);
            let drawn = super::super::record(host, &list.list, &back, format, SIZE.0, SIZE.1);
            to(D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COMMON);
            list.close();
            host.execute(&[&list]);
            lists.push(list);
            if let Some(kept) = drawn {
                break kept;
            }
            assert!(Instant::now() < deadline, "the menu was never drawn");
            std::thread::sleep(Duration::from_millis(5));
        };
        // Its left half, its right half and beside it.
        let at = |x: u32| ((SIZE.1 / 2) * SIZE.0 + x) as usize;
        let [field, ground, beside] = [250, 750, 1200].map(at);
        let solid = (MENU_OPACITY * 255 / 100) as f32 / 255.0;
        if offscreen == OffscreenFormat::Rgb10 {
            let words = target.read_rgb10(&mut gpu, D3D12_RESOURCE_STATE_COMMON).unwrap();
            let channels = |word: u32| [0, 10, 20].map(|shift| (word >> shift & 1023) as f32);
            let expected = |colour: theme::Rgb| {
                if hdr { channels(crate::hdr::pq_word(colour, NITS)) } else { colour.map(|v| f32::from(v) * 1023.0 / 255.0) }
            };
            for i in 0..3 {
                let (g, d) = (channels(words[field])[i], channels(words[ground])[i]);
                // Over glass the noise of half a step of an 8-bit screen, two of these.
                assert!((g - expected(theme::ACCENT)[i]).abs() <= 3.0, "hdr {hdr}, glass {glass:?}: field {i} is {g}, not {:?}", expected(theme::ACCENT));
                let through = f32::from(shade) * 1023.0 / 255.0;
                let wanted = expected(theme::GROUND)[i] * solid + through * dim * (1.0 - solid);
                assert!((d - wanted).abs() <= 3.0, "hdr {hdr}, glass {glass:?}: ground {i} is {d}, not {wanted}");
                assert!((channels(words[beside])[i] - through).abs() <= 1.0, "nothing is drawn beside it");
            }
        } else {
            let values = target.read_linear(&mut gpu, D3D12_RESOURCE_STATE_COMMON).unwrap();
            let light = if hdr { NITS / 80.0 } else { 1.0 };
            for i in 0..3 {
                let (g, d) = (values[4 * field + i], values[4 * ground + i]);
                assert!((g - linear(theme::ACCENT[i]) * light).abs() < 0.01, "hdr {hdr}: field {i} is {g}");
                let wanted = linear(theme::GROUND[i]) * light * solid + linear(shade) * dim * (1.0 - solid);
                assert!((d - wanted).abs() < 0.002, "hdr {hdr}, glass {glass:?}: ground {i} is {d}, not {wanted}");
                assert!((values[4 * beside + i] - linear(shade)).abs() < 0.001, "nothing is drawn beside it");
            }
        }
        drop((kept, lists));
        hide_menu();
    }
}

/// What is behind the glass is softened: a sharp edge of the picture is a slow slope under the menu's ground, and as it
/// was beside the menu and where the menu's outline lets the game be seen.
#[test]
fn glass_softens_what_is_behind_it_and_only_there() {
    if run_in_child("glass_softens_what_is_behind_it_and_only_there") {
        return;
    }
    const SIZE: (u32, u32) = (1280, 720);
    ask_menu_blur(true);
    let host = crate::host::host().expect("a D3D12 device");
    let queue = host.with_queue(crate::queues::GRAPHICS, |q| q.clone());
    let mut gpu = Gpu::from_queue(&host.device, &queue, DeviceOwnership::SharedEngine).unwrap();
    crate::hdr::set_active(false);
    let mut target = Offscreen::new(&gpu, SIZE.0, SIZE.1, OffscreenFormat::Rgb10).unwrap();
    // Black above the middle, white below it.
    let rgba: Vec<u8> = (0..SIZE.0 * SIZE.1).flat_map(|i| if i / SIZE.0 < 360 { [0, 0, 0, 255] } else { [255; 4] }).collect();
    target.set_backdrop(&mut gpu, &Image { width: SIZE.0, height: SIZE.1, rgba }, 0).unwrap();
    let back = target.keep_alive().0;
    let mut scene = Scene::new(1500.0, 1080.0);
    scene.outline = vec![[0.0, 0.0], [1200.0, 0.0], [1200.0, 1080.0], [0.0, 1080.0]];
    scene.veil = Some(scene::Veil { x: [0.0, 1200.0], opacity: [0.7, 0.7] });
    scene.glass = true;
    show_menu(scene);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut lists = Vec::new();
    // Twice: the second time the buffers of the first are used again.
    let mut drawn = Vec::new();
    while drawn.len() < 2 {
        let list = host.new_list().unwrap();
        target.restore(&list.list, D3D12_RESOURCE_STATE_COMMON);
        let to = |from, to| unsafe { list.list.ResourceBarrier(&[crate::host::transition(&back, from, to)]) };
        to(D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST);
        drawn.extend(super::super::record(host, &list.list, &back, DXGI_FORMAT_R10G10B10A2_UNORM, SIZE.0, SIZE.1));
        to(D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COMMON);
        list.close();
        host.execute(&[&list]);
        lists.push(list);
        assert!(Instant::now() < deadline, "the menu was never drawn");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(drawn[0].len(), 4, "the picture's pixels and the glass's three buffers");
    let words = target.read_rgb10(&mut gpu, D3D12_RESOURCE_STATE_COMMON).unwrap();
    let at = |x: u32, y: u32| (words[(y * SIZE.0 + x) as usize] >> 10 & 1023) as f32;
    let column = |x: u32| [20, 330, 355, 365, 390, 700].map(|y| at(x, y));
    // Under 0.7 of the ground: 0.3 of the picture at 0.62 of its light.
    let ground = f32::from(theme::GROUND[1]) * 1023.0 / 255.0 * 0.7;
    let [top, above, near, past, below, bottom] = column(400);
    assert!((top - ground).abs() <= 4.0 && (bottom - ground - 1023.0 * 0.62 * 0.3).abs() <= 4.0, "{top} {bottom}");
    assert!(top < above && above < near && near < past && past < below && below < bottom, "{:?}", column(400));
    assert!(past - near < 40.0, "no edge is left: {near} {past}");
    // Past the outline, and beside the menu's picture.
    for x in [900, 1200] {
        let [top, .., bottom] = column(x);
        assert_eq!((top, at(x, 359), at(x, 360), bottom), (0.0, 0.0, 1023.0, 1023.0), "at {x}");
    }
    drop((drawn, lists));
    hide_menu();
}
