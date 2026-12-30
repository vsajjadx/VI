use super::tool::{CODES, on_disk};
use super::*;
use crate::pipeline::NvidiaArch;
use crate::presets::{PICTURE_MODES, Preset, apply_picture_mode, apply_preset};

fn card(gpu_vendor: GpuVendor, nvidia_arch: NvidiaArch) -> SystemCaps {
    SystemCaps {
        gpu_vendor,
        nvidia_arch,
        hags_enabled: true,
        has_streamline_dll: true,
        has_dlssg_dll: true,
        has_xess_fg_dll: true,
        ..SystemCaps::default()
    }
}

fn rtx(arch: NvidiaArch) -> SystemCaps {
    card(GpuVendor::Nvidia, arch)
}

/// Every kind of card, a card that is not known (taken for the newest) last.
fn cards() -> Vec<SystemCaps> {
    use NvidiaArch::{Ada40, Ampere30, Blackwell50, Older, Turing20};
    let mut all: Vec<_> = [Older, Turing20, Ampere30, Ada40, Blackwell50].map(rtx).to_vec();
    all.extend([GpuVendor::Amd, GpuVendor::Intel, GpuVendor::Other].map(|vendor| card(vendor, NvidiaArch::None)));
    all.push(crate::pipeline::normalize_caps(&Default::default()));
    all
}

fn best() -> SystemCaps {
    rtx(NvidiaArch::Blackwell50)
}

fn row_of(name: &str) -> &'static Row {
    ROWS.iter().find(|row| row.name() == name).unwrap_or_else(|| panic!("no row {name}"))
}

fn doc_with(words: &[(&str, &str)]) -> UnifiedDoc {
    let mut doc = UnifiedDoc::new();
    set(&mut doc, words);
    doc
}

fn set(doc: &mut UnifiedDoc, words: &[(&str, &str)]) {
    for (name, word) in words {
        assert!(write(doc, row_of(name), word), "{name} does not take {word}");
    }
}

fn say(doc: &UnifiedDoc, name: &str) -> Option<&'static str> {
    word_in(doc, row_of(name))
}

fn from_start(name: &str) -> UnifiedDoc {
    let mut doc = UnifiedDoc::new();
    if let Some((_, preset)) = BUILTIN_PRESETS.iter().flat_map(Preset::named_sizes).find(|(of, _)| of == name) {
        apply_preset(&mut doc, preset);
    } else if name != "defaults" {
        assert!(apply_picture_mode(&mut doc, name), "{name}");
    }
    doc
}

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
}

/// What a code of `words` says: the picture, and the other parts where anything of theirs is not at its base.
fn carried(words: &[Option<&'static str>]) -> Vec<(u32, Option<&'static str>)> {
    let has = |part: Part| part == Part::Look || ROWS.iter().zip(words).any(|(row, word)| row.part == part && *word != Some(row.base));
    ROWS.iter().zip(words).filter(|(row, _)| has(row.part)).map(|(row, word)| (row.id, *word)).collect()
}

fn read_back(code: &str) -> Vec<(u32, Option<&'static str>)> {
    let read = read(code).unwrap_or_else(|bad| panic!("{code}: {bad:?}"));
    assert_eq!(read.unknown, 0, "{code}");
    read.words().iter().map(|(row, word)| (row.id, *word)).collect()
}

/// The description's own example, whatever the table: the bits, the letters and the check.
#[test]
fn the_format_is_as_described() {
    assert_eq!(check([1, 0, 31, 26, 26].into_iter()), 311);
    assert_eq!(seal(1, &pack(0, [(1, 0), (3, 0), (4, 0), (9, 0)].into_iter())), "VS10ZTT9Q");
    for (n, k, text) in [(0, 0, "1"), (1, 0, "010"), (6, 0, "00111"), (0, 1, "10"), (1, 1, "11"), (4, 1, "0110")] {
        let mut bits = Vec::new();
        put_number(&mut bits, n, k);
        let said: String = bits.iter().map(|bit| if *bit { '1' } else { '0' }).collect();
        assert_eq!(said, text, "{n} of order {k}");
        assert_eq!(number(&bits, &mut 0, k), Some(n));
    }
    let mut bits = Vec::new();
    put_number(&mut bits, KEEP, 0);
    assert_eq!((number(&bits, &mut 0, 0), bits.len()), (Some(KEEP), 33));
}

#[test]
fn the_codes_of_the_file_say_what_it_says() {
    let (mut read_ones, mut refused) = (0, 0);
    let file = on_disk(CODES);
    for line in file.lines().filter(|line| !line.starts_with('#')) {
        let [code, what, changes, unknown] = line.split(" | ").collect::<Vec<_>>()[..] else { panic!("{line}") };
        let changes: Vec<(&str, &str)> = changes.split(", ").filter_map(|change| change.split_once('=')).collect();
        let bad = match what {
            "newer" => Some(Bad::Newer),
            "wrong" => Some(Bad::Wrong),
            _ => None,
        };
        if bad.is_some() {
            refused += 1;
            assert_eq!(read(code).err(), bad, "{line}");
            continue;
        }
        read_ones += 1;
        let said = read(code).unwrap_or_else(|bad| panic!("{line}: {bad:?}"));
        assert_eq!(said.unknown.to_string(), unknown, "{line}");
        if what == "no look" {
            assert!(said.words().is_empty(), "{line}");
            continue;
        }
        let mut doc = from_start(what);
        for &(name, word) in &changes {
            let row = row_of(name);
            match word {
                "?" => doc.set(row.section, row.key, "90%"),
                word => assert!(write(&mut doc, row, word), "{line}"),
            }
        }
        let words = words_in(&V1, &doc);
        let expected = carried(&words);
        assert_eq!(said.words().iter().map(|(row, word)| (row.id, *word)).collect::<Vec<_>>(), expected, "{line}");
        if unknown == "0" {
            let made = make(&doc);
            assert_eq!(made.code, code, "{line}");
            assert_eq!(made.left.len(), changes.iter().filter(|(_, word)| *word == "?").count(), "{line}");
        }
    }
    assert!(read_ones > 20 && refused == 5, "{read_ones} read, {refused} refused");
}

#[test]
fn every_word_of_every_option_comes_back_from_every_start() {
    for start in STARTS {
        for (at, row) in ROWS.iter().enumerate() {
            for word in row.words {
                let mut words = start_words(&V1, start);
                words[at] = Some(word);
                assert_eq!(read_back(&encode(&V1, &words)), carried(&words), "{} with {} = {word}", start.0, row.name());
            }
            let mut words = start_words(&V1, start);
            words[at] = None;
            assert_eq!(read_back(&encode(&V1, &words)), carried(&words), "{} with {} by hand", start.0, row.name());
        }
    }
}

#[test]
fn any_settings_come_back_and_a_player_with_ten_changes_has_a_short_code() {
    let mut dice = Dice(0x2100_2026);
    for _ in 0..3000 {
        let mut words = start_words(&V1, &STARTS[dice.next(STARTS.len())]);
        for _ in 0..dice.next(60) {
            let at = dice.next(ROWS.len());
            words[at] = (dice.next(40) > 0).then(|| ROWS[at].words[dice.next(ROWS[at].words.len())]);
        }
        assert_eq!(read_back(&encode(&V1, &words)), carried(&words));
    }
    let longest: Vec<_> = ROWS.iter().map(|row| row.words.iter().rfind(|word| **word != row.base).copied()).collect();
    assert!(encode(&V1, &longest).len() < 130, "{}", encode(&V1, &longest));
    let by_hand = vec![None; ROWS.len()];
    let all = encode(&V1, &by_hand);
    assert_eq!((read_back(&all), all.len() <= MOST_CODE), (carried(&by_hand), true), "{}", all.len());
}

#[test]
fn every_word_is_one_the_option_takes_and_no_start_changes_the_hud_or_the_monitor() {
    for row in ROWS {
        assert!(row.words.contains(&row.base) && row.words.len() > 1, "{}", row.name());
        for word in row.words {
            let mut doc = UnifiedDoc::new();
            // A picture mode is a set, not a value: only its name would not hold.
            if row.is(own::SECTION, own::PICTURE_MODE) {
                doc = from_start(if *word == "custom" { "defaults" } else { word });
            } else {
                assert!(write(&mut doc, row, word), "{} does not take {word}", row.name());
            }
            assert_eq!(word_in(&doc, row), Some(*word), "{}", row.name());
        }
    }
    for (name, words) in STARTS {
        for (id, _) in *words {
            assert!(ROWS.iter().any(|row| row.id == *id && row.part == Part::Look), "{name} sets {id}");
        }
    }
}

#[test]
fn a_slip_in_a_code_is_never_taken_for_another() {
    let codes = [make(&UnifiedDoc::new()).code, make(&from_start("ps5_pro")).code, {
        let mut doc = from_start("high_end_pc");
        set(&mut doc, &[("graphics.sharpening", "0.3"), ("suspect.crowd_density", "75%"), ("raw_block.tree_quality", "low")]);
        make(&doc).code
    }];
    for code in &codes {
        let letters: Vec<char> = code.chars().collect();
        for at in 3..letters.len() {
            for other in ALPHABET.iter().map(|c| char::from(*c)).filter(|c| *c != letters[at]) {
                let mut wrong = letters.clone();
                wrong[at] = other;
                assert_eq!(read(&wrong.iter().collect::<String>()).err(), Some(Bad::Wrong), "{code}, {at}: {other}");
            }
            if at + 1 < letters.len() && letters[at] != letters[at + 1] {
                let mut wrong = letters.clone();
                wrong.swap(at, at + 1);
                assert_eq!(read(&wrong.iter().collect::<String>()).err(), Some(Bad::Wrong), "{code}, {at} and the next");
            }
        }
        for len in 0..code.len() {
            assert!(read(&code[..len]).is_err(), "{}", &code[..len]);
        }
    }
}

/// Whatever a right code says: a check whose own first character went on with it would say yes to a 0 after it, or to
/// the code without its last character.
#[test]
fn a_code_with_one_character_more_or_less_is_no_code() {
    let file = on_disk(CODES);
    let mut codes: Vec<String> = file.lines().filter_map(|line| line.split(" | ").next()).filter(|code| values(code).is_some()).map(str::to_owned).collect();
    assert!(codes.len() > 20, "{}", codes.len());
    let mut dice = Dice(0x5EA1);
    codes.extend((0..4000u32).map(|n| {
        let bits: Vec<bool> = (0..5 * (1 + dice.next(40))).map(|_| dice.next(2) == 1).collect();
        seal((n % 10) as u8, &bits)
    }));
    for code in &codes {
        assert!(values(code).is_some(), "{code}");
        assert!(values(&code[..code.len() - 1]).is_none(), "{code} without its last character");
        for more in ALPHABET.iter().map(|c| char::from(*c).to_string()).chain(["O", "o", "00", "OO"].map(str::to_owned)) {
            assert!(values(&format!("{code}{more}")).is_none(), "{code} and {more}");
        }
    }
}

#[test]
fn nothing_somebody_makes_up_breaks_it_or_brings_a_word_of_his_own() {
    let mut dice = Dice(7);
    let mut accepted = 0;
    for round in 0..60_000 {
        let bits: Vec<bool> = (0..5 * (1 + dice.next(if round % 100 == 0 { 990 } else { 30 }))).map(|_| dice.next(2) == 1).collect();
        if let Ok(code) = read(&seal(FORMAT, &bits)) {
            accepted += 1;
            for (row, word) in code.words() {
                assert!(word.is_none_or(|word| row.words.contains(&word)));
            }
        }
    }
    assert!(accepted > 1000, "{accepted}");
    let huge = pack(0, [(200_000, KEEP), (400_000, KEEP)].into_iter());
    assert_eq!(read(&seal(FORMAT, &huge)).map(|code| code.unknown).ok(), Some(2));
    assert_eq!(read(&"VS1".repeat(400_000)).err(), Some(Bad::None), "longer than any code");
    assert_eq!(read(&"VS103Z ".repeat(200_000)).map(|code| code.words().is_empty()).ok(), Some(false));
    for text in ["", "VS1", "VS", "VS103", "hello", "https://example.com/VSCODE", "ñVS¡", "\u{202e}VS1\u{0}"] {
        assert_eq!(read(text).err(), Some(Bad::None), "{text:?}");
    }
    let far = format!("{}VS103Z", " ".repeat(MOST_TEXT));
    assert_eq!(read(&far).err(), Some(Bad::None));
}

#[test]
fn a_code_is_found_however_it_was_copied() {
    let code = make(&doc_with(&[("graphics.upscaler_mode", "balanced"), ("graphics.fg_multiplier", "2x"), ("graphics.motion_blur", "off")])).code;
    let same = read_back(&code);
    let (lower, body) = (code.to_ascii_lowercase(), &code[3..]);
    let groups: Vec<String> = code.as_bytes().chunks(4).map(|part| String::from_utf8_lossy(part).into_owned()).collect();
    let mut texts: Vec<String> = [
        "{}", " {}\r\n", "||{}||", "**{}**", "_{}_", "~~{}~~", "`{}`", "```\n{}\n```", "\"{}\"", "«{}»", "({})", "[{}]", "<{}>", "{}.", "{},",
        "My settings: {}", "code={}", "Prueba {} y dime", "VS2022 and {}", "**VS2022** {} VSCODE", "{} VS10000", "\u{feff}{}", "¡{}!", "设置：{}。",
    ]
    .iter()
    .map(|text| text.replace("{}", &code))
    .collect();
    texts.extend([
        lower,
        groups.join(" "),
        groups.join("-"),
        groups.join("\n"),
        groups.join("\u{200b}"),
        format!("Vs{}", &code[2..]),
        format!("vsl{}", body.replace('0', "o").replace('1', "I")),
        format!("VSi{}", body.replace('0', "O").replace('1', "l")),
    ]);
    for text in texts {
        let read = read(&text).unwrap_or_else(|bad| panic!("{text:?}: {bad:?}"));
        assert_eq!(read.words().iter().map(|(row, word)| (row.id, *word)).collect::<Vec<_>>(), same, "{text:?}");
    }
    assert_eq!(read(&format!("x{code}")).err(), Some(Bad::None), "a word that does not begin with it");
}

/// Nothing of the sender's PC is in a code, and none of the receiver's is touched.
#[test]
fn what_is_personal_neither_goes_nor_changes() {
    const MINE: &str = "[display]\nmonitor = \"secondary\"\nresolution = \"2560x1440\"\nframe_rate = 60\nhdr = true\n\n[graphics]\nstream_budget = 3600\n\
        low_memory = \"on\"\nvram_limit = \"85\"\ndlss_nr = true\nmfg_unlocker = \"off\"\n\n[controls]\npreset = \"vodka\"\nkbm_enabled = false\n\n\
        [controls.bindings]\njump = \"Space\"\n\n[addons]\nextra_ids = \"C:/mods/mine\"\n\n[overrides]\nSUSPECT_TEST = \"C:/Users/somebody\"\n\n\
        [suspect]\nmenu_key = \"F8\"\ndiscord_presence = \"off\"\n\n[mine]\nnote = \"hello\"\n";
    let changes = [("graphics.upscaler_mode", "balanced"), ("suspect.crowd_density", "50%"), ("graphics.game.hud_scale", "75%"), ("suspect.monitor", "compact")];
    let mut mine = UnifiedDoc::parse(MINE);
    migrate_in_place(&mut mine);
    let bare = mine.clone();
    set(&mut mine, &changes);
    let code = make(&mine).code;
    assert_eq!(code, make(&doc_with(&changes)).code);

    for caps in cards() {
        let mut doc = bare.clone();
        read(&code).unwrap().put(&mut doc, &caps);
        assert_eq!(say(&doc, "suspect.crowd_density"), Some("50%"));
        for (path, key, value) in bare.entries() {
            let section = path.join(".");
            assert!(shared(&section, key).is_some() || doc.get(&section, key) == Some(value), "{section}.{key}");
        }
        for (path, key, _) in doc.entries() {
            let section = path.join(".");
            assert!(shared(&section, key).is_some() || bare.get(&section, key).is_some() || section == "meta", "{section}.{key} is new");
        }
    }
}

#[test]
fn a_graphics_code_leaves_the_hud_and_the_monitor_as_they_are() {
    let own = [("graphics.game.hud_scale", "125%"), ("suspect.monitor", "advanced"), ("graphics.ui_half", "off")];
    let mut doc = doc_with(&own);
    let code = read(&make(&doc_with(&[("graphics.motion_blur", "off")])).code).unwrap();
    assert!(code.put(&mut doc, &best()).is_empty());
    assert_eq!(say(&doc, "graphics.motion_blur"), Some("off"));
    for (name, word) in own {
        assert_eq!(say(&doc, name), Some(word));
    }
    // One that carries the monitor says all of it, and still nothing of the HUD.
    let code = read(&make(&doc_with(&[("suspect.monitor_scale", "150%")])).code).unwrap();
    code.put(&mut doc, &best());
    assert_eq!((say(&doc, "suspect.monitor"), say(&doc, "suspect.monitor_scale")), (Some("off"), Some("150%")));
    assert_eq!(say(&doc, "graphics.game.hud_scale"), Some("125%"));
}

/// The code of any settings, put twice on any card over any settings: the second time finds nothing to change, and an
/// option is as the code says unless it was held back, fitted to the card or linked to another.
#[test]
fn the_same_code_twice_changes_nothing_the_second_time() {
    const FITTED: [&str; 6] = ["upscaler", "ray_reconstruction", "rr_raw", "rt_ultra", "fg_backend", "picture_mode"];
    let mut dice = Dice(99);
    let any = |dice: &mut Dice| {
        let mut doc = from_start(STARTS[dice.next(STARTS.len())].0);
        for _ in 0..dice.next(30) {
            let row = &ROWS[dice.next(ROWS.len())];
            if row.key != own::PICTURE_MODE {
                write(&mut doc, row, row.words[dice.next(row.words.len())]);
            }
        }
        doc
    };
    for caps in cards() {
        for _ in 0..60 {
            let (sender, mut doc) = (any(&mut dice), any(&mut dice));
            let code = read(&make(&sender).code).unwrap();
            let kept = code.put(&mut doc, &caps);
            for (row, word) in code.words() {
                assert!(kept.contains(row) || FITTED.contains(&row.key) || word_in(&doc, row) == *word, "{} on {caps:?}", row.name());
            }
            let once = doc.clone();
            code.put(&mut doc, &caps);
            assert_eq!(doc.to_toml(), once.to_toml(), "{caps:?}");
            assert!(changed(&once, &doc).is_empty());
        }
    }
}

#[test]
fn a_code_fits_the_card_that_takes_it() {
    use NvidiaArch::{Ada40, Ampere30, Older};
    let sender = doc_with(&[
        ("graphics.fg_multiplier", "4x"),
        ("graphics.fg_backend", "dlss_streamline"),
        ("graphics.dlss_preset", "k"),
        ("graphics.rt_ultra", "max"),
        ("graphics.upscaler_mode", "perf"),
    ]);
    let code = read(&make(&sender).code).unwrap();
    let put = |receiver: &[(&str, &str)], caps: &SystemCaps| {
        let mut doc = doc_with(receiver);
        let kept: Vec<String> = code.put(&mut doc, caps).iter().map(|row| row.name()).collect();
        (doc, kept)
    };

    let (doc, kept) = put(&[], &best());
    assert!(kept.is_empty());
    assert_eq!(words_in(&V1, &doc), words_in(&V1, &sender));

    // Streamline's generator is not for an RTX 30: the engine's own choice instead, with the 4x left in the file.
    let ampere = rtx(Ampere30);
    let (doc, kept) = put(&[], &ampere);
    assert!(kept.is_empty(), "{kept:?}");
    assert_eq!((say(&doc, "graphics.fg_backend"), say(&doc, "graphics.fg_multiplier")), (Some("auto"), Some("4x")));
    let runs = resolve_pipeline(&PipelineIntent::from_unified(&doc), &ampere);
    assert!(!matches!(runs.frame_gen.status, FeatureStatus::Blocked { .. }), "{}", runs.format_boot_receipt());
    assert_eq!(say(&put(&[], &rtx(Ada40)).0, "graphics.fg_backend"), Some("dlss_streamline"));

    // Without DLSS it is FSR, or the XeSS the player has; and what needs the card stays the player's.
    for (caps, rays) in [(rtx(Older), false), (card(GpuVendor::Amd, NvidiaArch::None), true)] {
        let (doc, kept) = put(&[("graphics.upscaler", "off"), ("graphics.dlss_preset", "l")], &caps);
        assert_eq!((say(&doc, "graphics.upscaler"), say(&doc, "graphics.upscaler_mode")), (Some("fsr"), Some("perf")));
        assert_eq!(say(&doc, "graphics.dlss_preset"), Some("l"));
        assert_eq!(say(&doc, "graphics.rt_ultra"), Some(if rays { "max" } else { "off" }));
        assert_eq!(kept.contains(&"graphics.rt_ultra".to_owned()), !rays);
        assert!(kept.contains(&"graphics.dlss_preset".to_owned()));
        assert_eq!(say(&put(&[("graphics.upscaler", "xess")], &caps).0, "graphics.upscaler"), Some("xess"));
    }

    // Whoever has frame generation off sends it off.
    let off = make(&doc_with(&[("graphics.fg_backend", "off"), ("graphics.fg_multiplier", "4x")])).code;
    for caps in cards() {
        let mut doc = UnifiedDoc::new();
        read(&off).unwrap().put(&mut doc, &caps);
        assert_eq!(say(&doc, "graphics.fg_backend"), Some("off"), "{caps:?}");
    }
}

#[test]
fn options_that_go_together_are_left_as_the_menu_leaves_them() {
    let (upscaler, rr, raw, ultra) = ("graphics.upscaler", "graphics.ray_reconstruction", "graphics.rr_raw", "graphics.rt_ultra");
    for name in [upscaler, rr, raw, ultra] {
        if shared("graphics", name.trim_start_matches("graphics.")).is_none() {
            return;
        }
    }
    for caps in cards() {
        for a in row_of(upscaler).words {
            for (b, c) in [("on", "on"), ("on", "off"), ("off", "on"), ("off", "off")] {
                for d in row_of(ultra).words {
                    let code = make(&doc_with(&[(upscaler, a), (rr, b), (raw, c), (ultra, d)])).code;
                    let mut doc = UnifiedDoc::new();
                    read(&code).unwrap().put(&mut doc, &caps);
                    let what = format!("{a} {b} {c} {d} on {caps:?}");
                    let resolved = resolve_pipeline(&PipelineIntent::from_unified(&doc), &caps);
                    assert!(!matches!(resolved.ray_reconstruction.status, FeatureStatus::Blocked { .. }), "{what}");
                    if say(&doc, raw) == Some("on") {
                        assert_eq!(say(&doc, rr), Some("on"), "{what}");
                        assert_ne!(say(&doc, ultra), Some("off"), "{what}");
                    }
                    if caps.rtx() && (*a, b) == ("dlss", "on") {
                        assert_eq!((say(&doc, rr), say(&doc, raw)), (Some("on"), Some(c)), "{what}");
                    }
                }
            }
        }
    }
}

/// Both programs name what is chosen by looking at the file, so a preset's code has to end as that preset.
#[test]
fn the_code_of_a_preset_or_a_picture_mode_brings_its_name() {
    let profile = |doc: &UnifiedDoc| doc.get("meta", "profile").and_then(UnifiedValue::as_str).map(str::to_owned);
    for (size, preset) in BUILTIN_PRESETS.iter().flat_map(Preset::named_sizes) {
        let code = read(&make(&from_start(&size)).code).unwrap();
        let mut doc = UnifiedDoc::new();
        code.put(&mut doc, &best());
        let memory = preset.name == "low_spec_8gb";
        assert_eq!(detect_active_preset(&doc, &BUILTIN_PRESETS[..]) == preset.name, !memory, "{size}");
        if memory {
            // Its memory options are no code's business; with them it is that preset.
            doc = from_start(&preset.name);
            doc.set("graphics", "sharpening", "0.3");
            code.put(&mut doc, &best());
        }
        assert_eq!(detect_active_preset(&doc, &BUILTIN_PRESETS[..]), preset.name);
        assert_eq!(profile(&doc).as_deref(), Some(preset.name.as_str()));
        doc.set("graphics", "fg_multiplier", "4x");
        assert_eq!(detect_active_preset(&doc, &BUILTIN_PRESETS[..]), "Custom");
    }
    assert_eq!(detect_active_preset(&UnifiedDoc::new(), &BUILTIN_PRESETS[..]), "Custom", "the empty file is none");

    for mode in PICTURE_MODES {
        let code = read(&make(&from_start(mode.key)).code).unwrap();
        let resolution = mode.sets.iter().find(|(section, key, _)| (*section, *key) == ("display", "resolution")).map_or("match_monitor", |(.., word)| word);
        for screen in ["match_monitor", "2560x1440", "3840x2160"] {
            let mut doc = UnifiedDoc::new();
            if screen != "match_monitor" {
                doc.set("display", "resolution", screen);
            }
            code.put(&mut doc, &best());
            // One that asks for the monitor's size holds with the player's own.
            let named = [screen, "match_monitor"].contains(&resolution);
            assert_eq!(picture_mode_in(&doc), if named { mode.key } else { "custom" }, "{} at {screen}", mode.key);
            assert_eq!(doc.get(own::SECTION, own::PICTURE_MODE).is_some(), named, "a name that does not hold is not left");
            for (section, key, word) in mode.sets.iter().filter(|(section, ..)| *section != "display") {
                assert_eq!(word_in(&doc, shared(section, key).unwrap()), Some(*word), "{} {key}", mode.key);
            }
        }
    }
}

#[test]
fn a_file_of_an_older_version_is_read_as_the_engine_reads_it() {
    let old = UnifiedDoc::parse("[graphics]\nupscaler = \"dlss-rr\"\nframe_generation = \"3x\"\nreflex = \"boost\"\n\n[raw_block]\nmap_msaa = \"1\"\n");
    let new = doc_with(&[("graphics.ray_reconstruction", "on"), ("graphics.fg_multiplier", "3x"), ("graphics.latency_mode", "reflex_boost"), ("raw_block.map_msaa", "on")]);
    assert_eq!(make(&old).code, make(&new).code);
    assert!(changed(&old, &new).is_empty());
    let told = changed(&old, &UnifiedDoc::parse("[graphics.game]\nhud_scale = \"90%\"\n"));
    let scale = told.iter().find(|(row, ..)| row.key == "hud_scale").map(|(_, now, then)| (now.as_str(), then.as_str()));
    assert_eq!((told.len(), scale), (5, Some(("default", "90%"))));
}
