//! That the program is taken for one program of the title alone and only where it fits, that its being there changes
//! nothing of what is kept by the folder's files, and what it computes (`card`).
//!
//! `the_program_reads_the_views_the_title_s_reads` and `the_program_fits_the_title_s_translation` are adapted from the
//! tests of Kelvaroq-Resurrectum's build 19 (copyright (C) 2026 the Kelvaroq contributors, GPL-3.0-or-later).

use suspect_shader::emit::UserData;

use super::*;
use crate::shader_replace::{FOLDER, SLOT_SHIFTS, apply_file, missing_wide_variants};

mod card;
mod run;

const SOURCE: &str = include_str!("34fb51b8a0312e82.compute.hlsl");

/// The slots of the smaller heap, and lanes that will do.
const HEAP: (u32, u32) = (999_999, 606_783);
const LANES: (u32, u32) = (32, 32);

/// The title's program out of the catalog of its shaders that a run of the engine keeps (`created-shaders.bin`), which
/// `SUSPECT_TEST_SHADER_CATALOG` names. It is the player's: none of it is in the sources, nor printed.
fn title_container() -> Vec<u8> {
    let path = std::env::var_os("SUSPECT_TEST_SHADER_CATALOG").expect("SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin");
    let wanted = u64::from_str_radix(PROGRAM, 16).unwrap();
    crate::pipeline::read_shader_containers(Path::new(&path))
        .expect("the catalog")
        .into_iter()
        .find(|c| u64::from_be_bytes(blake3::hash(c).as_bytes()[..8].try_into().unwrap()) == wanted)
        .expect("the title's program in the catalog")
}

/// The interface of the title's translation, as far as the program goes by it.
fn interface() -> HostShader {
    HostShader {
        stage: suspect_shader::HwStage::Cs,
        dxil: b"the translation's own".to_vec(),
        user_data: TABLES.map(|(slot, dword)| UserData { index: dword, slot, root: RootType::Table, dword: 0, sparse: dword }).to_vec(),
        samplers: Vec::new(),
        static_samplers: vec![card::clamped(0), card::clamped(0x14)],
        global_sampler_regs: false,
        root_cbvs: Vec::new(),
        root_srvs: vec![SLOT_TABLES],
        root_uavs: Vec::new(),
        store_provenance: Default::default(),
        root_indexed_views: Vec::new(),
        half_views: Vec::new(),
        half_accesses: 0,
        lds_meetings: [0; 2],
        constant_reads: Vec::new(),
        slot_views: Vec::new(),
        flat_tables: Vec::new(),
        promo_cbvs: Vec::new(),
        static_views: Vec::new(),
    }
}

#[test]
fn only_the_one_program_is_taken() {
    assert!(wanted(PROGRAM, "compute"), "and without being asked for");
    assert!(!wanted("34fb51b8a0312e83", "compute"));
    assert!(!wanted(PROGRAM, "pixel"));
}

#[test]
fn each_view_heap_has_its_own_variant() {
    let files = made().each_ref().map(|f| f.as_ref().expect("a usable program"));
    assert_ne!(files[0].bytes, files[1].bytes);
    let bound = |f: &File| f.bindings.iter().map(|b| (b.kind, b.space, b.lower, b.upper)).collect::<Vec<_>>();
    assert_eq!(bound(files[0]), bound(files[1]));
    assert_eq!(bound(files[0]).len(), 5, "the user data, two buffers, two samplers: {:?}", bound(files[0]));
    for (file, slots) in files.into_iter().zip([HEAP, (2_097_151, 1_703_935)]) {
        assert!(std::ptr::eq(choose(&interface(), slots, LANES).expect("its heap"), file), "{slots:?}");
    }
}

/// The title's program runs wherever something is not as the engine's takes it to be.
#[test]
fn whatever_is_off_leaves_the_title_s_program() {
    let host = interface();
    for lanes in [(32, 32), (32, 64), (16, 64), (8, 32)] {
        assert!(choose(&host, HEAP, lanes).is_ok(), "{lanes:?}");
    }
    for lanes in [(0, 0), (4, 4), (8, 16), (64, 64), (32, 0)] {
        assert!(choose(&host, HEAP, lanes).is_err_and(|why| why.contains("32 lanes")), "{lanes:?}");
    }
    for slots in [(0, 1), (HEAP.0 - 1, HEAP.1 - 1), (HEAP.0, HEAP.1 + 1), (2_097_151, HEAP.1), (2_097_152, 1_703_936)] {
        assert!(choose(&host, slots, LANES).is_err_and(|why| why.contains("view heap")), "{slots:?}");
    }
    let refused = |change: &dyn Fn(&mut HostShader)| {
        let mut other = host.clone();
        change(&mut other);
        choose(&other, HEAP, LANES).is_err()
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|h| h.user_data[0].sparse = 5), "a table elsewhere");
    assert!(refused(&|h| h.user_data[1].slot = 2), "another table");
    assert!(refused(&|h| h.user_data[1].dword = 1), "not its address");
    assert!(refused(&|h| h.user_data.truncate(1)), "one table");
    assert!(refused(&|h| h.root_srvs.clear()), "no lists");
    assert!(refused(&|h| h.static_samplers.reverse()), "the samplers the other way round");
    assert!(refused(&|h| h.static_samplers.truncate(1)), "one sampler");
    assert!(refused(&|h| h.static_samplers[1].address[0] = 1), "a sampler that wraps");
    assert!(refused(&|h| h.global_sampler_regs = true), "samplers at registers of the title's");
    let base = UserData { index: 6, slot: 0, root: RootType::Other(USER_GROUP_BASE), dword: 0, sparse: 6 };
    assert!(refused(&|h| h.user_data.push(base)), "a dispatch in parts");
}

/// Where it fits, what it binds beside the translation's is declared for it; where it does not, the translation is left
/// as it was, down to its code.
#[test]
fn a_translation_it_does_not_fit_is_left_whole() {
    let file = choose(&interface(), HEAP, LANES).unwrap();
    let mut short = interface();
    short.static_samplers.truncate(1);
    let before = short.clone();
    assert!(apply_file(PROGRAM, STAGE, &mut short, file).is_none(), "it binds a second sampler");
    assert_eq!(short, before);

    let mut host = interface();
    let applied = apply_file(PROGRAM, STAGE, &mut host, file).expect("it fits");
    assert_eq!(applied.bytes, file.bytes);
    assert!(!applied.packed_shifts, "it reads the shifts of the raw views from their own buffer");
    assert_eq!(host.root_srvs, [SLOT_TABLES, SLOT_SHIFTS]);
    assert_eq!(host.user_data, interface().user_data);
}

/// The program is no file of the folder: the size of the view heap and the name under which pipelines are made ahead go
/// by the folder's files, and neither they nor the switch know of it.
#[test]
fn what_is_kept_by_the_folder_s_files_does_not_see_it() {
    assert!(wanted(PROGRAM, STAGE) && made().iter().all(Result::is_ok), "it is taken here");
    let folder = FOLDER.get().and_then(|f| f.as_ref().ok());
    assert_eq!(missing_wide_variants(), folder.map_or(0, |files| files.values().filter(|f| f.wide.is_none()).count()));
    assert!(folder.is_none_or(|files| files.values().all(|f| !f.path.starts_with("built-in"))));
    let whole = include_str!("../../shader_replace.rs");
    for function in ["pub(crate) fn identity() -> ", "pub(super) fn missing_wide_variants() -> ", "\nfn files() -> ", "pub(crate) fn has_active_replacement("] {
        let body = whole.split_once(function).unwrap_or_else(|| panic!("{function}")).1.split_once("\n}\n").unwrap().0;
        assert!(!body.contains("probe_resolve") && !body.contains("built_in"), "{function}");
    }
}

/// The part for raw reflections under Ray Reconstruction is off: this engine gives no such word.
#[test]
fn the_word_for_raw_reflections_is_not_read() {
    assert!(SOURCE.contains("    const bool rrProbe = false;\n"));
    assert!(!SOURCE.contains("ud[0]"));
}

/// The program binds what the title's translation declares.
#[test]
#[ignore = "needs the title's shaders: SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin"]
fn the_program_fits_the_title_s_translation() {
    let mut host = crate::pipeline::translate_for_replacement(&title_container(), "").unwrap().host;
    println!("the translation: {}; samplers {:?}", crate::shader_replace::interface(&host), host.static_samplers);
    let file = choose(&host, heap_slots(), crate::host::wave_lanes()).unwrap_or_else(|why| panic!("{why}"));
    let applied = apply_file(PROGRAM, STAGE, &mut host, file).expect("it fits");
    assert_eq!(applied.bytes, file.bytes);
    assert_eq!(host.user_data.iter().map(|u| (u.slot, u.index)).collect::<Vec<_>>(), TABLES);
}

/// What the engine makes the title's pipeline of, in a process of its own with `env`: the program where it is `own`, else
/// the translation, byte for byte as without any of this. What is kept by the folder's files is the same in all of them.
fn runs(test: &str, env: &[(&str, Option<&str>)], own: bool) {
    let every = ["SUSPECT_SHADER_REPLACE", "SUSPECT_SHADER_REPLACE_SKIP", SWITCH].map(|name| (name, None));
    crate::cardmem::isolated_gpu_test_env(test, None, &[&every[..], env].concat(), || {
        crate::shader_replace::open().expect("no folder");
        let container = title_container();
        let shader = crate::pipeline::shader(STAGE, &container);
        let made_of = shader.translated().expect("a translation");
        let code = made_of.dxil_bytes(&shader).expect("its code");
        let ours = made().iter().any(|f| f.as_ref().unwrap().bytes == code);
        let title = crate::pipeline::translate_container(&container, false).expect("a translation").host;
        assert_eq!((made_of.replaced, ours, *code == *title.dxil), (own, own, !own));
        assert_eq!(made_of.packed_shifts, !own, "the shifts are left in the lists for the title's alone");
        if !own {
            assert_eq!((&made_of.host.root_srvs, &made_of.host.static_views), (&title.root_srvs, &title.static_views));
        }
        assert_eq!(crate::shader_replace::identity(), *blake3::hash(b"suspect-shader-replace-identity-v1\0").as_bytes());
        assert!([999_999, 2_097_151].contains(&heap_slots().0) && missing_wide_variants() == 0);
        assert!(!crate::shader_replace::has_active_replacement(PROGRAM, STAGE));
    });
}

macro_rules! runs {
    ($($name:ident: $env:expr, $own:expr;)*) => {$(
        #[test]
        #[ignore = "needs the title's shaders (SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin) and a card with waves of 32 lanes"]
        fn $name() {
            runs(concat!(module_path!(), "::", stringify!($name)), $env, $own);
        }
    )*};
}

runs! {
    the_engine_s_program_runs_unasked: &[], true;
    the_title_s_runs_with_the_switch_off: &[(SWITCH, Some("0"))], false;
    the_title_s_runs_without_replacements: &[("SUSPECT_SHADER_REPLACE", Some("0"))], false;
    the_title_s_runs_where_its_hash_is_left_out: &[("SUSPECT_SHADER_REPLACE_SKIP", Some("0x34FB51B8A0312E82"))], false;
}

/// The program reads the entries of the two tables that the title's reads, no other: what the binds make ready for a
/// dispatch is what the title's program uses.
#[test]
#[ignore = "needs the title's shaders: SUSPECT_TEST_SHADER_CATALOG names a created-shaders.bin"]
fn the_program_reads_the_views_the_title_s_reads() {
    use std::collections::BTreeSet;
    use suspect_shader::{Container, FourCC};

    let mut read = BTreeSet::new();
    for (table, name) in [(0u8, "t0Base"), (1, "t1Base")] {
        // One entry by its byte, 32 to an entry; two to four at once by theirs in the list, 4 to an entry.
        for (call, entry, count) in [
            (format!("table_word_at({name}, "), 32, 1),
            (format!("t_tables.Load2({name} + "), 4, 2),
            (format!("t_tables.Load3({name} + "), 4, 3),
            (format!("t_tables.Load4({name} + "), 4, 4),
        ] {
            for site in SOURCE.split(call.as_str()).skip(1) {
                let byte: u32 = site.split_once("u)").unwrap().0.parse().unwrap();
                assert_eq!(byte % entry, 0);
                read.extend((0..count).map(|k| (table, byte / entry + k)));
            }
        }
    }
    let container = title_container();
    let container = Container::parse(&container).unwrap();
    let programs = suspect_shader::native_programs(container.part(FourCC::DXIL).unwrap().data).unwrap();
    let used: BTreeSet<(u8, u32)> = programs
        .iter()
        .flat_map(|p| &p.used)
        .filter(|u| u.root == RootType::Table)
        .map(|u| (u.slot, u.table_offset_dwords / 8))
        .collect();
    assert_eq!(read, used);
    assert_eq!(used.len(), 38);
}

/// The driver of the computer's own card makes a pipeline of both variants.
#[test]
#[ignore = "requires a card with waves of 32 lanes"]
fn the_card_s_driver_takes_both_variants() {
    let device = run::device(true);
    for (file, (size, _)) in made().iter().zip(CODE) {
        let file = file.as_ref().unwrap();
        run::pipeline(&device, &file.bytes, 8, &[SLOT_TABLES, SLOT_SHIFTS], &interface().static_samplers)
            .unwrap_or_else(|e| panic!("the variant of {size} slots: {e}"));
    }
}
