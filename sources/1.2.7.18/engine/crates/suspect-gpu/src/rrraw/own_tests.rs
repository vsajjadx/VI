use super::*;
use windows::Win32::Graphics::Direct3D12::*;

const RENDER: [u32; 2] = [1280, 720];
const UAV: D3D12_RESOURCE_FLAGS = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
const RTV: D3D12_RESOURCE_FLAGS = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;

fn texture(format: DXGI_FORMAT, [width, height]: [u32; 2], flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(width),
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    }
}

/// Beer RR runs beside a shared pool without a variable, and `0` still leaves it off.
#[test]
fn a_shared_pool_makes_room_unless_the_switch_says_no() {
    assert!(switch(None), "a player does not have to write a variable");
    for (value, wanted) in [
        (None, ON_BY_DEFAULT), (Some(""), ON_BY_DEFAULT), (Some("maybe"), ON_BY_DEFAULT), (Some("0"), false), (Some(" 0 "), false),
        (Some("OFF"), false), (Some("false"), false), (Some("no"), false), (Some("1"), true), (Some(" 1 "), true),
        (Some("on"), true), (Some("TRUE"), true), (Some("yes"), true),
    ] {
        assert_eq!(switch(value.map(OsStr::new)), wanted, "{value:?}");
    }
}

/// The budgets are of players' cards: 8 GB, and the 5 GiB of a 6 GB one.
#[test]
fn a_card_that_shares_starts_beer_rr_only_with_room_for_its_textures() {
    let mib = |n: u64| Some(n << 20);
    for budget in [6859, 7188, 9200] {
        for render in [[1280, 720], [1712, 960], [1920, 1080], [2560, 1440]] {
            let bytes = at_start(true, mib(budget), Some(render)).unwrap();
            assert!((1..=CEILING).contains(&bytes), "{budget} {render:?}");
        }
        assert!(at_start(true, mib(budget), Some([3840, 2160])).is_err(), "4K without upscaling");
        assert!(at_start(true, mib(budget), None).is_err(), "armed blindly, there is no way back");
        assert!(at_start(false, mib(budget), Some(RENDER)).is_err(), "the switch");
    }
    assert!(at_start(true, mib(5120), Some(RENDER)).is_err(), "a 6 GB card");
    assert!(at_start(true, None, Some(RENDER)).is_err(), "no figures");
    assert_eq!(expected(RENDER) >> 20, 86);
}

/// A mode that the start would refuse is not taken while the title runs either.
#[test]
fn while_beer_rr_runs_beside_shared_memory_a_mode_the_start_would_refuse_is_not_taken() {
    use crate::rrraw::state::{ArmReport, TitleMode, arm};
    let name = concat!(module_path!(), "::while_beer_rr_runs_beside_shared_memory_a_mode_the_start_would_refuse_is_not_taken");
    const SHARED: &str = "SUSPECT_ALIAS_SHARE";
    if std::env::var_os("SUSPECT_TEST_RAW_TAKES").is_none() {
        for shared in ["1", "0"] {
            let env = [("SUSPECT_TEST_RAW_TAKES", Some("1")), (SHARED, Some(shared)), ("SUSPECT_RR_RAW", Some("1"))];
            crate::cardmem::isolated_gpu_test_env(name, None, &env, || unreachable!("the child has its variable"));
        }
        return;
    }
    let shared = std::env::var(SHARED).as_deref() == Ok("1");
    crate::dlss::record_dispatched_sizes([2560, 1440], [3840, 2160]);
    assert!(takes(1.0), "not armed yet");
    assert!(arm(ArmReport { sites: ArmReport::ALL_SITES, hooks: 0, title: TitleMode::Beer, reason: "ok" }));
    assert_eq!([1.0, 0.77, 2.0 / 3.0, 0.5].map(takes), [!shared, !shared, true, true], "4K, shared: {shared}");
}

/// What the chain's checks take at the render size is kept out, whatever its flags: a texture they would take and
/// this would not is a picture without its reflections.
#[test]
fn every_format_the_raw_chain_takes_is_kept_out_at_the_render_size() {
    use crate::rrraw::guides::surfaces as guides;
    let checks = [
        // `energy::check_texture`: the ray words, the opaque and layer outputs, the owners, the samples, the hits.
        &[DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32_TYPELESS, DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R16G16_FLOAT][..],
        // `distance::depth_view`.
        &[DXGI_FORMAT_R32_FLOAT, DXGI_FORMAT_R32_TYPELESS, DXGI_FORMAT_R32G8X24_TYPELESS],
        // `layers::plan`'s samples.
        &[DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT],
        guides::SURFACE_FORMATS, guides::DEPTH_FORMATS, guides::RAY_FORMATS, guides::OWNER_FORMATS, guides::LAYER_FORMATS,
    ];
    for &format in checks.into_iter().flatten() {
        for flags in [UAV, RTV, UAV | RTV, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL] {
            for size in [RENDER, [1296, 736]] {
                assert!(need(&texture(format, size, flags), 0, Some(RENDER), &[]).is_some(), "{format:?} {flags:?} {size:?}");
            }
        }
        assert!(need(&texture(format, [1920, 1080], UAV), 0, None, &[]).is_some(), "{format:?}: the render size not known");
    }
    // The material, and an exposure of any format.
    assert_eq!(need(&texture(DXGI_FORMAT_R8G8B8A8_UNORM, RENDER, UAV), 0, Some(RENDER), &[]), Some(Need::Named));
    assert_eq!(need(&texture(DXGI_FORMAT_R16_FLOAT, [1, 1], UAV), 0, Some(RENDER), &[]), Some(Need::Named));
    // A trace on half the grid.
    assert_eq!(need(&texture(DXGI_FORMAT_R32_UINT, [640, 360], UAV), 0, Some(RENDER), &[]), Some(Need::Named));
}

#[test]
fn the_other_members_go_on_sharing() {
    let none = |desc: D3D12_RESOURCE_DESC| assert_eq!(need(&desc, 0, Some(RENDER), &[]), None, "{desc:?}");
    none(texture(DXGI_FORMAT_R11G11B10_FLOAT, [640, 360], UAV));
    none(texture(DXGI_FORMAT_R16G16B16A16_FLOAT, [1920, 1080], UAV));
    none(texture(DXGI_FORMAT_R32_TYPELESS, [2048, 2048], D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL));
    none(texture(DXGI_FORMAT_R16_FLOAT, RENDER, UAV));
    none(texture(DXGI_FORMAT_R8_UNORM, RENDER, UAV));
    none(D3D12_RESOURCE_DESC { DepthOrArraySize: 4, ..texture(DXGI_FORMAT_R32_UINT, RENDER, UAV) });
    none(D3D12_RESOURCE_DESC {
        SampleDesc: DXGI_SAMPLE_DESC { Count: 4, Quality: 0 },
        ..texture(DXGI_FORMAT_R32_UINT, RENDER, RTV)
    });
    none(D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE3D,
        ..texture(DXGI_FORMAT_R11G11B10_FLOAT, RENDER, UAV)
    });
    none(crate::poolheap::buffer_desc(1 << 20));
}

#[test]
fn what_is_kept_out_never_passes_its_ceiling() {
    let needs = [(Some(Need::Named), 60), (None, 1000), (Some(Need::Wide), 50), (Some(Need::Seen), 30), (Some(Need::Named), 10)];
    let kept = |room| {
        let (kept, bytes) = choose(&needs, room);
        assert!(bytes <= room);
        assert_eq!(bytes, needs.iter().zip(&kept).filter(|(_, kept)| **kept).map(|((_, bytes), _)| bytes).sum::<u64>());
        kept.iter().map(|&kept| u8::from(kept)).collect::<Vec<_>>()
    };
    assert_eq!(kept(u64::MAX), [1, 0, 1, 1, 1]);
    assert_eq!(kept(150), [1, 0, 1, 1, 1]);
    assert_eq!(kept(149), [1, 0, 0, 1, 1]);
    // Not all that is described fits: what does is kept, and never at the cost of a surer one.
    assert_eq!(kept(99), [1, 0, 0, 1, 0]);
    assert_eq!(kept(89), [0, 0, 0, 1, 1]);
    assert_eq!(kept(29), [0, 0, 0, 0, 1]);
    assert_eq!(kept(9), [0; 5]);
}

/// At a large render size the title's targets of the chain's formats can be more than the ceiling holds. All of them out
/// was too much, so nothing was, and the chain was refused for the whole run.
#[test]
fn a_pool_with_more_than_fits_keeps_out_what_the_chain_was_seen_to_bind() {
    const RENDER: [u32; 2] = [2560, 1440];
    const FORMATS: [DXGI_FORMAT; 4] =
        [DXGI_FORMAT_R11G11B10_FLOAT, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R16G16_FLOAT, DXGI_FORMAT_R8G8B8A8_TYPELESS];
    let each = expected(RENDER) / TEXTURES;
    let place = |i: usize| i * (16 << 20);
    let members: Vec<_> = (0..69).map(|i| texture(FORMATS[i % 4], RENDER, UAV)).collect();
    let binds = |i: usize| i % 3 == 2;
    let kept = |seen: &[Shape]| {
        let needs: Vec<_> =
            members.iter().enumerate().map(|(i, desc)| (need(desc, place(i), Some(RENDER), seen), each)).collect();
        choose(&needs, CEILING)
    };
    let (described, bytes) = kept(&[]);
    assert!(bytes > CEILING - each && bytes <= CEILING, "as many as fit");
    assert!((0..members.len()).any(|i| binds(i) && !described[i]), "the description alone cannot tell which");
    // The refusal has it learnt; the next placement has the same targets at the same places.
    let seen: Vec<_> =
        (0..members.len()).filter(|&i| binds(i)).map(|i| Shape::of(&members[i], Some(place(i)), Some(RENDER))).collect();
    let (learnt, bytes) = kept(&seen);
    assert!(bytes <= CEILING);
    assert!((0..members.len()).all(|i| !binds(i) || learnt[i]), "all {} of the chain's", seen.len());
}

/// A new placement has new objects, and another resolution other sizes.
#[test]
fn a_shape_seen_bound_is_known_again_in_the_next_placement() {
    let need = |desc: &D3D12_RESOURCE_DESC, render, seen: &[Shape]| need(desc, 0, render, seen);
    let of = |desc: &D3D12_RESOURCE_DESC, render| Shape::of(desc, Some(1 << 20), render);
    let odd = texture(DXGI_FORMAT_R10G10B10A2_UNORM, RENDER, UAV);
    assert_eq!(need(&odd, Some(RENDER), &[]), None);
    let seen = [of(&odd, Some(RENDER))];
    assert_eq!(need(&odd, Some(RENDER), &seen), Some(Need::Seen));
    assert_eq!(super::need(&odd, 1 << 20, Some(RENDER), &seen), Some(Need::Bound), "at its place");
    assert_eq!(need(&D3D12_RESOURCE_DESC { Flags: UAV | RTV, ..odd }, Some(RENDER), &seen), Some(Need::Seen), "the layer's flag");
    let elsewhere = [Shape::of(&odd, None, Some(RENDER))];
    assert_eq!(need(&odd, Some(RENDER), &elsewhere), None, "one outside the pool says nothing of the pool's");
    let larger = texture(DXGI_FORMAT_R10G10B10A2_UNORM, [1712, 960], UAV);
    assert_eq!(need(&larger, Some([1712, 960]), &seen), Some(Need::Seen));
    assert_eq!(need(&larger, Some(RENDER), &seen), None);
    assert_eq!(need(&texture(DXGI_FORMAT_R10G10B10A2_UNORM, RENDER, RTV), Some(RENDER), &seen), None);
    // One of another size is known by that size alone.
    let small = texture(DXGI_FORMAT_R10G10B10A2_UNORM, [320, 180], UAV);
    let seen = [of(&small, Some(RENDER))];
    assert_eq!(need(&small, Some([1712, 960]), &seen), Some(Need::Seen));
    assert_eq!(need(&odd, Some(RENDER), &seen), None);
}

/// The water's textures are first refused where water is first seen: after the first learning, for the whole run.
#[test]
fn a_placement_is_asked_for_again_only_for_a_texture_not_seen_before_and_never_a_third() {
    let mut learnt = Learnt::new();
    assert!(!learnt.due(10_000), "nothing was refused");
    assert!(learnt.refused(true, 500));
    assert!(!learnt.refused(true, 520), "it learns already");
    assert!(!learnt.due(500 + LEARN_FRAMES - 1));
    assert!(learnt.due(500 + LEARN_FRAMES));
    assert!((0..1000).all(|frames| !learnt.refused(false, 600 + frames) && !learnt.due(600 + frames)), "what is known");
    assert!(learnt.refused(true, 5000));
    assert!(learnt.due(5000 + LEARN_FRAMES));
    assert!((0..1000).all(|frames| !learnt.refused(true, 6000 + frames) && !learnt.due(6000 + frames)));
    let shapes = (1..200).map(|n| Shape::of(&texture(DXGI_FORMAT_R8_UNORM, [n, 1], UAV), None, None));
    assert_eq!(shapes.filter(|&shape| learnt.note(shape)).count(), MOST_SHAPES);
    assert!(!learnt.note(learnt.shapes[0]));
}

#[test]
fn a_boot_without_beer_rr_keeps_nothing_out() {
    let desc = texture(DXGI_FORMAT_R32_UINT, RENDER, UAV);
    assert!(!crate::rrraw::armed());
    assert!(kept_out([(&desc, 0, 1 << 20)].into_iter(), 0).is_empty());
}

mod on_the_card {
    use super::*;
    use crate::resource::HostTexture;
    use std::sync::Arc;
    use windows::core::{IUnknown, Interface};

    const BASE: usize = 0x7000_0000_0000;
    const PART: usize = 512 << 20;
    const CASE: &str = "SUSPECT_TEST_RR_RAW_POOL_CASE";

    /// Every member shares the same pages with the others.
    fn same_pages(from: usize, to: usize, out: &mut Vec<(usize, [usize; 2])>) -> bool {
        out.extend((from..to).step_by(64 << 10).map(|at| (at, [1, (at - BASE) % PART])));
        true
    }

    fn arm() -> bool {
        crate::rrraw::arm(crate::rrraw::ArmReport {
            sites: crate::rrraw::ArmReport::ALL_SITES,
            hooks: 0,
            title: crate::rrraw::TitleMode::Beer,
            reason: "ok",
        })
    }

    /// The title places its pool: `descs` at the pool's addresses in turn, all made before the first has a host copy.
    fn place(host: &crate::host::Host, descs: &[D3D12_RESOURCE_DESC]) -> Vec<(IUnknown, Arc<HostTexture>)> {
        let (kind, flags, protect) = crate::regions::POOL;
        crate::regions::mapped_pages_from(same_pages);
        crate::regions::reserved(BASE, descs.len() * PART, kind, flags, protect, false);
        let made: Vec<IUnknown> = descs
            .iter()
            .enumerate()
            .map(|(i, desc)| {
                let desc = D3D12_RESOURCE_DESC1 {
                    Dimension: desc.Dimension,
                    Width: desc.Width,
                    Height: desc.Height,
                    DepthOrArraySize: desc.DepthOrArraySize,
                    MipLevels: desc.MipLevels,
                    Format: desc.Format,
                    SampleDesc: desc.SampleDesc,
                    Flags: desc.Flags,
                    ..Default::default()
                };
                let mut raw = std::ptr::null();
                assert_eq!(
                    crate::resource::create_at_address(
                        host.device.as_raw().cast_const().cast(),
                        (BASE + i * PART) as u64,
                        (&raw const desc).cast(),
                        crate::barriers::LAYOUT_UNDEFINED,
                        std::ptr::null(),
                        &crate::resource::PAGEABLE_IIDS[0],
                        &mut raw,
                    ),
                    crate::object::S_OK
                );
                assert!(!raw.is_null());
                // SAFETY: the successful title call handed back an owning interface.
                unsafe { IUnknown::from_raw(raw.cast_mut().cast()) }
            })
            .collect();
        made.into_iter()
            .map(|object| {
                let copy = crate::resource::host_copy(object.as_raw().cast()).expect("host copy");
                (object, copy)
            })
            .collect()
    }

    fn pooled(placed: &[(IUnknown, Arc<HostTexture>)]) -> Vec<bool> {
        placed.iter().map(|(_, copy)| copy.pooled()).collect()
    }

    /// The cases with the switch off, and with nothing said, are the engine as it was: every texture of the chain lies
    /// in the pool's heap and is refused.
    #[test]
    #[ignore = "requires a D3D12 adapter; the pool is shared by SUSPECT_ALIAS_SHARE=1"]
    fn beer_rr_has_its_textures_out_of_a_shared_pool_and_the_rest_stay_as_they_were() {
        let name = concat!(module_path!(), "::beer_rr_has_its_textures_out_of_a_shared_pool_and_the_rest_stay_as_they_were");
        let Ok(case) = std::env::var(CASE) else {
            let unsaid = if ON_BY_DEFAULT { "kept" } else { "off" };
            for (case, on) in [("kept", Some("1")), ("off", Some("0")), (unsaid, None)] {
                crate::cardmem::isolated_gpu_test_env(
                    name,
                    None,
                    &[(CASE, Some(case)), (SWITCH, on), ("SUSPECT_ALIAS_SHARE", Some("1")), ("SUSPECT_RR_RAW", Some("1"))],
                    || unreachable!("the child has a case"),
                );
            }
            return;
        };
        suspect_core::logging::init();
        let host = crate::host::host().expect("D3D12 device");
        crate::cardmem::ask(Some(7188 << 20));
        assert!(crate::cardmem::share_pool());
        for output in [None, Some((1920, 1080))] {
            assert_eq!(fits_the_pool(output), Err("alias_pool_shared"), "{output:?}: no upscaler here, so no render size");
        }
        assert_eq!(fits_beside(Some(RENDER)), if case == "kept" { Ok(()) } else { Err("alias_pool_shared") });

        let _ = crate::dlss::render_size(1920, 1080);
        let render = crate::dlss::told_render().expect("the render size the title was told");
        let depth = D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL;
        let descs = [
            texture(DXGI_FORMAT_R32_TYPELESS, render, depth),
            texture(DXGI_FORMAT_R32_UINT, render, UAV),
            texture(DXGI_FORMAT_R11G11B10_FLOAT, render, UAV),
            texture(DXGI_FORMAT_R16G16_FLOAT, render, RTV | UAV),
            texture(DXGI_FORMAT_R16G16B16A16_FLOAT, [1, 1], UAV),
            // The others'.
            texture(DXGI_FORMAT_R16G16B16A16_FLOAT, [2048, 2048], UAV),
            texture(DXGI_FORMAT_R16_FLOAT, render, UAV),
            texture(DXGI_FORMAT_R10G10B10A2_UNORM, render, RTV),
        ];
        let (ours, others) = (5, descs.len() - 5);

        let stock = place(host, &descs);
        assert!(pooled(&stock).iter().all(|&pooled| pooled), "without Beer RR all share");
        let before = crate::poolheap::places_for_test();
        assert_eq!(before.len(), descs.len());
        drop(stock);

        assert!(arm(), "Beer RR armed");
        let armed = place(host, &descs);
        let after = crate::poolheap::places_for_test();
        if case == "off" {
            assert_eq!(before, after, "the same places");
            assert!(armed.iter().all(|(_, copy)| crate::rrraw::require_own(copy) == Err(crate::rrraw::SHARED_BINDING)));
            assert!(!learning());
            return;
        }
        assert_eq!(pooled(&armed), [vec![false; ours], vec![true; others]].concat());
        assert!(armed[..ours].iter().all(|(_, copy)| copy.in_alias_pool() && crate::rrraw::require_own(copy).is_ok()));
        assert_eq!(after.iter().map(|place| place.0).collect::<Vec<_>>(), (ours..descs.len()).map(|i| BASE + i * PART).collect::<Vec<_>>());
        assert_eq!(crate::poolheap::vram_snapshot().own_fallbacks, 0, "what is kept out is no fallback");
        assert!(!learning());

        // The ceiling is the placement's: what its other layouts keep out counts.
        let ray_words = [(&descs[1], 0, 4 << 20)];
        assert_eq!(kept_out(ray_words.into_iter(), CEILING - (4 << 20)), [true]);
        assert_eq!(kept_out(ray_words.into_iter(), CEILING - (4 << 20) + 1), [false]);

        // One the description missed: refused, learnt, and the title asked for a frame reset.
        let odd = armed[descs.len() - 1].1.clone();
        assert_eq!(crate::rrraw::require_own(&odd), Err(crate::rrraw::SHARED_BINDING));
        assert!(learning());
        let mut request = Box::new(0u8);
        crate::dlss::reset_hooked((&raw mut *request) as usize);
        crate::dlss::render_thread_hooked();
        let asked = |request: &mut u8| {
            learnt_enough();
            crate::dlss::render_frame_begins(1);
            // SAFETY: a live byte.
            unsafe { std::ptr::from_mut(request).read_volatile() != 0 }
        };
        assert!(!asked(&mut request), "too early");
        (0..LEARN_FRAMES).for_each(|_| crate::queue::record_present_for_test());
        assert!(asked(&mut request));
        assert!(!learning());
        drop((odd, armed));
        let again = place(host, &descs);
        assert_eq!(pooled(&again), [vec![false; ours], vec![true; others - 1], vec![false]].concat());
        assert!(crate::rrraw::require_own(&again[descs.len() - 1].1).is_ok());
        // Another not seen before: once more, and no third time.
        for (i, learns) in [(descs.len() - 2, true), (descs.len() - 3, false)] {
            assert!(crate::rrraw::require_own(&again[i].1).is_err());
            assert_eq!(learning(), learns);
            (0..LEARN_FRAMES).for_each(|_| crate::queue::record_present_for_test());
            learnt_enough();
            assert_eq!((learning(), learnt().asked), (false, 2));
        }
        assert!(crate::rrraw::require_own(&again[descs.len() - 2].1).is_err());
        assert!(!learning(), "it was refused before, and would be again");
        // Of two alike with room for one, the one where the chain was seen to bind it.
        let odd = |i: usize| (&descs[descs.len() - 1], i * PART, 4 << 20);
        assert_eq!(kept_out([odd(2), odd(descs.len() - 1)].into_iter(), CEILING - (4 << 20)), [false, true]);
        // SAFETY: asked of the live device.
        unsafe { host.device.GetDeviceRemovedReason() }.expect("device removed");
    }
}
