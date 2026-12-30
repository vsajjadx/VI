//! The menu's mouse: the cursor over the panel selects, a click acts when the button is let go where it went down,
//! a level is dragged, the right button goes back and the wheel moves.

use suspect_gpu::overlay::suspect as panel;

use super::rows::Row;
use super::view::{self, Hit, Spot};
use super::{BACK, Device, LEFT, Menu, Poll, RIGHT, draft, pages};

#[derive(Default)]
pub(super) struct Mouse {
    /// Where the cursor was at the last poll.
    last: Option<[f32; 2]>,
    /// The left and right buttons at the last poll; `None` before the first, so that one held while the menu opens
    /// starts no click.
    held: Option<[bool; 2]>,
    /// What the left button went down on.
    pressed: Option<Hit>,
    /// The level being dragged.
    drag: Option<Row>,
}

impl Mouse {
    /// The next release is no click.
    pub(super) fn forget_press(&mut self) {
        (self.held, self.pressed, self.drag) = (None, None, None);
    }
}

/// This poll's mouse. `true` if the panel is to be drawn again.
pub(super) fn poll(menu: &mut Menu, poll: &Poll) -> bool {
    let Some(point) = poll.pointer.and_then(|[x, y]| panel::scene_point(x, y)) else {
        menu.mouse = Mouse::default();
        return false;
    };
    step(menu, point, [poll.buttons[0], poll.buttons[1]], poll.wheel)
}

/// [`poll`] with the cursor at `point` (the panel's units).
pub(super) fn step(menu: &mut Menu, point: [f32; 2], down: [bool; 2], wheel: i32) -> bool {
    let held = menu.mouse.held.replace(down).unwrap_or(down);
    let moved = menu.mouse.last.replace(point).is_some_and(|last| last != point);
    let device = menu.device;
    if moved || down[0] || wheel != 0 {
        menu.device = Device::Mouse;
    }
    if menu.mouse.drag.is_some() {
        return drag(menu, point[0], down[0]);
    }
    let mut changed = device != menu.device;
    if wheel != 0 && menu.dialog.is_none() {
        turn(menu, wheel);
        changed = true;
    }
    let at = view::hit(point, menu.shown);
    if moved && menu.edit.is_none() {
        changed |= hover(menu, at);
    }
    if down[0] && !held[0] {
        if let Some(row) = begin_drag(menu, point, at) {
            menu.mouse.drag = Some(row);
            return drag(menu, point[0], true);
        }
        menu.mouse.pressed = at;
    }
    if !down[0] && held[0] {
        let pressed = menu.mouse.pressed.take();
        if let Some(hit) = at.filter(|&hit| pressed == Some(hit)) {
            click(menu, hit);
            changed = true;
        }
    }
    if menu.open && !down[1] && held[1] {
        menu.act_on(BACK);
        changed = true;
    }
    changed
}

fn turn(menu: &mut Menu, wheel: i32) {
    if menu.edit.is_some() {
        menu.act_on_edit(if wheel > 0 { RIGHT } else { LEFT });
        return;
    }
    // The rows alone: the actions are there to click.
    let last = menu.rows().len().saturating_sub(1);
    let by = wheel.unsigned_abs() as usize;
    let at = menu.cursor();
    menu.set_cursor(if wheel > 0 { at.saturating_sub(by) } else { (at + by).min(last) });
    menu.bar = None;
}

/// The cursor moved onto `at`: a row or a button is selected.
fn hover(menu: &mut Menu, at: Option<Hit>) -> bool {
    match at {
        Some(Hit::Row(slot, _)) => {
            let row = menu.top[menu.page as usize] + slot;
            if menu.cursor() != row || menu.bar.is_some() {
                menu.set_cursor(row);
                menu.bar = None;
                return true;
            }
        }
        Some(Hit::Action(i)) if menu.bar != Some(i) => {
            menu.bar = Some(i);
            return true;
        }
        Some(Hit::Button(i)) => {
            if let Some(dialog) = menu.dialog.as_mut().filter(|dialog| dialog.at != i) {
                dialog.at = i;
                return true;
            }
        }
        _ => {}
    }
    false
}

/// How far beside its track a press still takes a level.
pub(super) const NEAR: f32 = 8.0;

/// The level under a press on its track, if it can be moved.
fn begin_drag(menu: &mut Menu, [x, _]: [f32; 2], at: Option<Hit>) -> Option<Row> {
    let Some(Hit::Row(slot, Spot::Body)) = at else { return None };
    let index = menu.top[menu.page as usize] + slot;
    let row = menu.rows().get(index).copied().filter(|&row| pages::is_level(row) && menu.held.lock(row).is_none())?;
    let [start, end] = view::TRACK;
    if !(start - NEAR..=end + NEAR).contains(&x) {
        return None;
    }
    if menu.cursor() != index {
        menu.leave_row();
        menu.set_cursor(index);
    }
    menu.bar = None;
    menu.note = None;
    Some(row)
}

/// The dragged level under the cursor, kept when the button is let go.
fn drag(menu: &mut Menu, x: f32, down: bool) -> bool {
    let Some(row) = menu.mouse.drag else { return false };
    let choices = super::draft::choices(menu, row);
    let [start, end] = view::TRACK;
    let part = ((x - start) / (end - start)).clamp(0.0, 1.0);
    let last = choices.len().saturating_sub(1);
    let Some(&v) = choices.get((part * last as f32).round() as usize) else {
        menu.mouse.drag = None;
        return false;
    };
    let changed = menu.edit != Some(v);
    if changed {
        menu.try_value(row, v);
    }
    if !down {
        menu.mouse.drag = None;
        menu.edit = None;
        menu.keep_tried(row, v);
    }
    changed || !down
}

fn click(menu: &mut Menu, hit: Hit) {
    match hit {
        Hit::Close => draft::leave(menu, 0),
        Hit::Category(i) => {
            menu.leave_row();
            menu.note = None;
            menu.bar = None;
            if let Some(def) = menu.held.pages().nth(i) {
                menu.page = def.page;
            }
        }
        Hit::Row(slot, spot) => {
            let row = menu.top[menu.page as usize] + slot;
            menu.bar = None;
            menu.note = None;
            // Only the selected row shows its arrows: elsewhere a click takes the row, and its value to choose.
            let spot = if menu.cursor() != row && matches!(spot, Spot::Previous | Spot::Next) { Spot::Body } else { spot };
            if menu.cursor() != row {
                // The value being chosen on another row is left.
                menu.leave_row();
                menu.set_cursor(row);
            }
            match spot {
                Spot::Reset => {
                    menu.leave_row();
                    if let Some((row, v)) = menu.selected().and_then(|row| Some((row, menu.held.default_of(row)?))) {
                        menu.set(row, v);
                    }
                }
                Spot::Body => match menu.edit {
                    Some(_) => menu.act_on_edit(super::CONFIRM),
                    None => menu.confirm(),
                },
                Spot::Previous => menu.step_row(false),
                Spot::Next => menu.step_row(true),
            }
        }
        Hit::Action(i) => {
            menu.leave_row();
            menu.bar = None;
            draft::act(menu, i);
        }
        Hit::Button(i) => draft::press(menu, i),
    }
}
