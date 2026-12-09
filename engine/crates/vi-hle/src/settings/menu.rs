//! The settings menu over the game: toggled with F10, driven by a pad's
//! d-pad or left stick, A and B and the shoulders, or by the keyboard's
//! arrows, Enter, Escape, Tab and the page keys (`crate::modules::gameinput`
//! gives the buttons held at each of its polls). While it is open, and
//! until everything is let go after it closes, the title is given no pad
//! or keyboard input. Drawn by `vi_gpu::overlay`.

use std::time::{Duration, Instant};

use crate::modules::gameinput::mnk;
use vi_game::settings::{Page, When};
use vi_gpu::overlay::{self, Band, Panel, Row, Span, Tone};

use super::{Pick, QUEUED, State, file, save, state};

/// The menu's actions, as bits of what is held.
pub const UP: u32 = 1;
pub const DOWN: u32 = 2;
pub const LEFT: u32 = 4;
pub const RIGHT: u32 = 8;
pub const CONFIRM: u32 = 0x10;
pub const BACK: u32 = 0x20;
pub const PREV_PAGE: u32 = 0x40;
pub const NEXT_PAGE: u32 = 0x80;
pub const TOGGLE: u32 = 0x100;
/// Not the menu's: F6 switches the `first_person` option, menu open or not.
pub const FIRST_PERSON: u32 = 0x200;
pub const FG_TOGGLE: u32 = 0x400;

const DIRECTIONS: u32 = UP | DOWN | LEFT | RIGHT;
/// A direction held repeats after this, then this often.
const REPEAT_AFTER: Duration = Duration::from_millis(350);
const REPEAT_EVERY: Duration = Duration::from_millis(90);

const COLUMNS: u16 = 76;
/// Options shown at once; the list scrolls past them.
const VISIBLE: usize = 14;
const LABEL_AT: u16 = 2;
const VALUE_AT: u16 = 34;
const WHEN_AT: u16 = 60;
/// Rows of the selected option's description.
const ABOUT_ROWS: usize = 4;
/// Rows of when its change takes effect.
const EFFECT_ROWS: usize = 2;

#[derive(Default)]
pub(super) struct Menu {
    open: bool,
    page: usize,
    /// Per page: the option the cursor is on and the first one shown.
    cursor: [usize; PAGES.len()],
    top: [usize; PAGES.len()],
    /// While a value is being chosen: its index in the option's picks
    /// (0 the default).
    edit: Option<usize>,
    /// What was held at the last poll.
    held: u32,
    /// The last nonzero frame-generation choice used with VI's F2.
    fg_restore: Option<usize>,
    /// The direction repeating and when it repeats next.
    repeat: Option<(u32, Instant)>,
    /// Closed, and the title gets nothing until all is let go.
    swallow: bool,
    /// A line for the next panel (a refused change).
    note: Option<String>,
    /// Vi: the Keybinds tab is taking a key for this action.
    capture: Option<Capture>,
    /// Vi: the cursor is on the header's Restart button; true once it was pressed and waits
    /// for the second press.
    restart: Option<bool>,
}

/// Taking a key: first everything is let go (the Enter that asked), then the first key down is
/// taken, then everything is let go again, so the key does not also steer the menu.
#[derive(Clone, Copy)]
struct Capture {
    action: usize,
    stage: Stage,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Release,
    Armed,
    Taken,
}

/// The share of a poll of a menu waiting for a key: `down` gives the keys and mouse buttons held.
/// True while the menu's actions are to be left alone.
pub fn capture(down: impl FnOnce() -> Vec<u8>) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else { return false };
    let down = down();
    let Some(mut c) = s.menu.capture.filter(|_| s.menu.open) else {
        s.menu.capture = None;
        return false;
    };
    match c.stage {
        Stage::Release if down.is_empty() => c.stage = Stage::Armed,
        Stage::Armed => {
            if let Some(&vk) = down.first() {
                c.stage = Stage::Taken;
                take_key(s, c.action, vk);
            }
        }
        Stage::Taken if down.is_empty() => {
            s.menu.capture = None;
            show(s);
            return true;
        }
        _ => {}
    }
    s.menu.capture = Some(c);
    if c.stage == Stage::Taken {
        show(s);
    }
    true
}

/// Escape and F10 cancel, Delete unbinds, anything else becomes the action's one key.
fn take_key(s: &mut State, action: usize, vk: u8) {
    let (name, label) = mnk::ACTIONS[action];
    let keys: &[u8] = match vk {
        0x1B | 0x70 | 0x71 | 0x72 | 0x79 => {
            s.menu.note = Some("Not changed.".to_owned());
            return;
        }
        0x2E => &[],
        _ => &[vk],
    };
    let also: Vec<&str> = mnk::ACTIONS
        .iter()
        .filter(|(n, _)| *n != name && keys.first().is_some_and(|k| mnk::bound(n).contains(k)))
        .map(|&(_, l)| l)
        .collect();
    s.menu.note = Some(match mnk::rebind(name, keys) {
        Ok(()) if keys.is_empty() => format!("{label}: no key now."),
        Ok(()) if also.is_empty() => format!("{label}: {}.", mnk::key_name(vk)),
        Ok(()) => format!("{label}: {}. Also used by {}.", mnk::key_name(vk), also.join(", ")),
        Err(e) => format!("Not written: {e}"),
    });
}

/// The rows of the Keybinds tab: each action, and one that puts the shipped keys back.
fn keybind_rows() -> usize {
    if mnk::file().is_some() { mnk::ACTIONS.len() + 1 } else { 0 }
}

fn keybinds_shown(s: &State) -> bool {
    PAGES[s.menu.page] == Page::Keybinds
}

/// The Keybinds tab's share of [`act_on`].
fn act_on_keybinds(s: &mut State, act: u32) {
    let page = s.menu.page;
    let n = keybind_rows();
    let at = s.menu.cursor[page];
    s.menu.note = None;
    if act & UP != 0 && n > 0 {
        s.menu.cursor[page] = (at + n - 1) % n;
    } else if act & DOWN != 0 && n > 0 {
        s.menu.cursor[page] = (at + 1) % n;
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (page + PAGES.len() - 1) % PAGES.len();
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (page + 1) % PAGES.len();
    } else if act & CONFIRM != 0 && n > 0 {
        if at < mnk::ACTIONS.len() {
            s.menu.capture = Some(Capture { action: at, stage: Stage::Release });
        } else {
            s.menu.note = Some(match mnk::reset_bindings() {
                Ok(()) => "The shipped keys are back.".to_owned(),
                Err(e) => format!("Not written: {e}"),
            });
        }
    } else if act & BACK != 0 {
        close(s);
    }
    keep_in_view(s);
}

/// The cursor's row stays in view.
fn keep_in_view(s: &mut State) {
    let page = s.menu.page;
    let at = s.menu.cursor[page];
    let top = &mut s.menu.top[page];
    if at < *top {
        *top = at;
    } else if at >= *top + VISIBLE {
        *top = at + 1 - VISIBLE;
    }
}

const PAGES: [Page; 7] = [Page::Picture, Page::Controls, Page::Keybinds, Page::Extras, Page::Misc, Page::Settings, Page::Untested];

/// Columns between two tabs.
const TAB_GAP: u16 = 1;

/// The Keybinds tab under the title and the tabs already in `rows`.
fn show_keybinds(s: &State, mut rows: Vec<Row>) {
    let page = s.menu.page;
    let (at, top, n) = (s.menu.cursor[page], s.menu.top[page], keybind_rows());
    let on = n > 0;
    let head = if on { "Keyboard and mouse. Saved to bindings.ini at once." } else { "Mouse and keyboard is off." };
    let mut first = vec![span(LABEL_AT, head, Tone::Dim)];
    if on {
        first.push(span(WHEN_AT + 6, format!("{}/{n}", at + 1), Tone::Dim));
    }
    rows.push(row(Band::Plain, first));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let i = top + slot;
        if i >= n {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        }
        let selected = i == at && s.menu.restart.is_none();
        let tone = if selected { Tone::Heading } else { Tone::Text };
        let spans = match mnk::ACTIONS.get(i) {
            Some(&(name, label)) => {
                let taking = s.menu.capture.is_some_and(|c| c.action == i && c.stage != Stage::Taken);
                let keys = mnk::bound(name).into_iter().map(mnk::key_name).collect::<Vec<_>>().join(", ");
                let (text, value_tone) = match (taking, keys.is_empty()) {
                    (true, _) => ("press a key...".to_owned(), Tone::Later),
                    (false, true) => ("not bound".to_owned(), Tone::Dim),
                    (false, false) => (keys, Tone::Value),
                };
                vec![span(LABEL_AT, label, tone), span(VALUE_AT, text, value_tone)]
            }
            None => vec![span(LABEL_AT, "Put the shipped keys back", tone)],
        };
        rows.push(row(if selected { Band::Selected } else { Band::Plain }, spans));
    }
    rows.push(rule());
    let help: &[&str] = if on {
        &[
            "Press Enter, then the key or mouse button you want.",
            "Delete removes the binding. Esc cancels.",
            "Button pictures on screen follow at the next start.",
        ]
    } else {
        &["Set keyboard = on in options.ini and start the game again."]
    };
    for i in 0..ABOUT_ROWS {
        rows.push(row(Band::Plain, vec![span(LABEL_AT, help.get(i).copied().unwrap_or(""), Tone::Text)]));
    }
    let note = s.menu.note.clone().unwrap_or_default();
    rows.push(row(Band::Plain, vec![span(LABEL_AT, note, Tone::Later)]));
    finish(rows, "Up/Down move     Left/Right tab     Enter change     Esc close");
}

fn tab_name(page: Page) -> &'static str {
    match page {
        Page::Picture => "Picture",
        Page::Controls => "Controls",
        Page::Extras => "Extras",
        Page::Misc => "Misc",
        Page::Settings => "Settings",
        Page::Keybinds => "Keybinds",
        Page::Untested => "Untested",
    }
}

/// The options of page `page`, by index into the state's: not one given
/// at the launch alone.
fn on_page(s: &State, page: usize) -> Vec<usize> {
    (0..s.opts.len())
        .filter(|&i| s.opts[i].def.page == PAGES[page] && !s.opts[i].def.at_launch())
        .collect()
}

/// Where `pick` stands in an option's picks: the default first.
fn index(pick: Pick) -> usize {
    pick.map_or(0, |i| i + 1)
}

fn pick(index: usize) -> Pick {
    index.checked_sub(1)
}

/// The menu's share of a poll of the input: `held`, the actions held now,
/// and whether anything at all is pressed. True if the title is to get no
/// input from this poll.
pub fn input(held: u32, anything: bool) -> bool {
    let mut guard = state();
    let Some(s) = guard.as_mut() else {
        return false;
    };
    let pressed = held & !s.menu.held;
    s.menu.held = held;
    if pressed & FIRST_PERSON != 0
        && let Some(o) = s.opts.iter().position(|o| o.def.target == vi_game::settings::Target::FirstPerson)
    {
        // Its choices are off, on.
        change(s, o, Some(usize::from(!crate::firstperson::on())));
        if s.menu.open {
            show(s);
        }
    }
    if pressed & FG_TOGGLE != 0 && std::env::var("VI_FG_HOTKEY").as_deref()!=Ok("0")
        && let Some(o)=s.opts.iter().position(|o|o.def.target==vi_game::settings::Target::FrameGeneration)
        && s.opts[o].env.is_none()
    {
        let asked=vi_gpu::dlssfg::asked();
        let to=if asked>0{
            s.menu.fg_restore=Some((asked as usize).min(s.opts[o].def.choices.len()-1));
            Some(0)
        }else{Some(s.menu.fg_restore.unwrap_or(1).min(s.opts[o].def.choices.len()-1))};
        change(s,o,to);
        if s.menu.open{show(s);}
    }
    if pressed & TOGGLE != 0 {
        if s.menu.open {
            close(s);
        } else {
            s.menu.open = true;
            s.menu.swallow = false;
            show(s);
        }
        return true;
    }
    if !s.menu.open {
        if s.menu.swallow && anything {
            return true;
        }
        s.menu.swallow = false;
        return false;
    }
    let now = Instant::now();
    let mut act = pressed;
    match s.menu.repeat {
        _ if pressed & DIRECTIONS != 0 => {
            let d = pressed & DIRECTIONS;
            s.menu.repeat = Some((d & d.wrapping_neg(), now + REPEAT_AFTER));
        }
        Some((d, _)) if held & d == 0 => s.menu.repeat = None,
        Some((d, at)) if now >= at => {
            act |= d;
            s.menu.repeat = Some((d, now + REPEAT_EVERY));
        }
        _ => {}
    }
    if act != 0 {
        act_on(s, act);
        if s.menu.open {
            show(s);
        }
    }
    true
}

fn close(s: &mut State) {
    s.menu.open = false;
    s.menu.edit = None;
    s.menu.capture = None;
    s.menu.restart = None;
    s.menu.repeat = None;
    s.menu.note = None;
    s.menu.swallow = true;
    overlay::hide();
}

/// The header's button clicked: the first click asks, the second restarts.
pub fn click_vi_menu(hit:overlay::MenuHit){
    use overlay::MenuHit;
    if hit==MenuHit::Restart{click_restart();return}
    let mut guard=state();
    let Some(s)=guard.as_mut().filter(|s|s.menu.open&&s.menu.capture.is_none())else{return};
    match hit{
        MenuHit::Restart=>{},
        MenuHit::Close=>close(s),
        MenuHit::Tab(i) if i<PAGES.len()=>{
            s.menu.page=i;s.menu.edit=None;s.menu.restart=None;s.menu.note=None;
        }
        MenuHit::Row(slot)=>{
            let p=s.menu.page;
            let n=if keybinds_shown(s){keybind_rows()}else{on_page(s,p).len()};
            let row=s.menu.top[p]+slot;
            if row<n{
                s.menu.restart=None;
                if row==s.menu.cursor[p]{act_on(s,CONFIRM)}
                else{s.menu.cursor[p]=row;s.menu.edit=None;s.menu.note=None;}
            }
        }
        MenuHit::Previous|MenuHit::Next=>{
            let action=if hit==MenuHit::Previous{LEFT}else{RIGHT};
            if !keybinds_shown(s)&&s.menu.edit.is_none(){
                act_on(s,CONFIRM);
            }
            if s.menu.edit.is_some(){act_on(s,action)}
        }
        MenuHit::Apply=>act_on(s,CONFIRM),
        _=>{}
    }
    if s.menu.open{keep_in_view(s);show(s)}
}
pub fn click_restart() {
    let mut guard = state();
    let Some(s) = guard.as_mut().filter(|s| s.menu.open) else { return };
    if s.menu.restart == Some(true) {
        println!("settings       menu: restart asked");
        crate::modules::lifecycle::restart();
    }
    s.menu.restart = Some(true);
    s.menu.edit = None;
    s.menu.capture = None;
    s.menu.note = None;
    show(s);
}

/// The header's Restart button, above the first row: Up from there reaches it, Enter twice
/// restarts. True if the press was the button's.
fn act_on_restart(s: &mut State, act: u32) -> bool {
    let page = s.menu.page;
    let Some(armed) = s.menu.restart else {
        if act & UP != 0 && s.menu.edit.is_none() && s.menu.cursor[page] == 0 {
            s.menu.restart = Some(false);
            s.menu.note = None;
            return true;
        }
        return false;
    };
    if act & CONFIRM != 0 {
        if armed {
            println!("settings       menu: restart asked");
            crate::modules::lifecycle::restart();
        }
        s.menu.restart = Some(true);
    } else if act & (DOWN | BACK) != 0 {
        s.menu.restart = None;
    } else if act & UP != 0 {
        // On round to the last row.
        s.menu.restart = None;
        let rows = if keybinds_shown(s) { keybind_rows() } else { on_page(s, page).len() };
        s.menu.cursor[page] = rows.saturating_sub(1);
        keep_in_view(s);
    } else if act & (LEFT | RIGHT | PREV_PAGE | NEXT_PAGE) != 0 {
        s.menu.restart = None;
        return false;
    }
    true
}

fn act_on(s: &mut State, act: u32) {
    if act_on_restart(s, act) {
        return;
    }
    if keybinds_shown(s) {
        act_on_keybinds(s, act);
        return;
    }
    let page = s.menu.page;
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let Some(&o) = list.get(at) else { return };
    s.menu.note = None;
    if let Some(e) = s.menu.edit {
        let n = s.opts[o].def.choices.len() + 1;
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some((e + n - 1) % n);
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some((e + 1) % n);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            change(s, o, pick(e));
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    if act & UP != 0 {
        s.menu.cursor[page] = (at + list.len() - 1) % list.len();
    } else if act & DOWN != 0 {
        s.menu.cursor[page] = (at + 1) % list.len();
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.page = (page + PAGES.len() - 1) % PAGES.len();
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.page = (page + 1) % PAGES.len();
    } else if act & CONFIRM != 0 {
        match s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()) {
            Some(var) => {
                s.menu.note = Some(format!(
                    "Fixed by {var} in the environment: not changed here."
                ))
            }
            None => s.menu.edit = Some(index(s.opts[o].wanted)),
        }
    } else if act & BACK != 0 {
        close(s);
        return;
    }
    keep_in_view(s);
}

/// The file's value of option `o` becomes `to`: written to the file at
/// once, and given to the title at once or at the next start.
fn change(s: &mut State, o: usize, to: Pick) {
    let opt = &mut s.opts[o];
    if opt.wanted == to {
        return;
    }
    let (was, def) = (opt.text(opt.wanted), opt.def);
    opt.wanted = to;
    let text = to.map_or("default", |i| def.choices[i].text);
    s.file.set(def.key, text, def.page);
    let saved = match save(&s.path, &s.file.text()) {
        Ok(()) => format!("written to {}", s.path.display()),
        Err(e) => format!("not written to {} ({e})", s.path.display()),
    };
    let opt = &mut s.opts[o];
    let when = match opt.when(s.live) {
        w @ (When::Now | When::Reset) if !def.target.in_block() => {
            opt.running = to;
            super::ours(def.target, to.map(|i| def.choices[i].value));
            if w == When::Now { "at once, by the layer" } else { "at the title's frame reset, which the layer asks for" }
                .to_owned()
        }
        w @ (When::Now | When::Reset) => {
            opt.queued = Some(to);
            QUEUED.store(true, std::sync::atomic::Ordering::Release);
            if w == When::Now { "at once" } else { "at once, by the title's frame reset" }.to_owned()
        }
        When::Start(why) => format!("at the next start ({why})"),
    };
    println!(
        "settings       menu: {} {} -> {}, {when}; {saved}",
        def.key,
        was,
        opt.text(to)
    );
}

/// Words of `text` in lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let line = lines.last_mut().expect("one line at least");
        if !line.is_empty() && line.len() + 1 + word.len() > width {
            lines.push(word.to_owned());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span {
        column,
        text: text.into(),
        tone,
    }
}

fn row(band: Band, spans: Vec<Span>) -> Row {
    Row { band, spans }
}

fn rule() -> Row {
    row(Band::Rule, Vec::new())
}

fn when_text(when: When) -> (&'static str, Tone) {
    match when {
        When::Now => ("", Tone::Now),
        When::Reset => ("now, resets", Tone::Now),
        When::Start(_) => ("next start", Tone::Later),
    }
}

/// A value cut to the value column, so it does not run into the next one. The row's description
/// under the list says more.
fn short(text: impl Into<String>) -> String {
    let text = text.into();
    let room = usize::from(WHEN_AT - VALUE_AT) - 5;
    if text.chars().count() <= room {
        return text;
    }
    let mut cut: String = text.chars().take(room - 2).collect();
    cut.truncate(cut.trim_end().len());
    cut + ".."
}

/// The panel for the menu as it stands, shown from the next present.
fn show(s: &State) {
    let page = s.menu.page;
    let list = on_page(s, page);
    let at = s.menu.cursor[page].min(list.len().saturating_sub(1));
    let top = s.menu.top[page];
    let mut rows = Vec::new();
    let button = match s.menu.restart {
        Some(true) => " Click again to restart ",
        _ => " Restart now ",
    };
    let button_width = button.len() as u16;
    let button_at = 17;
    let button_tone = if s.menu.restart.is_some() { Tone::Rgb([255, 255, 255]) } else { Tone::Text };
    rows.push(row(
        Band::Header { column: button_at, width: button_width, lit: s.menu.restart.is_some() },
        vec![
            span(1, "VI / Vi", Tone::Heading),
            span(button_at, button, button_tone),
            span(COLUMNS - 9, "settings", Tone::Dim),
        ],
    ));
    let mut tabs = Vec::new();
    let mut active = (0, 0);
    let mut column = 1;
    for (i, &tab) in PAGES.iter().enumerate() {
        let text = format!(" {} ", tab_name(tab));
        let width = text.len() as u16;
        if i == page {
            active = (column, width);
        }
        tabs.push(span(column, text, if i == page { Tone::Rgb([255, 255, 255]) } else { Tone::Dim }));
        column += width + TAB_GAP;
    }
    rows.push(row(Band::Tabs { column: active.0, width: active.1 }, tabs));
    if keybinds_shown(s) {
        show_keybinds(s, rows);
        return;
    }
    let about_page = match PAGES[page] {
        Page::Keybinds => "",
        Page::Controls => "Controller, camera and mouse.",
        Page::Extras => "Off unless turned on here. Takes effect at the next start.",
        Page::Misc => "Other things.",
        Page::Settings => "How the menu and panels look.",
        Page::Picture => "Read in the title's code.",
        Page::Untested => "Read by the title; their effect on this host is not known.",
    };
    rows.push(row(
        Band::Plain,
        vec![
            span(LABEL_AT, about_page, Tone::Dim),
            span(WHEN_AT + 6, format!("{}/{}", at + 1, list.len()), Tone::Dim),
        ],
    ));
    rows.push(rule());
    for slot in 0..VISIBLE {
        let Some(&o) = list.get(top + slot) else {
            rows.push(row(Band::Plain, Vec::new()));
            continue;
        };
        let opt = &s.opts[o];
        let selected = top + slot == at && s.menu.restart.is_none();
        let label_tone = if selected { Tone::Heading } else { Tone::Text };
        let mut spans = vec![span(LABEL_AT, opt.def.label, label_tone)];
        match (&opt.env, s.menu.edit.filter(|_| selected)) {
            (Some((text, _)), _) => {
                spans.push(span(VALUE_AT, short(text.clone()), Tone::Fixed));
                spans.push(span(WHEN_AT, "environment", Tone::Fixed));
            }
            (None, Some(e)) => {
                spans.push(span(
                    VALUE_AT,
                    format!("< {} >", short(opt.text(pick(e)))),
                    Tone::Value,
                ));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
            (None, None) => {
                spans.push(span(VALUE_AT, short(opt.text(opt.wanted)), Tone::Value));
                let (w, t) = when_text(opt.when(s.live));
                spans.push(span(WHEN_AT, w, t));
            }
        }
        rows.push(row(
            if selected {
                Band::Selected
            } else {
                Band::Plain
            },
            spans,
        ));
    }
    rows.push(rule());
    let selected = list.get(at).filter(|_| s.menu.restart.is_none()).map(|&o| &s.opts[o]);
    let mut about = selected.map_or_else(Vec::new, |o| wrap(o.def.about, (COLUMNS - 2) as usize));
    if s.menu.restart.is_some() {
        about = vec!["Closes the game and starts it again, for settings that wait for the next".to_owned(), "start. Unsaved progress is lost: save in the game first.".to_owned()];
    }
    about.resize(about.len().max(ABOUT_ROWS), String::new());
    for line in about {
        rows.push(row(Band::Plain, vec![span(LABEL_AT, line, Tone::Text)]));
    }
    let (effect, effect_tone, state_line) = match selected {
        Some(o) => match (&o.env, o.def.env) {
            (Some((text, _)), Some(var)) => (
                format!("Fixed by {var}={text} in the environment; the file's value is not used."),
                Tone::Fixed,
                String::new(),
            ),
            _ => {
                let when = o.when(s.live);
                let tone = if matches!(when, When::Now | When::Reset) {
                    Tone::Now
                } else {
                    Tone::Later
                };
                let running = if o.wanted != o.running && !matches!(when, When::Now | When::Reset) {
                    format!("This run: {}.", o.text(o.running))
                } else {
                    super::ours_status(o.def.target)
                };
                (file::when(when), tone, running)
            }
        },
        None => (String::new(), Tone::Dim, String::new()),
    };
    let mut effect = wrap(&effect, (COLUMNS - 2) as usize);
    effect.resize(EFFECT_ROWS, String::new());
    for line in effect.into_iter().take(EFFECT_ROWS) {
        rows.push(row(Band::Plain, vec![span(LABEL_AT, line, effect_tone)]));
    }
    let line = s.menu.note.clone().unwrap_or(state_line);
    rows.push(row(Band::Plain, vec![span(LABEL_AT, line, Tone::Later)]));
    if s.manager.is_none() && selected.is_some_and(|o| o.def.target.in_block()) {
        let last = rows.len() - 1;
        rows[last] = row(
            Band::Plain,
            vec![span(
                LABEL_AT,
                "No hooks for this build: the title's settings are not changed.",
                Tone::Fixed,
            )],
        );
    }
    let hints = if s.menu.edit.is_some() {
        "Left/Right choose     Enter set     Esc cancel"
    } else {
        "Up/Down move     Left/Right tab     Enter change     Esc close"
    };
    finish(rows, hints);
}

fn finish(mut rows: Vec<Row>, hints: &str) {
    rows.push(rule());
    rows.push(row(Band::Plain, vec![span(LABEL_AT, hints, Tone::Dim)]));
    overlay::show(Panel {
        columns: COLUMNS,
        rows,
    });
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    #[test]
    fn every_page_has_a_tab_a_cursor_and_room() {
        let menu = Menu::default();
        assert_eq!(menu.cursor.len(), PAGES.len());
        assert_eq!(menu.top.len(), PAGES.len());
        let tabs: usize = PAGES.iter().map(|&p| tab_name(p).len() + 2 + usize::from(TAB_GAP)).sum();
        assert!(1 + tabs <= usize::from(COLUMNS));
        for def in vi_game::settings::SETTINGS {
            let lines = wrap(def.about, usize::from(COLUMNS - 2)).len();
            assert!(lines <= 8, "{}: {lines} lines", def.key);
        }
    }
}
