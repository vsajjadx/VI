//! Controller edge events are handled by VI-Runner, which owns this play session.
use super::{PadState, PADS, parse_pad_chord};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const COUNT: usize = 512;
const REARM: Duration = Duration::from_millis(50);
struct Buttons {
    down: [bool; COUNT],
    latched: [bool; COUNT],
    released: [Option<Instant>; COUNT],
}
impl Default for Buttons {
    fn default() -> Self { Self { down: [false; COUNT], latched: [false; COUNT], released: [None; COUNT] } }
}

impl Buttons {
    fn update(&mut self, masks: &[u32; COUNT], pads: &mut [Option<PadState>; PADS], active: bool, send: impl FnMut(usize, bool)) {
        self.update_at(masks, pads, active, Instant::now(), send);
    }
    fn update_at(&mut self, masks: &[u32; COUNT], pads: &mut [Option<PadState>; PADS], active: bool, now: Instant, mut send: impl FnMut(usize, bool)) {
        for (i, &mask) in masks.iter().enumerate() {
            if mask == 0 || i == 3 { continue; } // Trainer owns its navigation.
            let full = pads.iter().flatten().any(|pad| pad.buttons & mask == mask);
            let any = pads.iter().flatten().any(|pad| pad.buttons & mask != 0);
            // One gesture must remain latched across a partial release, focus loss, or brief device sample gap.
            if !any {
                let release = *self.released[i].get_or_insert(now);
                if now.saturating_duration_since(release) >= REARM { self.latched[i] = false; }
            } else {
                self.released[i] = None;
            }
            if self.down[i] && (!active || !full) {
                self.down[i] = false;
                send(i+1, false);
            }
            if full && !self.latched[i] {
                self.latched[i] = true;
                if active {
                    self.down[i] = true;
                    send(i+1, true);
                }
            }
            if active && self.latched[i] {
                for pad in pads.iter_mut().flatten() { pad.buttons &= !mask; }
            }
        }
    }
}

pub(super) fn frame(pads: &mut [Option<PadState>; PADS], active: bool) {
    static BINDS: LazyLock<Option<[u32; COUNT]>> = LazyLock::new(|| {
        let text = std::env::var("VI_MOD_CHORDS").ok()?;
        let mut parts = text.split(',');
        Some(std::array::from_fn(|_| parse_pad_chord(parts.next().unwrap_or(""))))
    });
    static STATE: LazyLock<Mutex<Buttons>> = LazyLock::new(|| Mutex::new(Buttons::default()));
    if let Some(masks) = &*BINDS {
        STATE.lock().unwrap_or_else(|e| e.into_inner()).update(masks, pads, active,
            |id, down| eprintln!("VI_PAD_MOD {id} {}", u8::from(down)));
    }
}

#[test]
fn vi_modpad_edges_mask_and_release_on_focus_loss() {
    let mut state = Buttons::default();
    for (i, s) in ["create+up","create+triangle","options+square","off","create+down","create+cross","options+up","create+l3","create+r3","options+l3","options+right","options+left","create+left","create+right","options+down","create+square","options+circle","options+cross","options+triangle","options+l1","options+r1","options+r3","options+create","r1+dpad-down","off","off","l1+dpad-right","off","l1+dpad-down","l1+dpad-left","off","r1+dpad-up","off","off","off","r1+dpad-left","l1+dpad-up","off","off","off","off","off","off","r1+dpad-right","off","off","l1+square","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off","off"].iter().enumerate() {
        if i==3 || *s=="off" { continue; }
        let mut masks=[0;COUNT];
        masks[i]=parse_pad_chord(s);
        assert_eq!(masks[i].count_ones(),2);
        let mut events=Vec::new();
        for active in [true,true,false,false] {
            let mut pads=[None;PADS];
            pads[1]=Some(PadState{buttons:masks[i],..Default::default()});
            state.update(&masks,&mut pads,active,|id,down|events.push((id,down)));
            if active {assert_eq!(pads[1].unwrap().buttons,0);}
        }
        assert_eq!(events,[(i+1,true),(i+1,false)]);
    }
}

#[test]
fn vi_modpad_high_ids_latch_until_all_buttons_release() {
    let now = Instant::now();
    for id in 49..=COUNT {
        let mut state = Buttons::default();
        let mask = parse_pad_chord("r3+dpad-up");
        let mut masks = [0; COUNT]; masks[id-1] = mask;
        let mut events = Vec::new();
        let mut step = |buttons, active, ms| {
            let mut pads = [None; PADS];
            pads[0] = Some(PadState { buttons, ..Default::default() });
            state.update_at(&masks, &mut pads, active, now+Duration::from_millis(ms), |id,down| events.push((id,down)));
            pads[0].unwrap().buttons
        };
        assert_eq!(step(mask,true,0),0);
        assert_eq!(step(mask,true,10),0);
        assert_eq!(step(mask,false,20),mask);
        assert_eq!(step(mask,true,30),0);
        assert_eq!(step(mask & mask.wrapping_neg(),true,40),0);
        assert_eq!(step(mask,true,45),0);
        step(0,true,60);
        step(mask,true,70); // transient sample gap: no new press
        step(0,true,80);
        step(0,true,140);
        assert_eq!(step(mask,true,150),0);
        step(0,true,160);
        assert_eq!(events,[(id,true),(id,false),(id,true),(id,false)]);
    }
}
