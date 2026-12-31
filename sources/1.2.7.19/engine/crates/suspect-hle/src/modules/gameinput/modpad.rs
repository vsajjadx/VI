//! Controller edge events are handled by VI-Runner, which owns this play session.
use super::{PadState, PADS, parse_pad_chord};
use std::sync::{LazyLock, Mutex};

const COUNT: usize = 60;
struct Buttons { down: [bool; COUNT] }
impl Default for Buttons { fn default() -> Self { Self { down: [false; COUNT] } } }

impl Buttons {
    fn update(&mut self, masks: &[u32; COUNT], pads: &mut [Option<PadState>; PADS], active: bool, mut send: impl FnMut(usize, bool)) {
        for (i, &mask) in masks.iter().enumerate() {
            if mask == 0 || i == 3 { continue; } // Trainer owns its navigation.
            let mut hit = false;
            if active {
                for pad in pads.iter_mut().flatten() {
                    if pad.buttons & mask == mask {
                        pad.buttons &= !mask;
                        hit = true;
                    }
                }
            }
            if self.down[i] != hit {
                self.down[i] = hit;
                send(i+1, hit);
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
    for (i, s) in ["create+up","create+triangle","options+square","off","create+down","create+cross","options+up","create+l3","create+r3","options+l3","options+right","options+left","create+left","create+right","options+down","create+square","options+circle","options+cross","options+triangle","options+l1","options+r1","options+r3","options+create","r1+dpad-down","off","off","l1+dpad-right","off","l1+dpad-down","l1+dpad-left","off","r1+dpad-up","off","off","off","r1+dpad-left","l1+dpad-up","off","off","off","off","off","off","r1+dpad-right","off","off","l1+square","off","off","off","off","off","off","off","off","off","off","off","off","off"].iter().enumerate() {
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
