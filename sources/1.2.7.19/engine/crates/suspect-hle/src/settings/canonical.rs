use suspect_settings_core::registry::{Kind, RAW_BLOCK_REGISTRY, REGISTRY};
use suspect_settings_core::toml::{self as core, UnifiedDoc, migrate_in_place};

use super::unified_config::{UnifiedDocument, UnifiedValue, game_setting_location};

const GRAPHICS: &str = "graphics";
const GAME: &str = "graphics.game";

const FG_KEYS: [&str; 3] = ["frame_generator", "streamline", "xess_fg"];
const LATENCY_KEYS: [&str; 2] = ["reflex", "frame_warp"];

const GAME_ALIASES: &[(&str, &str, &str)] = &[
    ("upscaler_sharpening", "graphics", "sharpening"),
    ("shadow_soft_shadows", "graphics", "soft_shadows"),
];

#[derive(Clone, Debug, Default)]
pub(super) struct Canonical {
    base: UnifiedDoc,
    view: UnifiedDocument,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    FrameGen,
    Multiplier,
    Latency,
    Upscaler,
    Tessellation,
    Game(&'static str),
}

pub(super) fn load(text: &str) -> UnifiedDocument {
    let mut base = UnifiedDoc::parse(text);
    migrate_in_place(&mut base);
    let filled = with_registry_defaults(&base);
    let mut view = UnifiedDocument::parse(&filled.to_toml());
    add_engine_keys(&filled, &mut view);
    let mut doc = view.clone();
    doc.set_canonical(Canonical { base, view });
    doc
}

fn with_registry_defaults(base: &UnifiedDoc) -> UnifiedDoc {
    let typed = REGISTRY.iter().filter(|def| !matches!(def.kind, Kind::Text));
    let mut defaults = UnifiedDoc::new();
    for def in typed.clone() {
        defaults.set(def.section, def.key, def.default);
    }
    migrate_in_place(&mut defaults);
    let mut filled = base.clone();
    for def in typed {
        if filled.get(def.section, def.key).is_none()
            && let Some(value) = defaults.get(def.section, def.key)
        {
            filled.set(def.section, def.key, value.clone());
        }
    }
    filled
}

pub(super) fn save(doc: &UnifiedDocument) -> String {
    let (mut base, view) = match doc.canonical() {
        Some(canonical) => (canonical.base.clone(), canonical.view.clone()),
        None => (UnifiedDoc::new(), UnifiedDocument::new()),
    };
    let mut groups = Vec::new();
    for (section, key, value) in doc.changed_since(&view) {
        match group_of(&section, &key) {
            Some(group) => {
                if !groups.contains(&group) {
                    groups.push(group);
                }
            }
            None => put(&mut base, &section, &key, value.as_ref()),
        }
    }
    for group in groups {
        fold_group(&mut base, doc, group);
    }
    base.to_toml()
}

fn group_of(section: &str, key: &str) -> Option<Group> {
    match (section, key) {
        (GRAPHICS, k) if FG_KEYS.contains(&k) => Some(Group::FrameGen),
        (GRAPHICS, "frame_generation") => Some(Group::Multiplier),
        (GRAPHICS, k) if LATENCY_KEYS.contains(&k) => Some(Group::Latency),
        (GRAPHICS, "upscaler") => Some(Group::Upscaler),
        (GRAPHICS, "tree_tessellation_enabled") => Some(Group::Tessellation),
        (GAME, k) => engine_game_key(k).filter(|key| game_source(key).is_some()).map(Group::Game),
        _ => None,
    }
}

fn engine_game_key(key: &str) -> Option<&'static str> {
    suspect_game::settings::SETTINGS
        .iter()
        .map(|setting| setting.key)
        .find(|candidate| *candidate == key && game_setting_location(candidate).0 == GAME)
}

fn game_source(key: &str) -> Option<(&'static str, &'static str)> {
    if let Some(&(_, section, canonical)) = GAME_ALIASES.iter().find(|(alias, _, _)| *alias == key) {
        return Some((section, canonical));
    }
    if let Some(def) = REGISTRY.iter().find(|def| def.key == key) {
        return Some((def.section, def.key));
    }
    RAW_BLOCK_REGISTRY.iter().find(|raw| raw.key == key).map(|raw| ("raw_block", raw.key))
}

fn fold_group(base: &mut UnifiedDoc, doc: &UnifiedDocument, group: Group) {
    let copy = |base: &mut UnifiedDoc, section: &str, key: &str| put(base, section, key, doc.get(section, key));
    match group {
        Group::FrameGen => {
            for key in FG_KEYS {
                copy(base, GRAPHICS, key);
            }
            base.remove(GRAPHICS, "fg_backend");
        }
        Group::Multiplier => {
            copy(base, GRAPHICS, "frame_generation");
            base.remove(GRAPHICS, "fg_multiplier");
        }
        Group::Latency => {
            for key in LATENCY_KEYS {
                copy(base, GRAPHICS, key);
            }
            base.remove(GRAPHICS, "latency_mode");
        }
        Group::Upscaler => match doc.get_str(GRAPHICS, "upscaler").map(|v| v.trim().to_ascii_lowercase()) {
            Some(upscaler) if upscaler == "dlss-rr" || upscaler == "dlss_rr" || upscaler == "dlss" => {
                base.set(GRAPHICS, "upscaler", "dlss");
                base.set(GRAPHICS, "ray_reconstruction", core::UnifiedValue::Bool(upscaler != "dlss"));
            }
            other => {
                copy(base, GRAPHICS, "upscaler");
                // Reconstruction is of DLSS: left on here, the launcher would show it on and a code would carry it.
                if other.is_some() && base.get(GRAPHICS, "ray_reconstruction").is_some() {
                    base.set(GRAPHICS, "ray_reconstruction", core::UnifiedValue::Bool(false));
                }
            }
        },
        Group::Tessellation => {
            copy(base, GRAPHICS, "tree_tessellation_enabled");
            base.remove(GRAPHICS, "tree_tessellation");
        }
        Group::Game(key) => {
            base.remove(GAME, key);
            if let Some((section, canonical)) = game_source(key) {
                let mut moved = UnifiedDoc::new();
                put(&mut moved, GAME, key, doc.get(GAME, key));
                migrate_in_place(&mut moved);
                match moved.get(section, canonical) {
                    Some(value) => base.set(section, canonical, value.clone()),
                    None => {
                        base.remove(section, canonical);
                    }
                }
            }
        }
    }
}

fn put(base: &mut UnifiedDoc, section: &str, key: &str, value: Option<&UnifiedValue>) {
    match value {
        Some(value) => base.set(section, key, to_core(value)),
        None => {
            base.remove(section, key);
        }
    }
}

fn to_core(value: &UnifiedValue) -> core::UnifiedValue {
    match value {
        UnifiedValue::Bool(b) => core::UnifiedValue::Bool(*b),
        UnifiedValue::Int(i) => core::UnifiedValue::Int(*i),
        UnifiedValue::Float(f) => core::UnifiedValue::Float(*f),
        UnifiedValue::Str(s) => core::UnifiedValue::Str(s.clone()),
        UnifiedValue::Array(items) => core::UnifiedValue::Array(items.iter().map(|item| core::UnifiedValue::Str(item.clone())).collect()),
    }
}

fn to_engine(value: &core::UnifiedValue) -> Option<UnifiedValue> {
    Some(match value {
        core::UnifiedValue::Bool(b) => UnifiedValue::Bool(*b),
        core::UnifiedValue::Int(i) => UnifiedValue::Int(*i),
        core::UnifiedValue::Float(f) => UnifiedValue::Float(*f),
        core::UnifiedValue::Str(s) => UnifiedValue::Str(s.clone()),
        _ => return None,
    })
}

fn token(base: &UnifiedDoc, section: &str, key: &str) -> Option<String> {
    base.get(section, key)?.scalar_text().map(|text| text.trim().to_ascii_lowercase())
}

fn add_engine_keys(base: &UnifiedDoc, view: &mut UnifiedDocument) {
    let str = |s: &str| UnifiedValue::Str(s.to_owned());
    view.remove(GRAPHICS, "fg_backend");
    match token(base, GRAPHICS, "fg_backend").as_deref() {
        Some("dlss_streamline") => {
            view.set(GRAPHICS, "frame_generator", str("dlss"));
            view.set(GRAPHICS, "streamline", str("on"));
        }
        Some("dlss_ngx") => {
            view.set(GRAPHICS, "frame_generator", str("dlss"));
            view.set(GRAPHICS, "streamline", str("off"));
        }
        Some("skodar") => {
            view.set(GRAPHICS, "frame_generator", str("skodar"));
            view.set(GRAPHICS, "streamline", str("skodar"));
        }
        Some(backend @ ("fsr" | "xess" | "mvfg" | "off")) => {
            view.set(GRAPHICS, "frame_generator", str(backend))
        }
        _ => {}
    }
    view.remove(GRAPHICS, "fg_multiplier");
    if let Some(multiplier) = token(base, GRAPHICS, "fg_multiplier") {
        view.set(GRAPHICS, "frame_generation", str(&multiplier));
    }
    view.remove(GRAPHICS, "latency_mode");
    let latency = token(base, GRAPHICS, "latency_mode");
    let (reflex, warp) = match latency.as_deref() {
        Some("off") => (Some("off"), None),
        Some("reflex") => (Some("on"), None),
        Some("reflex_boost") => (Some("boost"), None),
        Some("frame_warp") => (Some("on"), Some("on")),
        _ => (None, None),
    };
    if let Some(reflex) = reflex {
        view.set(GRAPHICS, "reflex", str(reflex));
    }
    if let Some(warp) = warp {
        view.set(GRAPHICS, "frame_warp", str(warp));
    }
    if token(base, GRAPHICS, "upscaler").as_deref() == Some("dlss") {
        let rr = base.get(GRAPHICS, "ray_reconstruction").and_then(core::UnifiedValue::as_bool).unwrap_or_else(registry_rr_default);
        view.set(GRAPHICS, "upscaler", str(if rr { "dlss-rr" } else { "dlss" }));
    }
    if let Some(value) = base.get(GRAPHICS, "tree_tessellation").and_then(to_engine) {
        view.set(GRAPHICS, "tree_tessellation_enabled", value);
    }
    for setting in suspect_game::settings::SETTINGS {
        let key = setting.key;
        if game_setting_location(key).0 != GAME || base.get(GAME, key).is_some() {
            continue;
        }
        let Some((section, canonical)) = game_source(key) else {
            continue;
        };
        let Some(value) = base.get(section, canonical) else {
            continue;
        };
        if let Some(value) = engine_game_value(key, value) {
            view.set(GAME, key, value);
        }
    }
}

fn registry_rr_default() -> bool {
    REGISTRY
        .iter()
        .find(|def| def.section == GRAPHICS && def.key == "ray_reconstruction")
        .and_then(|def| core::parse_tolerant_bool(def.default))
        .unwrap_or(false)
}

fn engine_game_value(key: &str, value: &core::UnifiedValue) -> Option<UnifiedValue> {
    let text = value.scalar_text()?.trim().to_ascii_lowercase();
    match (key, text.as_str()) {
        (_, "default") => None,
        ("hdr_tonemap", "vanilla") => Some(UnifiedValue::Str("game".to_owned())),
        ("upscaler_sharpening", text) if text.parse::<f64>().is_ok_and(|v| v == 0.0) => Some(UnifiedValue::Str("off".to_owned())),
        _ => to_engine(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::unified_config::set_game_setting;

    const CANONICAL: &str = r#"[meta]
profile = "custom"

[graphics]
upscaler = "dlss"
ray_reconstruction = true
fg_backend = "dlss_streamline"
fg_multiplier = "3x"
latency_mode = "reflex_boost"
motion_blur = false
tree_tessellation = true
sharpening = 0.5

[display]
hdr_tonemap = "vanilla"

[raw_block]
tree_quality = "high"

[controls.bindings]
jump = { key = "space", hold = false }
"#;

    fn text(doc: &UnifiedDoc, section: &str, key: &str) -> Option<String> {
        doc.get(section, key).and_then(core::UnifiedValue::scalar_text)
    }

    #[test]
    fn the_engine_view_carries_every_legacy_key_the_engine_reads() {
        let view = load(CANONICAL);
        let get = |section: &str, key: &str| view.get_str(section, key);
        assert_eq!(get(GRAPHICS, "upscaler").as_deref(), Some("dlss-rr"));
        assert_eq!(get(GRAPHICS, "frame_generator").as_deref(), Some("dlss"));
        assert_eq!(get(GRAPHICS, "streamline").as_deref(), Some("on"));
        assert_eq!(get(GRAPHICS, "frame_generation").as_deref(), Some("3x"));
        assert_eq!(get(GRAPHICS, "reflex").as_deref(), Some("boost"));
        assert_eq!(view.get_bool(GRAPHICS, "tree_tessellation_enabled"), Some(true));
        assert_eq!(view.get_bool(GAME, "motion_blur"), Some(false));
        assert_eq!(get(GAME, "hdr_tonemap").as_deref(), Some("game"));
        assert_eq!(view.get_f64(GAME, "upscaler_sharpening"), Some(0.5));
        assert_eq!(get(GAME, "tree_quality").as_deref(), Some("high"));
        for canonical in ["fg_backend", "fg_multiplier", "latency_mode"] {
            assert_eq!(view.get(GRAPHICS, canonical), None, "{canonical}");
        }
    }

    #[test]
    fn saving_an_unchanged_view_keeps_the_canonical_document_value_for_value() {
        let saved = save(&load(CANONICAL));
        assert_eq!(UnifiedDoc::parse(&saved), UnifiedDoc::parse(&UnifiedDoc::parse(CANONICAL).to_toml()));
        assert!(saved.contains("jump = {"), "{saved}");
    }

    #[test]
    fn engine_edits_fold_back_into_canonical_keys_without_legacy_leftovers() {
        let mut view = load(CANONICAL);
        set_game_setting(&mut view, "frame_generation", "4x");
        set_game_setting(&mut view, "reflex", "off");
        set_game_setting(&mut view, "upscaler", "dlss");
        set_game_setting(&mut view, "hdr_tonemap", "renodrt");
        set_game_setting(&mut view, "motion_blur", "on");
        set_game_setting(&mut view, "tree_quality", "low");
        let saved = UnifiedDoc::parse(&save(&view));
        assert_eq!(text(&saved, GRAPHICS, "fg_multiplier").as_deref(), Some("4x"));
        assert_eq!(text(&saved, GRAPHICS, "fg_backend").as_deref(), Some("dlss_streamline"));
        assert_eq!(text(&saved, GRAPHICS, "latency_mode").as_deref(), Some("off"));
        assert_eq!(text(&saved, GRAPHICS, "upscaler").as_deref(), Some("dlss"));
        assert_eq!(text(&saved, GRAPHICS, "ray_reconstruction").as_deref(), Some("false"));
        assert_eq!(text(&saved, "display", "hdr_tonemap").as_deref(), Some("renodrt"));
        assert_eq!(text(&saved, GRAPHICS, "motion_blur").as_deref(), Some("true"));
        assert_eq!(text(&saved, "raw_block", "tree_quality").as_deref(), Some("low"));
        assert_eq!(text(&saved, GRAPHICS, "sharpening").as_deref(), Some("0.5"));
        for legacy in ["frame_generator", "streamline", "frame_generation", "reflex", "frame_warp"] {
            assert_eq!(saved.get(GRAPHICS, legacy), None, "{legacy}");
        }
        assert_eq!(saved.section(GAME).count(), 0);
        assert!(saved.get("controls.bindings", "jump").is_some());
    }

    #[test]
    fn reconstruction_goes_off_with_dlss_and_is_not_written_where_nobody_set_it() {
        for upscaler in ["off", "fsr", "xess"] {
            let mut view = load(CANONICAL);
            set_game_setting(&mut view, "upscaler", upscaler);
            let saved = UnifiedDoc::parse(&save(&view));
            assert_eq!(text(&saved, GRAPHICS, "upscaler").as_deref(), Some(upscaler));
            assert_eq!(text(&saved, GRAPHICS, "ray_reconstruction").as_deref(), Some("false"), "{upscaler}");
        }
        let mut view = load("[graphics]\nupscaler = \"fsr\"\nfg_backend = \"auto\"\n");
        set_game_setting(&mut view, "upscaler", "xess");
        assert_eq!(UnifiedDoc::parse(&save(&view)).get(GRAPHICS, "ray_reconstruction"), None);
    }

    #[test]
    fn an_engine_edit_of_a_game_key_lands_on_its_canonical_key_and_leaves_no_game_copy() {
        let mut view = load("[graphics]\nmotion_blur = false\n\n[graphics.game]\nmotion_blur = \"off\"\nhdr_tonemap = \"game\"\n");
        set_game_setting(&mut view, "motion_blur", "on");
        set_game_setting(&mut view, "hdr_tonemap", "renodrt");
        let saved = UnifiedDoc::parse(&save(&view));
        assert_eq!(text(&saved, GRAPHICS, "motion_blur").as_deref(), Some("true"));
        assert_eq!(text(&saved, "display", "hdr_tonemap").as_deref(), Some("renodrt"));
        assert_eq!(saved.section(GAME).count(), 0);
    }

    #[test]
    fn a_new_backend_choice_replaces_the_canonical_backend() {
        let mut view = load(CANONICAL);
        view.set(GRAPHICS, "streamline", UnifiedValue::Str("off".to_owned()));
        let saved = UnifiedDoc::parse(&save(&view));
        assert_eq!(text(&saved, GRAPHICS, "fg_backend").as_deref(), Some("dlss_ngx"));
        assert_eq!(text(&saved, GRAPHICS, "fg_multiplier").as_deref(), Some("3x"));
    }

    #[test]
    fn mvfg_round_trips_as_a_native_generator() {
        let view = load("[graphics]\nframe_generator = \"mvfg\"\nframe_generation = \"5x\"\n");
        assert_eq!(
            view.get_str(GRAPHICS, "frame_generator").as_deref(),
            Some("mvfg")
        );
        assert!(view.get_str(GRAPHICS, "streamline").is_none());
        let saved = UnifiedDoc::parse(&save(&view));
        assert_eq!(
            text(&saved, GRAPHICS, "fg_backend").as_deref(),
            Some("mvfg")
        );
        assert_eq!(
            text(&saved, GRAPHICS, "fg_multiplier").as_deref(),
            Some("5x")
        );
        assert!(saved.get(GRAPHICS, "frame_generator").is_none());
    }

    #[test]
    fn a_legacy_file_is_read_through_its_canonical_form() {
        let view = load("[graphics]\nframe_generator = \"fsr\"\nframe_generation = \"2x\"\nframe_warp = true\n\n[graphics.game]\nmotion_blur = \"off\"\n");
        assert_eq!(view.get_str(GRAPHICS, "frame_generator").as_deref(), Some("fsr"));
        assert_eq!(view.get_str(GRAPHICS, "frame_generation").as_deref(), Some("2x"));
        assert_eq!(view.get_str(GRAPHICS, "frame_warp").as_deref(), Some("on"));
        assert_eq!(view.get_bool(GAME, "motion_blur"), Some(false));
        let saved = UnifiedDoc::parse(&save(&view));
        assert_eq!(text(&saved, GRAPHICS, "fg_backend").as_deref(), Some("fsr"));
        assert_eq!(text(&saved, GRAPHICS, "latency_mode").as_deref(), Some("frame_warp"));
        assert_eq!(text(&saved, GRAPHICS, "motion_blur").as_deref(), Some("false"));
    }
}
