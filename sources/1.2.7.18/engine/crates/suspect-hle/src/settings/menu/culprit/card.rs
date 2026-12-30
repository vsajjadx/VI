//! The card at the foot of the picture: what is asked, the buttons that answer and the keys. A plate of the menu's
//! glass with round corners, small enough to leave the picture to be looked at.

use suspect_gpu::overlay::suspect::scene::{Align, Area, Block, Part, RADIUS, Scene, Weight, area};
use suspect_gpu::overlay::suspect::theme;

use super::super::view::{button, heading, lines};

const WIDTH: f32 = 800.0;
/// Where the words start and end.
const WORDS: [f32; 2] = [32.0, 768.0];
const TITLE: f32 = 54.0;
const ABOUT: f32 = 74.0;
const PITCH: f32 = 20.0;
const SIZE: f32 = 14.5;
const MOST_LINES: usize = 5;
const BUTTON: f32 = 38.0;
/// The keys' line and what is under it.
const FOOT: f32 = 44.0;

#[derive(Default)]
pub(super) struct Card {
    pub heading: &'static str,
    /// Which question it is.
    pub count: String,
    pub title: String,
    pub about: String,
    pub buttons: Vec<&'static str>,
    pub at: usize,
    pub hints: Vec<(&'static str, &'static str)>,
}

/// The card, and where its buttons are on it.
pub(super) fn draw(c: &Card) -> (Scene, Vec<Area>) {
    let [from, to] = WORDS;
    let said = lines(&c.about, to - from, SIZE).clamp(1, MOST_LINES) as f32 * PITCH;
    let buttons = ABOUT + said + 12.0;
    let foot = if c.buttons.is_empty() { ABOUT + said } else { buttons + BUTTON };
    let high = foot + if c.hints.is_empty() { 18.0 } else { FOOT };

    let mut s = Scene::new(WIDTH, high);
    s.at = Some([0.5, 0.95]);
    s.plate(area(0.0, 0.0, WIDTH, high), RADIUS);

    heading(&mut s, from, 26.0, c.heading);
    s.text(to, 26.0, c.count.as_str(), 13.0, Weight::Semibold, theme::DIM, Align::Right);
    s.text_max(from, TITLE, c.title.as_str(), 22.0, Weight::Semibold, theme::WHITE, to - from);
    let about = Block::Words { text: c.about.clone(), size: SIZE, weight: Weight::Regular, colour: theme::TEXT, lines: MOST_LINES };
    s.stack(area(from, ABOUT, to - from, said), PITCH, vec![about]);

    // The answer the keys are on is the one in silver.
    let areas = areas(buttons, c.buttons.len());
    for (i, (text, &a)) in c.buttons.iter().zip(&areas).enumerate() {
        button(&mut s, a, text, c.at == i, true, c.at == i);
    }
    let run = |&(key, what): &(&'static str, &'static str)| {
        vec![Part::Key { text: key.into(), size: 12.0 }, Part::Text { text: what.into(), size: 13.0, weight: Weight::Regular, colour: theme::DIM, spacing: 0.0 }]
    };
    if !c.hints.is_empty() {
        s.stack(area(from, high - 31.0, to - from, 22.0), 22.0, vec![Block::Runs { runs: c.hints.iter().map(run).collect(), gap: 18.0 }]);
    }
    (s, areas)
}

/// `of` buttons side by side at `y`.
fn areas(y: f32, of: usize) -> Vec<Area> {
    const GAP: f32 = 12.0;
    let [from, to] = WORDS;
    let wide = (to - from - GAP * (of.max(1) - 1) as f32) / of.max(1) as f32;
    (0..of).map(|i| area(from + (wide + GAP) * i as f32, y, wide, BUTTON)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever it says, everything stays on the card's glass, clear of its round corners.
    #[test]
    fn the_words_and_the_buttons_stay_on_the_card() {
        for (about, buttons) in [("Short.".to_owned(), 0), ("words and ".repeat(12), 3), ("words and ".repeat(80), 2)] {
            let card = Card { about, buttons: vec!["Yes"; buttons], hints: vec![("Esc", "stop")], ..Card::default() };
            let (scene, areas) = draw(&card);
            assert_eq!(scene.plates, [(area(0.0, 0.0, scene.width, scene.height), RADIUS)]);
            assert!(scene.outline.is_empty() && scene.veil.is_none() && !scene.glass);
            assert!(RADIUS < WORDS[0] && WORDS[1] < scene.width - RADIUS, "{}", scene.height);
            assert_eq!(areas.len(), buttons);
            for a in &areas {
                assert!(a.x >= WORDS[0] && a.x + a.w <= WORDS[1] + 0.01 && a.y + a.h + 24.0 < scene.height, "{a:?}");
            }
            assert!(areas.windows(2).all(|a| a[0].x + a[0].w + 8.0 < a[1].x));
            assert!(scene.height < 270.0, "it leaves the picture to be seen: {}", scene.height);
        }
    }
}
