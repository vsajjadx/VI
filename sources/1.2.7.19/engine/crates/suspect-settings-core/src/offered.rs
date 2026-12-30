//! What the tables read and no window offers: options that change nothing in this engine, and words of the others that
//! do. A file that has one keeps it and is read as before, and the presets write what they always did; the launcher and
//! the F10 menu only leave it out of what there is to choose. One that works again goes out of the lists here, and both
//! have it back.

/// What of an option's words is not offered.
#[derive(Clone, Copy, Debug)]
enum Left {
    Words(&'static [&'static str]),
    /// The numbers above this one.
    Above(f64),
}

/// `(section, key)` of the options that are not offered.
pub const OPTIONS: &[(&str, &str)] = &[
    // No package has a folder of replacement shaders.
    ("graphics", "shader_replace"),
    // The engine holds it off: turned on it breaks the trees.
    ("graphics", "tree_tessellation"),
    // Each word is the full size.
    ("graphics", "ui_half"),
    // One word.
    ("graphics", "rr_rt_blend"),
    // The notice needs a switch that nothing sets.
    ("ui", "shader_toast"),
    // Each word is the frame rate's own limit.
    ("display", "frame_pacing"),
    // Fields of the title's that nothing in it was found to read (`suspect-game` `settings.rs`).
    ("raw_block", "desired_fps"),
    ("raw_block", "graphics_quality_preset"),
    ("raw_block", "texture_quality"),
    ("raw_block", "sharpen_intensity"),
];

const WORDS: &[(&str, &str, Left)] = &[
    // No package has its files, and without them the title's own scaler runs under its name.
    ("graphics", "upscaler", Left::Words(&["dittosr"])),
    // The same window as `borderless`.
    ("display", "window_mode", Left::Words(&["fullscreen"])),
    // Names of the 1.x engine's sets: nothing is set.
    ("meta", "profile", Left::Words(&["low-end", "performance", "restore"])),
    // The whole of the grade is 1.
    ("graphics.game", "hdr_grade_strength", Left::Above(1.0)),
    // The keyboard and mouse always use Mouse2 on foot and Ctrl at the wheel, so nothing would be left for these.
    ("suspect", "native_shoulder_key", Left::Words(&["Mouse2"])),
    ("suspect", "native_dive_key", Left::Words(&["Mouse2"])),
    ("suspect", "native_throw_key", Left::Words(&["Mouse2"])),
    ("suspect", "native_vehicle_aim_key", Left::Words(&["Ctrl"])),
];

/// Whether the option is one to choose.
pub fn option(section: &str, key: &str) -> bool {
    !OPTIONS.contains(&(section, key))
}

/// Whether `word` is one to choose for the option.
pub fn word(section: &str, key: &str, word: &str) -> bool {
    let left = WORDS.iter().find(|(at, name, _)| (*at, *name) == (section, key)).map(|(_, _, left)| *left);
    match left {
        Some(Left::Words(words)) => !words.iter().any(|left| left.eq_ignore_ascii_case(word)),
        Some(Left::Above(most)) => word.parse::<f64>().is_ok_and(|n| n <= most) || word.parse::<f64>().is_err(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::own::{self, OWN};
    use crate::registry::{Kind, RAW_BLOCK_REGISTRY, REGISTRY};

    #[test]
    fn what_is_not_offered_is_there_and_is_read_from_the_file() {
        for &(section, key) in OPTIONS {
            let known = REGISTRY.iter().any(|def| (def.section, def.key) == (section, key))
                || (section == "raw_block" && RAW_BLOCK_REGISTRY.iter().any(|def| def.key == key));
            assert!(known && !option(section, key), "[{section}] {key}");
        }
        for (section, key, left) in WORDS {
            let Left::Words(words) = left else { continue };
            for text in *words {
                let reads = match own::find(key).filter(|_| *section == own::SECTION) {
                    Some(def) => def.word(text).is_some(),
                    None => REGISTRY.iter().any(|def| (def.section, def.key) == (*section, *key) && def.accepts(text)),
                };
                assert!(reads && !word(section, key, text), "[{section}] {key} = {text}");
            }
        }
        assert!(word("graphics.game", "hdr_grade_strength", "1.00") && word("graphics.game", "hdr_grade_strength", "default"));
        assert!(!word("graphics.game", "hdr_grade_strength", "1.01") && word("graphics.game", "hdr_contrast", "1.01"));
    }

    /// Every default can be gone back to, and every option offered has something to choose.
    #[test]
    fn what_is_offered_has_its_default_and_another_word() {
        let mut few = Vec::new();
        let mut look = |section: &str, key: &str, kind: Kind, default: &str| {
            if !word(section, key, default) {
                few.push(format!("[{section}] {key}: its default {default} is not offered"));
            }
            if let Kind::Enum(choices) = kind
                && option(section, key)
                && choices.iter().filter(|choice| word(section, key, choice.text)).count() < 2
            {
                few.push(format!("[{section}] {key} has nothing to choose"));
            }
        };
        REGISTRY.iter().for_each(|def| look(def.section, def.key, def.kind, def.default));
        OWN.iter().for_each(|def| look(own::SECTION, def.key, def.kind, def.default));
        assert!(few.is_empty(), "{few:#?}");
    }
}