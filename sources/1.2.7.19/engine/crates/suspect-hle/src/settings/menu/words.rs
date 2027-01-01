//! What the menu says. Suspect's own texts are in its own catalog, in English and Spanish. The engine's rows say
//! in English what the engine's table says; in Spanish, what that catalog has for them; and in the engine's other
//! languages, the engine's own translation where it has one.

use suspect_core::i18n::{self, own};
use suspect_gpu::overlay::suspect::theme::{self, Rgb};
use suspect_ingame_ui::SettingId;
use suspect_settings_core::own::{OWN, OwnDef};
use suspect_settings_core::registry::{Kind, RAW_BLOCK_REGISTRY};

use super::rows::{self, Notice, Press, Row};
use super::saved;

/// A text of Suspect's catalog.
pub(super) fn t(key: &'static str) -> &'static str {
    own::text(key)
}

/// One with figures or names in it.
pub(super) fn say(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    own::format(key, args)
}

/// What a note under the actions tells of: what went wrong, what waits for the player and, of the rest, what was done.
const WRONG: [&str; 13] = [
    "menu.note.not_saved", "menu.note.preset_not_saved", "menu.note.controls_failed", "menu.note.bind_failed", "menu.note.clear_failed",
    "menu.note.refused", "menu.note.code_wrong", "compare.failed", "compare.not_saved", "compare.not_taken", "compare.refused", "compare.not_back",
    "bench.not_written",
];
const WAITS: [&str; 16] = [
    "menu.note.waiting", "menu.note.staged", "menu.note.set_next", "menu.note.control_next", "menu.note.code_staged", "menu.note.code_partly",
    "menu.note.bound_shared", "menu.note.fixed_by_launcher", "menu.note.key_taken", "menu.note.mnk_off", "menu.note.no_stable",
    "menu.note.code_not_copied", "compare.step_before", "compare.step_after", "compare.only_left_out", "compare.shaders",
];
const DONE: [&str; 23] = [
    "menu.note.set", "menu.note.applied", "menu.note.undone", "menu.note.discarded", "menu.note.kept", "menu.note.reverted", "menu.note.cancelled",
    "menu.note.already_default", "menu.note.stable_same", "menu.note.bound", "menu.note.cleared", "menu.note.control_set", "menu.note.controls_default",
    "menu.note.controls_reset", "menu.note.preset_saved", "menu.note.code_copied", "menu.note.code_copied_file", "menu.note.code_same",
    "menu.note.bundle_asked", "menu.note.toast_shown", "compare.saved", "compare.saved_no_key", "bench.written",
];

/// Whether `text` is `template` with words in the place of its arguments.
fn is_said(text: &str, template: &str) -> bool {
    // (After the first, each piece starts with its argument's number.)
    let mut pieces = template.split('{').enumerate().map(|(i, piece)| if i == 0 { piece } else { piece.split_once('}').map_or(piece, |(_, after)| after) });
    let Some(mut rest) = pieces.next().and_then(|first| text.strip_prefix(first)) else { return false };
    let mut pieces = pieces.peekable();
    if pieces.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(piece) = pieces.next() {
        if pieces.peek().is_none() {
            return rest.ends_with(piece);
        }
        let Some((_, after)) = rest.split_once(piece) else { return false };
        rest = after;
    }
    true
}

/// The colour of a note: only what went wrong has the error's, and only what waits or could not be done the warning's.
pub(super) fn note_colour(note: &str) -> Rgb {
    let one_of = |keys: &[&'static str]| keys.iter().any(|key| is_said(note, t(key)));
    if one_of(&WRONG) {
        theme::ERROR
    } else if !one_of(&WAITS) && one_of(&DONE) {
        theme::TEXT
    } else {
        theme::WARN
    }
}

/// The engine's rows whose English is Suspect's too: the table says nothing, speaks of its first menu or of a
/// file the settings are no longer kept in, or leaves out what the option needs.
const REWORDED: [SettingId; 8] = [
    SettingId::DlssNr,
    SettingId::FgCamera,
    SettingId::ReduceMotion,
    SettingId::PadChord,
    SettingId::LookSensitivity,
    SettingId::InvertY,
    SettingId::WheelInvert,
    SettingId::ControlPreset,
];

/// The names the engine's catalogs may have a row's texts under.
fn engine_names(id: SettingId) -> impl Iterator<Item = &'static str> {
    let other = match id {
        SettingId::FrameGen => Some("frame_generation"),
        SettingId::Reflex => Some("reflex"),
        SettingId::WindowMode => Some("display_mode"),
        SettingId::SoftShadows => Some("shadow_soft_shadows"),
        SettingId::TreeTessellation => Some("tree_tessellation_enabled"),
        // Its key is the file's `profile`, which the catalogs have another text for.
        SettingId::GraphicsPreset => return [None, None].into_iter().flatten(),
        _ => id.canon().map(|canon| canon.key),
    };
    [other, id.game_key()].into_iter().flatten()
}

fn engine_translation(id: SettingId, part: &str) -> Option<&'static str> {
    engine_names(id).find_map(|name| {
        i18n::translated(&format!("setting.{name}.{part}")).or_else(|| i18n::translated(&format!("look.start.{name}.{part}")))
    })
}

fn row_text(id: SettingId, part: &str) -> Option<&'static str> {
    own::lookup(&format!("row.{id:?}.{part}").to_ascii_lowercase())
}

/// `part` of an engine's row where it is not the engine's English.
fn engine_text(id: SettingId, part: &str) -> Option<&'static str> {
    match i18n::language() {
        "en" if !REWORDED.contains(&id) => None,
        "en" => row_text(id, part),
        "es" if !id.is_raw() => row_text(id, part),
        _ => engine_translation(id, part).or_else(|| REWORDED.contains(&id).then(|| row_text(id, part)).flatten()),
    }
}

fn own_text(def: &OwnDef, part: &str, english: &'static str) -> &'static str {
    if i18n::language() != "es" {
        return english;
    }
    own::lookup(&format!("own.{}.{part}", def.key)).unwrap_or(english)
}

pub(super) fn label(row: Row) -> &'static str {
    match row {
        Row::Engine(id) => engine_text(id, "label").unwrap_or(id.spec().label),
        Row::Own(i) => own_text(&OWN[i], "label", OWN[i].label),
        Row::Notice(notice) => t(notice_keys(notice)[0]),
        Row::Press(press) => t(press_keys(press)[0]),
        Row::Bind(i) => bind_text(i, "label"),
        Row::Medal(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => "",
    }
}

pub(super) fn about(row: Row) -> String {
    match row {
        Row::Engine(SettingId::StreamlineFg) if crate::settings::vi_limits().is_some() =>
            "Select a generator, apply your changes and relaunch VI. Lemon supports 2x through 6x in SDR. FSR supports 2x.".to_owned(),
        Row::Engine(SettingId::FrameGen) if crate::settings::vi_limits().is_some() =>
            "F2 toggles frame generation. To switch generators, use Frame generation in the VI launcher.".to_owned(),
        Row::Engine(id) if id.is_raw() => raw_about(id),
        Row::Engine(id) => engine_text(id, "about").map_or_else(|| id.spec().blurb.join(" ").trim().to_owned(), str::to_owned),
        Row::Own(i) => own_text(&OWN[i], "about", OWN[i].about).to_owned(),
        Row::Notice(notice) => t(notice_keys(notice)[1]).to_owned(),
        Row::Press(press) => t(press_keys(press)[1]).to_owned(),
        Row::Bind(i) => bind_text(i, "about").to_owned(),
        Row::Medal(_) | Row::Tune(_) | Row::Bench(_) | Row::Mod(_) => String::new(),
    }
}

/// The name of the option the settings file has under `key`, for what is said outside the menu.
pub(crate) fn option_name(key: &str) -> Option<&'static str> {
    rows::options().chain(rows::unlisted()).find(|&row| saved::place(row).is_some_and(|(_, of)| of == key)).map(label)
}

/// What a field of the game's settings block is, and where it is in it.
fn raw_about(id: SettingId) -> String {
    let Some(raw) = id.canon().and_then(|canon| RAW_BLOCK_REGISTRY.iter().find(|raw| raw.key == canon.key)) else {
        return id.spec().blurb.join(" ");
    };
    let field = say("menu.raw_field", &[&format_args!("{:#x}", raw.offset)]);
    match i18n::lookup(&format!("setting.{}.about", raw.key)) {
        Some(about) => format!("{about} {field}"),
        None => field,
    }
}

fn notice_keys(notice: Notice) -> [&'static str; 2] {
    match notice {
        Notice::Toasts => ["notice.toasts.label", "notice.toasts.about"],
        Notice::Progress => ["notice.progress.label", "notice.progress.about"],
        Notice::Sound => ["notice.sound.label", "notice.sound.about"],
        Notice::Volume => ["notice.volume.label", "notice.volume.about"],
        Notice::Position => ["notice.position.label", "notice.position.about"],
        Notice::HideSecrets => ["notice.hide_secrets.label", "notice.hide_secrets.about"],
        Notice::Filter => ["notice.filter.label", "notice.filter.about"],
    }
}

fn press_keys(press: Press) -> [&'static str; 2] {
    match press {
        Press::SavePreset => ["press.save_preset.label", "press.save_preset.about"],
        Press::ShareCopy => ["press.share_copy.label", "press.share_copy.about"],
        Press::SharePaste => ["press.share_paste.label", "press.share_paste.about"],
        Press::Bundle => ["press.bundle.label", "press.bundle.about"],
        Press::ExitGame => ["press.exit_game.label", "press.exit_game.about"],
        Press::TestToast => ["press.test_toast.label", "press.test_toast.about"],
        Press::ResetKeys => ["menu.control.reset", "menu.control.reset.about"],
        Press::Culprit => ["press.culprit.label", "press.culprit.about"],
    }
}

fn bind_text(i: usize, part: &str) -> &'static str {
    let key = crate::modules::gameinput::mouse::rebind::binds().get(i).copied().unwrap_or_default();
    own::lookup(&format!("key.{key}.{part}")).unwrap_or(key)
}

/// The words an option of `[suspect]` takes, in the table's order.
pub(super) fn own_words(def: &OwnDef) -> Vec<&'static str> {
    match def.kind {
        Kind::Enum(choices) => choices.iter().map(|choice| choice.text).collect(),
        _ => vec!["off", "on"],
    }
}

pub(super) fn capital(text: &str) -> String {
    let mut rest = text.chars();
    rest.next().map(|first| first.to_uppercase().chain(rest).collect()).unwrap_or_default()
}

/// One of the engine's choices as the player reads it.
pub(super) fn engine_choice(id: SettingId, text: &'static str) -> String {
    if id == SettingId::Language
        && let Some(name) = i18n::language_name(text)
    {
        return name.to_owned();
    }
    let text = if text.is_empty() { "Default" } else { text };
    match i18n::language() {
        "en" => capital(text),
        "es" => capital(own::known("menu.choice", text)),
        _ => capital(i18n::translated(&format!("menu.choice.{}", own::slug(text))).unwrap_or(text)),
    }
}

/// One of Suspect's words as the player reads it.
pub(super) fn own_choice(def: &OwnDef, word: &str) -> String {
    let text = own::lookup(&format!("menu.choice.{}.{}", def.key, own::slug(word))).unwrap_or_else(|| own::known("menu.choice", word));
    capital(text)
}

/// A reason of the engine's, in the menu's language.
pub(super) fn reason(text: &str) -> String {
    own::known("truth", text).to_owned()
}

/// The names of keys, or that there is none.
pub(super) fn keys(vks: &[u8]) -> String {
    use crate::modules::gameinput::mouse::rebind;
    if vks.is_empty() {
        return t("menu.choice.unbound").to_owned();
    }
    vks.iter().map(|&vk| rebind::name(vk)).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::super::rows::left_out;
    use super::*;
    use crate::modules::gameinput::mouse::rebind;

    /// The texts in Spanish, without changing the process's language: the catalogs are the same ones.
    fn catalog(tag: &str) -> std::collections::BTreeMap<String, String> {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../locales/suspect/{tag}.json"));
        let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        text.lines()
            .filter_map(|line| {
                let (key, value) = line.trim().trim_end_matches(',').split_once("\": \"")?;
                Some((key.trim_start_matches('"').to_owned(), value.trim_end_matches('"').replace("\\\"", "\"")))
            })
            .collect()
    }

    fn named(id: SettingId, part: &str) -> String {
        format!("row.{id:?}.{part}").to_ascii_lowercase()
    }

    #[test]
    fn every_row_of_the_engine_has_its_spanish_and_the_english_is_the_tables() {
        let (en, es) = (catalog("en"), catalog("es"));
        for id in SettingId::ALL.into_iter().filter(|&id| !left_out(id) && !id.is_raw()) {
            for part in ["label", "about"] {
                let key = named(id, part);
                let (Some(english), Some(spanish)) = (en.get(&key), es.get(&key)) else { panic!("no {key}") };
                assert!(!spanish.is_empty(), "{key}");
                if !REWORDED.contains(&id) {
                    let table = if part == "label" { id.spec().label.to_owned() } else { id.spec().blurb.join(" ") };
                    assert_eq!(english, &table, "{key}: the table changed, look at its Spanish");
                }
            }
        }
        for id in SettingId::ALL.into_iter().filter(|id| id.is_raw()) {
            let key = id.canon().unwrap().key;
            assert!(i18n::lookup(&format!("setting.{key}.label")).is_some(), "{key}");
            assert!(raw_about(id).contains("0x"), "{key}");
        }
    }

    #[test]
    fn every_option_of_the_suspect_section_has_its_spanish_and_the_english_is_the_tables() {
        let (en, es) = (catalog("en"), catalog("es"));
        // Said of an option or not, its Spanish is the same.
        let plain = |text: &str| text.replace(" (game version 1.0.2.1)", "");
        for def in OWN {
            for (part, table) in [("label", def.label), ("about", def.about)] {
                let key = format!("own.{}.{part}", def.key);
                assert_eq!(en.get(&key).map(|text| plain(text)), Some(plain(table)), "{key}: the table changed, look at its Spanish");
                assert!(es.get(&key).is_some_and(|text| !text.is_empty()), "{key}");
            }
        }
    }

    #[test]
    fn every_choice_is_a_figure_a_name_or_has_its_spanish() {
        let es = catalog("es");
        const NAMES: &[&str] = &[
            "DLSS RR", "DittoSR", "Streamline (Skodar)", "DLSS NGX", "MVFG", "Steam", "L3 + R3", "NVIDIA NIS", "FidelityFX CAS", "FidelityFX RCAS", "RenoDRT", "RenoDX", "PsychoV",
            "ACES", "DICE", "Reinhard", "FP8", "FP16", "PS5 Pro", "Series X", "Series S", "oklab", "ictcp", "dtucs",
        ];
        let known = |scope: &str, text: &str| {
            let figure = text.trim_start_matches(['+', '-']).starts_with(|c: char| c.is_ascii_digit());
            let short = text.len() <= 2 || matches!(text, "Alt" | "Ctrl" | "Mouse2");
            let key = own::slug(text);
            figure || short || NAMES.contains(&text) || es.contains_key(&format!("menu.choice.{scope}.{key}")) || es.contains_key(&format!("menu.choice.{key}"))
        };
        let mut missing: Vec<String> = Vec::new();
        for id in SettingId::ALL.into_iter().filter(|&id| !left_out(id) && id != SettingId::Language) {
            missing.extend(id.spec().options.iter().filter(|text| !text.is_empty() && !known("", text)).map(|text| format!("{id:?}: {text}")));
        }
        for def in OWN {
            missing.extend(own_words(def).into_iter().filter(|word| !known(def.key, word)).map(|word| format!("{}: {word}", def.key)));
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// A longer one ends in dots, and its end is what the player gets instead.
    #[test]
    fn every_reason_has_room_under_the_rows() {
        use super::super::view::{REASON_LINES, WIDE, lines};
        for tag in ["en", "es"] {
            let of_a_reason = |key: &str| ["menu.why.", "menu.lock.", "running.why.", "running.nr_look_", "truth."].iter().any(|part| key.starts_with(part));
            let cut: Vec<_> = catalog(tag).into_iter().filter(|(key, text)| of_a_reason(key) && lines(text, WIDE, 13.0) > REASON_LINES).collect();
            assert!(cut.is_empty(), "{tag}: {cut:?}");
        }
    }

    #[test]
    fn a_note_has_the_colour_of_what_it_tells() {
        for (keys, colour) in [(&WRONG[..], theme::ERROR), (&WAITS[..], theme::WARN), (&DONE[..], theme::TEXT)] {
            for key in keys {
                assert!(own::lookup(key).is_some(), "{key}");
                assert_eq!(note_colour(&own::format(key, &[&"Sharpness", &"0.6", &"bindings.ini"])), colour, "{key}");
            }
        }
        assert!(is_said("Upscaler: DLSS.", "{0}: {1}.") && !is_said("Upscaler: DLSS", "{0}: {1}.") && !is_said("Kept.", "Kept. {0}"));
        assert_eq!(note_colour("Something else."), theme::WARN);
    }

    #[test]
    fn every_other_row_and_page_has_its_texts() {
        for i in 0..rebind::binds().len() {
            for part in ["label", "about"] {
                let key = format!("key.{}.{part}", rebind::binds()[i]);
                assert!(own::lookup(&key).is_some(), "{key}");
            }
        }
        for row in Press::ALL.map(Row::Press).into_iter().chain((0..7).map(|i| {
            use Notice::{Filter, HideSecrets, Position, Progress, Sound, Toasts, Volume};
            Row::Notice([Toasts, Progress, Sound, Volume, Position, HideSecrets, Filter][i])
        })) {
            assert!(!label(row).contains('.') && !about(row).is_empty() && about(row).contains(' '), "{row:?}: {} {}", label(row), about(row));
        }
        for page in &rows::PAGES {
            assert!(own::lookup(page.name).is_some() && own::lookup(page.about).is_some(), "{:?}", page.page);
            for row in rows::on_page(page.page, true, 0) {
                assert!(rows::group_of(row).is_none_or(|key| own::lookup(key).is_some()), "{row:?}");
            }
        }
    }
}
