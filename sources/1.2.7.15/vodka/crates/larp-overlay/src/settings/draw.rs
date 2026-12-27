use super::layout::*;
use super::{Control, Row, Setting, SettingsView, Target, SIZE};
use crate::text::{baseline, fit, measure, Face, TextStyle};
use crate::widgets::{self, ButtonLook, Stepper};
use crate::{Canvas, Picture, Point, Rect, Rgb, Theme, Vram};

pub(super) fn panel(view: &SettingsView, base_theme: &Theme, scale: f32, opacity: u32) -> Picture {
    let theme = vi_theme(base_theme);
    let mut canvas = Canvas::panel(SIZE, scale, theme.bg, opacity);
    let left = Rect::new(EDGE, 94.0, SIDE - EDGE - 16.0, FOOT.y - 94.0 - 15.0);
    let right = Rect::new(SIDE, 94.0, CARD_WIDTH, FOOT.y - 94.0 - 15.0);
    canvas.surface(left, 10.0, theme.panel);
    canvas.outline(left, 10.0, 1.0, Rgb::hex(0x785589));
    canvas.surface(right, 10.0, theme.panel);
    canvas.outline(right, 10.0, 1.0, Rgb::hex(0x785589));
    header(&mut canvas, &theme, view);
    lead(&mut canvas, &theme, view);
    list(&mut canvas, &theme, view);
    if let Some(memory) = &view.vram {
        vram(&mut canvas, &theme, memory);
    }
    if view.info != Default::default() {
        info(&mut canvas, &theme, view);
    }
    footer_vi(&mut canvas, &theme, view);
    canvas.outline(PANEL, 10.0, 1.0, theme.line_strong);
    canvas.finish(10.0)
}

fn vi_theme(base: &Theme) -> Theme {
    Theme {
        // Preserve the launcher's selected light/dark background and readable
        // text colours; VI owns the menu's plum accent system and selection.
        surface: Rgb::hex(0xD5A2D4),
        hover: Rgb::hex(0x4A2C56),
        line: Rgb::hex(0x573060),
        line_strong: Rgb::hex(0x785589),
        accent: Rgb::hex(0xFD74AF),
        on_accent: Rgb::hex(0x240038),
        ..*base
    }
}

fn text(c: &mut Canvas, x: f32, y: f32, s: &str, style: TextStyle, colour: Rgb) -> f32 {
    c.text(Point::new(x, baseline(y, style)), s, style, colour)
}

fn centred(c: &mut Canvas, rect: Rect, s: &str, style: TextStyle, colour: Rgb) {
    let s = fit(s, style, rect.width);
    text(c, rect.center().x - measure(&s, style) / 2.0, rect.center().y, &s, style, colour);
}

fn header(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let logo = TextStyle::new(Face::ItalicBlack, 23.0);
    text(c, LOGO.x, LOGO.center().y + 1.0, "VI", logo, Rgb::hex(0xFD74AF));
    for (i, rect) in tabs(view) {
        let colour = if i == view.tab {
            c.slab(slab(rect), 5.0, Rgb::hex(0xFBF3ED), Rgb::hex(0xD5A2D4));
            Rgb::hex(0x240038)
        } else if view.hover == Some(Target::Tab(i)) {
            c.rounded(rect, 5.0, Rgb::hex(0x4A2C56));
            t.fg
        } else {
            c.rounded(rect, 5.0, Rgb::hex(0x240038));
            t.muted
        };
        centred(c, rect.inset(4.0), &view.tabs[i], TAB, colour);
    }
    let hover = view.hover == Some(Target::Close);
    c.rounded(CLOSE, 6.0, if hover { Rgb::hex(0xFD74AF) } else { Rgb::hex(0x240038) });
    centred(c, CLOSE, "X", TextStyle::new(Face::Bold, 15.0),
        if hover { Rgb::hex(0x240038) } else { Rgb::hex(0xFBF3ED) });
}

fn lead(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    for y in [LEAD.y, LEAD.bottom() - 1.0] {
        c.fill(rule(LEAD.x, y, LEAD.right()), t.line);
    }
    let middle = LEAD.center().y;
    let mut width = LEAD.width;
    if let Some(fps) = view.fps.filter(|v| v.is_finite() && *v >= 0.0) {
        let unit = TextStyle::new(Face::ItalicBold, 14.0);
        let number = TextStyle::new(Face::ItalicBlack, 32.0);
        let y = baseline(middle, number);
        let unit_x = LEAD.right() - measure("FPS", unit);
        let digits = format!("{fps:.0}");
        let x = unit_x - 6.0 - measure(&digits, number);
        c.text(Point::new(x, y), &digits, number, t.fg);
        c.text(Point::new(unit_x, y), "FPS", unit, t.muted);
        width = x - EDGE - 16.0;
    }
    if let Some(limit) = &view.limiter {
        let mut detail = String::new();
        for s in [&limit.figure, &limit.tip].into_iter().flatten().filter(|s| !s.is_empty()) {
            if !detail.is_empty() {
                detail.push(' ');
            }
            detail.push_str(s);
            if !s.ends_with(['.', '!', '?']) {
                detail.push('.');
            }
        }
        let y = if detail.is_empty() { middle } else { middle - 9.5 };
        let colour = if limit.urgent { t.warn } else { t.fg };
        text(c, EDGE, y, &fit(&limit.headline, TITLE, width), TITLE, colour);
        text(c, EDGE, middle + 11.5, &fit(&detail, NOTE, width), NOTE, t.muted);
    }
}

fn list(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let list = List::new(view);
    c.clipped(LIST, |c| {
        for (i, rect, line) in list.visible_rows() {
            match &view.rows[i] {
                Row::Heading { title, major, .. } => {
                    let style = if *major { TITLE } else { TextStyle::new(Face::Bold, 15.0) };
                    // Wait until the heading clears the footer, including descenders.
                    let y = rect.y + line.title_middle;
                    if y + NOTE_HEIGHT / 2.0 > LIST.bottom() {
                        break;
                    }
                    let right = rect.right() - (LABEL_X - rect.x);
                    if *major {
                        c.fill(rule(LABEL_X, rect.y, right), t.line);
                    }
                    text(c, LABEL_X, y, &fit(title, style, right - LABEL_X), style, t.fg);
                    let mut y = rect.y + line.note_top;
                    for note in &line.notes {
                        text(c, LABEL_X, y + NOTE_HEIGHT / 2.0, note, NOTE, t.muted);
                        y += NOTE_HEIGHT;
                    }
                }
                Row::Setting(setting) => row(c, t, view, i, rect, setting),
            }
        }
    });
    if let Some(thumb) = list.thumb() {
        let hover = matches!(view.hover, Some(Target::Scrollbar(_)));
        c.rounded(thumb, 2.0, if hover { t.muted } else { t.line_strong });
    }
}

fn row(c: &mut Canvas, t: &Theme, view: &SettingsView, i: usize, rect: Rect, setting: &Setting) {
    let selected = view.selected == i;
    if selected {
        c.slab(rect, 6.0, Rgb::hex(0xFBF3ED), Rgb::hex(0xD5A2D4));
    }
    let selected_theme = Theme {
        fg: Rgb::hex(0x240038),
        muted: Rgb::hex(0x3A1B4A),
        subtle: Rgb::hex(0x583365),
        surface: Rgb::hex(0xD5A2D4),
        hover: Rgb::hex(0xC38AC4),
        accent: Rgb::hex(0x240038),
        on_accent: Rgb::hex(0xFBF3ED),
        ..*t
    };
    let ui = if selected { &selected_theme } else { t };
    let y = rect.center().y;
    let control = control_rect(&setting.control, y);
    let label = label(setting, control);
    text(c, LABEL_X, y, &label.text, LABEL, ui.fg);
    if let (Some(tag), Some(bounds)) = (&setting.tag, label.tag) {
        let (line, ink) = if tag.warn { (t.warn, t.warn) } else { (t.line_strong, t.muted) };
        c.outline(bounds, 5.0, 1.0, line);
        centred(c, bounds.inset(4.0), &tag.text, TAG, ink);
    }
    if let Some(dot) = label.dot {
        c.circle(dot, DOT_RADIUS, t.accent);
    }

    let hover = view.hover;
    let pressed = hover == Some(Target::Press(i));
    match &setting.control {
        Control::Stepper { value, index, count } => {
            let hover = match hover {
                Some(Target::Previous(n)) if n == i => -1,
                Some(Target::Next(n)) if n == i => 1,
                _ => 0,
            };
            let stepper = Stepper {
                value, pips: (*index, *count), previous: *index > 0, next: *index < count.saturating_sub(1),
                hover, selected,
            };
            widgets::stepper(c, ui, control, &stepper);
        }
        Control::Switch(on) => {
            if hover == Some(Target::Switch(i)) {
                c.rounded(highlight(control), 16.0, ui.hover);
            }
            widgets::switch(c, ui, control, *on);
        }
        Control::Slider { value, fraction } => {
            if matches!(hover, Some(Target::Slider(n, _)) if n == i) {
                c.rounded(highlight(control), 7.0, ui.hover);
            }
            widgets::slider(c, ui, control, *fraction);
            let bounds = slider_value(control);
            let s = fit(value, VALUE, bounds.width);
            text(c, bounds.right() - measure(&s, VALUE), y, &s, VALUE, ui.fg);
        }
        Control::Key { text, listening } => {
            let look = if *listening { ButtonLook::Listening } else { ButtonLook::Key };
            widgets::button(c, ui, control, text, look, pressed, selected);
        }
        Control::Pad { buttons, look, listening } => {
            let text = pad_text(buttons, *listening);
            let look_of = if *listening { ButtonLook::Listening } else { ButtonLook::Key };
            widgets::button(c, ui, control, text, look_of, pressed, selected);
            if text.is_empty() {
                let wide = crate::pad::row_width(buttons, *look, PAD_ICON, PAD_GAP);
                let x = control.center().x - wide / 2.0;
                crate::pad::draw_row(c, x, control.center().y, PAD_ICON, PAD_GAP, buttons, *look);
            }
        }
        Control::Button(text) => widgets::button(c, ui, control, text, ButtonLook::Plain, pressed, selected),
        Control::Fixed(value) => centred(c, control, value, VALUE, t.muted),
    }
}

fn card(c: &mut Canvas, t: &Theme, rect: Rect) {
    c.surface(rect, 10.0, t.panel);
    c.outline(rect, 10.0, 1.0, t.line);
}

fn vram_suffix(target: Option<u64>, budget: u64) -> String {
    let (limit, label) = match target {
        Some(n) if n > 0 => (n, "target"),
        _ if budget > 0 => (budget, "budget"),
        _ => return " GiB".into(),
    };
    format!(" / {:.1} GiB {label}", limit as f64 / 1_073_741_824.0)
}

#[test]
fn vram_label_distinguishes_target_from_budget_and_fits_the_card() {
    let gib = 1u64 << 30;
    assert_eq!(vram_suffix(Some(12 * gib), 16 * gib), " / 12.0 GiB target");
    assert_eq!(vram_suffix(None, 16 * gib), " / 16.0 GiB budget");
    assert_eq!(vram_suffix(Some(0), 16 * gib), " / 16.0 GiB budget");
    assert_eq!(vram_suffix(Some(0), 0), " GiB");
    let bold = TextStyle::new(Face::Bold, BODY.size);
    for target in [None, Some(128 * gib)] {
        let suffix = vram_suffix(target, 128 * gib);
        let width = measure("VRAM used", bold) + measure("128.0", bold) + measure(&suffix, BODY);
        assert!(width + 8.0 <= BAR.width, "VRAM row needs {width} pixels");
    }
}

fn vram(c: &mut Canvas, t: &Theme, memory: &Vram) {
    card(c, t, VRAM);
    let y = VRAM.y + 24.0;
    let bold = TextStyle::new(Face::Bold, BODY.size);
    text(c, BAR.x, y, "VRAM used", bold, t.fg);
    let gb = |bytes: u64| bytes as f64 / 1_073_741_824.0;
    let suffix = vram_suffix(memory.target, memory.budget);
    let x = BAR.right() - measure(&suffix, BODY);
    let used = format!("{:.1}", gb(memory.used));
    text(c, x - measure(&used, bold), y, &used, bold, t.fg);
    text(c, x, y, &suffix, BODY, t.muted);
    widgets::vram_bar(c, t, BAR, memory);
}

fn info(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    let layout = InfoCard::new(view);
    card(c, t, layout.rect);
    let x = layout.rect.x + INSET;
    let mut y = layout.title_y + TITLE_HEIGHT / 2.0;
    for title in &layout.title {
        text(c, x, y, title, TITLE, t.fg);
        y += TITLE_HEIGHT;
    }
    y = layout.notice_y + NOTE_HEIGHT / 2.0;
    for line in &layout.notice {
        text(c, x, y, line, BODY, t.warn);
        y += NOTE_HEIGHT;
    }
    y = layout.about_y + NOTE_HEIGHT / 2.0;
    for line in &layout.about {
        text(c, x, y, line, BODY, t.muted);
        y += NOTE_HEIGHT;
    }
    y = layout.facts_y + NOTE_HEIGHT / 2.0;
    for (label, value) in view.info.facts.iter().take(layout.fact_count) {
        let label = fit(label, BODY, INNER / 2.0);
        let width = text(c, x, y, &label, BODY, t.muted);
        let style = TextStyle::new(Face::SemiBold, BODY.size);
        let value = fit(value, style, INNER - width - 14.0);
        text(c, x + INNER - measure(&value, style), y, &value, style, t.fg);
        y += FACT_HEIGHT;
    }
    if let Some(rect) = layout.reset {
        widgets::button(c, t, rect, RESET, ButtonLook::Plain, view.hover == Some(Target::Reset), false);
    }
}

fn footer_vi(c: &mut Canvas, t: &Theme, view: &SettingsView) {
    c.fill(FOOT, Rgb::hex(0x160D1F));
    c.fill(rule(FOOT.x, FOOT.y, FOOT.right()), t.line_strong);
    let style = TextStyle::new(Face::SemiBold, 12.5);
    let hints = "F1 / Esc Close     F2 Frame Generation     F3 VI Trainer     F6 First Person     F10 FPS";
    text(c, EDGE, FOOT.y + 16.0, &fit(hints, style, SIZE.width - EDGE * 2.0), style, t.fg);
    if let Some(status) = &view.status {
        let status_style = TextStyle::new(Face::Regular, 11.5);
        let status_text = fit(&status.text, status_style, 330.0);
        let status_width = measure(&status_text, status_style);
        text(c, SIZE.width - EDGE - status_width, FOOT.y + 32.0, &status_text,
            status_style, if status.problem { t.danger } else { t.muted });
    }
}


#[cfg(test)]
mod vi_render_tests {
    use super::*;

    #[test]
    fn vi_settings_keep_theme_background_opacity_and_native_controls() {
        let view = SettingsView {
            version: "0.9.2".into(),
            tabs: vec!["Display".into(), "Quality".into(), "Input".into()],
            tab: 0,
            limiter: None,
            fps: Some(60.0),
            vram: None,
            rows: vec![
                Row::Heading { title: "Display".into(), note: None, major: true },
                Row::Setting(Setting {
                    label: "Resolution".into(),
                    control: Control::Fixed("1920 x 1080".into()),
                    changed: false,
                    tag: None,
                }),
                Row::Setting(Setting {
                    label: "Frame generation".into(),
                    control: Control::Switch(true),
                    changed: true,
                    tag: None,
                }),
            ],
            selected: usize::MAX,
            scroll: 0.0,
            info: Default::default(),
            status: None,
            hints: Vec::new(),
            hover: None,
        };
        let theme = Theme::parse("paper");
        let picture = panel(&view, &theme, 1.0, 40);
        assert_eq!((picture.width, picture.height), (SIZE.width as u32, SIZE.height as u32));
        assert_eq!(picture.alpha[0], 0);
        assert!(picture.alpha.iter().filter(|&&alpha| alpha == 102).count() > picture.alpha.len() / 4);
        assert!(picture.pixels.iter().zip(&picture.alpha)
            .any(|(&rgb, &alpha)| alpha == 255 && rgb == theme.fg.0));
    }
}
