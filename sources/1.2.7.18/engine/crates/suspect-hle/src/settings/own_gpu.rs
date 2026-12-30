//! The live `[suspect]` options that the graphics side carries out, handed to it at the start and at each change.

use super::own;

/// Before the title runs, once the options are read.
pub(super) fn start() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        own::on_change("frame_warp_reach", |def, word| {
            // At its default the variable's own number, which may be none of the option's, still holds.
            suspect_gpu::framewarp::set_reach(def.number(word).filter(|_| word != def.default));
        });
        own::on_change("dark_edges", |_, word| {
            suspect_gpu::tonemap::ask_dark_edges(match word {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            });
        });
        own::on_change("neural_rendering_scale", |def, word| suspect_gpu::nr::ask_scale(def.number(word)));
        own::on_change("neural_rendering_style", |def, word| suspect_gpu::nr::ask(4, def.number(word)));
        own::on_change("texture_thinning", |_, word| suspect_gpu::cardmem::ask_thinning(word == "on"));
        // Off, unless the variable names lines of its own.
        own::on_change("vram_zones", |def, word| suspect_gpu::vramzones::ask(if word == def.default { "" } else { word }));
    });
}

#[cfg(test)]
mod tests {
    use suspect_settings_core::own::find;
    use suspect_settings_core::registry::Kind;

    use super::*;

    /// The table's number of each style is the engine's, by its name, number and letter, and so is the one of a start that
    /// says none; and a style picked in play reaches the model's settings.
    #[test]
    fn a_style_of_dlss_5_is_the_same_one_in_the_table_and_in_the_engine() {
        use suspect_gpu::nr::{ask, asked, parse_model};
        let def = find("neural_rendering_style").expect("the option");
        let Kind::Enum(choices) = def.kind else { panic!("{:?}", def.kind) };
        assert_eq!(choices.len(), 3);
        for (choice, letter) in choices.iter().zip(["a", "b", "c"]) {
            for text in [choice.text.to_owned(), choice.value.to_string(), letter.to_owned()] {
                assert_eq!((f64::from(parse_model(Some(&text))), def.word(&text)), (choice.value, Some(choice.text)), "{text}");
            }
        }
        assert_eq!(def.number(def.default), Some(f64::from(parse_model(None))), "what nobody chose");
        assert!(def.word("3").is_none() && def.word("d").is_none());
        // Of the options with words alone only this one takes a number.
        assert!(find("neural_rendering_place").expect("the option").word("1").is_none());

        start();
        assert!(own::try_word("neural_rendering_style", Some("natural")));
        assert_eq!(asked(4), Some(1.0));
        assert!(own::try_word("neural_rendering_style", None));
        assert_eq!(asked(4), def.number(own::get("neural_rendering_style")).map(|v| v as f32));
        ask(4, None);
    }
}
