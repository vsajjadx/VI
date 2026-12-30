//! From the title's sounds, one for each place (`AudioObjectType`), to the channels of an output in the order Windows
//! gives them. A sound goes to its own speaker; without one, to the nearest there is, the pair at 3 dB less each. No
//! channel gets more than the loudest of its sounds: what adds up on one is shared out.

use std::f32::consts::FRAC_1_SQRT_2 as HALF_POWER;

use super::speaker::*;

/// `AudioObjectType`.
pub mod object {
    pub const DYNAMIC: u32 = 0x1;
    pub const FRONT_LEFT: u32 = 0x2;
    pub const FRONT_RIGHT: u32 = 0x4;
    pub const FRONT_CENTER: u32 = 0x8;
    pub const LOW_FREQUENCY: u32 = 0x10;
    pub const SIDE_LEFT: u32 = 0x20;
    pub const SIDE_RIGHT: u32 = 0x40;
    pub const BACK_LEFT: u32 = 0x80;
    pub const BACK_RIGHT: u32 = 0x100;
    pub const TOP_FRONT_LEFT: u32 = 0x200;
    pub const TOP_FRONT_RIGHT: u32 = 0x400;
    pub const TOP_BACK_LEFT: u32 = 0x800;
    pub const TOP_BACK_RIGHT: u32 = 0x1000;
    pub const BOTTOM_FRONT_LEFT: u32 = 0x2000;
    pub const BOTTOM_FRONT_RIGHT: u32 = 0x4000;
    pub const BOTTOM_BACK_LEFT: u32 = 0x8000;
    pub const BOTTOM_BACK_RIGHT: u32 = 0x1_0000;
    pub const BACK_CENTER: u32 = 0x2_0000;
    pub const STEREO_LEFT: u32 = 0x4_0000;
    pub const STEREO_RIGHT: u32 = 0x8_0000;
    /// Every one with a fixed place.
    pub const STATIC: u32 = 0xF_FFFE;
}

/// Speakers and how much of the sound each gets.
type Way = &'static [(u32, f32)];

macro_rules! ways {
    ($([$($speaker:expr => $gain:expr),+]),+ $(,)?) => {{
        const WAYS: &[Way] = &[$(&[$(($speaker, $gain)),+]),+];
        WAYS
    }};
}

/// Where the sound `of` goes, best first: the first way whose speakers are all there is taken.
fn ways(of: u32) -> &'static [Way] {
    use object as o;
    const H: f32 = HALF_POWER;
    match of {
        o::FRONT_LEFT | o::STEREO_LEFT => ways!([FRONT_LEFT => 1.0], [FRONT_CENTER => H]),
        o::FRONT_RIGHT | o::STEREO_RIGHT => ways!([FRONT_RIGHT => 1.0], [FRONT_CENTER => H]),
        o::FRONT_CENTER => ways!([FRONT_CENTER => 1.0], [FRONT_LEFT => H, FRONT_RIGHT => H]),
        o::LOW_FREQUENCY => ways!([LOW_FREQUENCY => 1.0], [FRONT_LEFT => 0.5, FRONT_RIGHT => 0.5], [FRONT_CENTER => 0.5]),
        o::SIDE_LEFT => ways!([SIDE_LEFT => 1.0], [BACK_LEFT => 1.0], [FRONT_LEFT => H], [FRONT_CENTER => 0.5]),
        o::SIDE_RIGHT => ways!([SIDE_RIGHT => 1.0], [BACK_RIGHT => 1.0], [FRONT_RIGHT => H], [FRONT_CENTER => 0.5]),
        o::BACK_LEFT => ways!([BACK_LEFT => 1.0], [SIDE_LEFT => 1.0], [FRONT_LEFT => H], [FRONT_CENTER => 0.5]),
        o::BACK_RIGHT => ways!([BACK_RIGHT => 1.0], [SIDE_RIGHT => 1.0], [FRONT_RIGHT => H], [FRONT_CENTER => 0.5]),
        o::BACK_CENTER => ways!(
            [BACK_CENTER => 1.0],
            [BACK_LEFT => H, BACK_RIGHT => H],
            [SIDE_LEFT => H, SIDE_RIGHT => H],
            [FRONT_LEFT => 0.5, FRONT_RIGHT => 0.5],
            [FRONT_CENTER => 0.5]
        ),
        o::TOP_FRONT_LEFT => ways!([TOP_FRONT_LEFT => 1.0], [FRONT_LEFT => H], [FRONT_CENTER => 0.5]),
        o::TOP_FRONT_RIGHT => ways!([TOP_FRONT_RIGHT => 1.0], [FRONT_RIGHT => H], [FRONT_CENTER => 0.5]),
        o::TOP_BACK_LEFT => ways!([TOP_BACK_LEFT => 1.0], [BACK_LEFT => H], [SIDE_LEFT => H], [FRONT_LEFT => 0.5], [FRONT_CENTER => 0.5]),
        o::TOP_BACK_RIGHT => ways!([TOP_BACK_RIGHT => 1.0], [BACK_RIGHT => H], [SIDE_RIGHT => H], [FRONT_RIGHT => 0.5], [FRONT_CENTER => 0.5]),
        o::BOTTOM_FRONT_LEFT => ways!([FRONT_LEFT => H], [FRONT_CENTER => 0.5]),
        o::BOTTOM_FRONT_RIGHT => ways!([FRONT_RIGHT => H], [FRONT_CENTER => 0.5]),
        o::BOTTOM_BACK_LEFT => ways!([BACK_LEFT => H], [SIDE_LEFT => H], [FRONT_LEFT => 0.5], [FRONT_CENTER => 0.5]),
        o::BOTTOM_BACK_RIGHT => ways!([BACK_RIGHT => H], [SIDE_RIGHT => H], [FRONT_RIGHT => 0.5], [FRONT_CENTER => 0.5]),
        _ => &[],
    }
}

/// The mask of an output that gives none: what Windows takes for that many channels.
pub fn usual_mask(channels: u16) -> u32 {
    match channels {
        1 => FRONT_CENTER,
        4 => STEREO | BACKS,
        6 => BACK_51,
        8 => SURROUND_71,
        _ => STEREO,
    }
}

/// How one stream's sounds go to one output's channels.
pub struct Mixer {
    channels: usize,
    /// The sound, the channel and the gain, by sound.
    gains: Vec<(u32, usize, f32)>,
}

impl Mixer {
    /// For the sounds of `objects` and an output of `channels` whose speakers are `mask`, in Windows' order: from the
    /// lowest bit up.
    pub fn new(objects: u32, channels: u16, mask: u32) -> Mixer {
        let channels = usize::from(channels);
        let mask = if mask == 0 { usual_mask(channels as u16) } else { mask };
        let speakers: Vec<u32> = (0..32).map(|bit| 1 << bit).filter(|bit| mask & bit != 0).take(channels).collect();
        let at = |speaker: u32| speakers.iter().position(|of| *of == speaker);
        let mut gains = Vec::new();
        for sound in (0..32).map(|bit| 1 << bit).filter(|bit| objects & object::STATIC & bit != 0) {
            let way = ways(sound).iter().find(|way| way.iter().all(|(speaker, _)| at(*speaker).is_some()));
            match way {
                Some(way) => gains.extend(way.iter().filter_map(|&(speaker, gain)| Some((sound, at(speaker)?, gain)))),
                // None of the front ones is there: on the first, rather than lost.
                None if channels > 0 => gains.push((sound, 0, 0.5)),
                None => {}
            }
        }
        for channel in 0..channels {
            let whole: f32 = gains.iter().filter(|(_, to, _)| *to == channel).map(|(.., gain)| gain).sum();
            if whole > 1.0 {
                gains.iter_mut().filter(|(_, to, _)| *to == channel).for_each(|(.., gain)| *gain /= whole);
            }
        }
        Mixer { channels, gains }
    }

    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Adds the sound `of` to `out`, whose frames are `channels` values each.
    pub fn add(&self, of: u32, volume: f32, samples: &[f32], out: &mut [f32]) {
        let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.0 };
        for &(_, channel, gain) in self.gains.iter().filter(|(sound, ..)| *sound == of) {
            let gain = gain * volume;
            for (frame, &sample) in out.chunks_exact_mut(self.channels).zip(samples) {
                // One value that is no number would silence what comes after it in the output's own filters.
                if sample.is_finite() {
                    frame[channel] += sample * gain;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::object as o;
    use super::*;

    const BED_51: u32 = o::FRONT_LEFT | o::FRONT_RIGHT | o::FRONT_CENTER | o::LOW_FREQUENCY | o::SIDE_LEFT | o::SIDE_RIGHT;
    const BED_71: u32 = BED_51 | o::BACK_LEFT | o::BACK_RIGHT;
    const OUTPUTS: [(u16, u32); 11] =
        [(1, 0x4), (2, 0x3), (3, 0x7), (4, 0x33), (5, 0x37), (6, 0x3F), (6, 0x60F), (7, 0x13F), (8, 0x63F), (8, 0xFF), (12, 0x2_D63F)];

    fn sounds(of: u32) -> impl Iterator<Item = u32> {
        (0..32).map(|bit| 1 << bit).filter(move |bit| of & bit != 0)
    }

    /// What each channel gets of `sound` alone at 1.0.
    fn alone(mixer: &Mixer, sound: u32) -> Vec<f32> {
        let mut out = vec![0.0; mixer.channels()];
        mixer.add(sound, 1.0, &[1.0], &mut out);
        out
    }

    #[test]
    fn every_channel_lands_on_its_own_speaker_in_windows_order() {
        // 5.1 with the surrounds behind: front left, front right, centre, subwoofer, back left, back right.
        let mixer = Mixer::new(BED_51, 6, 0x3F);
        for (channel, sound) in sounds(BED_51).enumerate() {
            let mut want = vec![0.0; 6];
            want[channel] = 1.0;
            assert_eq!(alone(&mixer, sound), want, "{sound:#x}");
        }
        // 5.1 with the surrounds at the sides, the same six in the same order.
        let mixer = Mixer::new(BED_51, 6, 0x60F);
        for (channel, sound) in sounds(BED_51).enumerate() {
            assert_eq!(alone(&mixer, sound)[channel], 1.0, "{sound:#x}");
        }
        // 7.1: the back pair comes before the sides.
        let mixer = Mixer::new(BED_71, 8, 0x63F);
        let order = [o::FRONT_LEFT, o::FRONT_RIGHT, o::FRONT_CENTER, o::LOW_FREQUENCY, o::BACK_LEFT, o::BACK_RIGHT, o::SIDE_LEFT, o::SIDE_RIGHT];
        for (channel, sound) in order.into_iter().enumerate() {
            let mut want = vec![0.0; 8];
            want[channel] = 1.0;
            assert_eq!(alone(&mixer, sound), want, "{sound:#x}");
        }
        // A bed of 5.1 on 7.1 leaves the back pair to nobody.
        let mixer = Mixer::new(BED_51, 8, 0x63F);
        assert_eq!(alone(&mixer, o::SIDE_LEFT), [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
        // Stereo in, stereo out.
        let mixer = Mixer::new(o::FRONT_LEFT | o::FRONT_RIGHT, 2, 0x3);
        assert_eq!((alone(&mixer, o::FRONT_LEFT), alone(&mixer, o::FRONT_RIGHT)), (vec![1.0, 0.0], vec![0.0, 1.0]));
    }

    #[test]
    fn no_sound_is_lost_and_none_is_louder_than_it_was() {
        for (channels, mask) in OUTPUTS {
            for bed in [o::FRONT_LEFT | o::FRONT_RIGHT, BED_51, BED_71, o::STATIC] {
                let mixer = Mixer::new(bed, channels, mask);
                for sound in sounds(bed) {
                    let out = alone(&mixer, sound);
                    let heard: f32 = out.iter().map(|v| v * v).sum();
                    assert!(heard > 0.0, "{sound:#x} is lost on {channels} channels, {mask:#x}");
                    assert!(heard <= 1.0 + 1e-6, "{sound:#x} is {heard} on {channels} channels, {mask:#x}");
                    assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
                }
                // All of them at full level at once.
                let mut out = vec![0.0; usize::from(channels)];
                sounds(bed).for_each(|sound| mixer.add(sound, 1.0, &[1.0], &mut out));
                assert!(out.iter().all(|v| *v <= 1.0 + 1e-6), "{out:?} on {channels} channels, {mask:#x}, bed {bed:#x}");
            }
        }
    }

    #[test]
    fn left_stays_left() {
        let left = [o::FRONT_LEFT, o::SIDE_LEFT, o::BACK_LEFT, o::TOP_FRONT_LEFT, o::TOP_BACK_LEFT, o::BOTTOM_FRONT_LEFT, o::BOTTOM_BACK_LEFT, o::STEREO_LEFT];
        let right = FRONT_RIGHT | BACK_RIGHT | SIDE_RIGHT | TOP_FRONT_RIGHT | TOP_BACK_RIGHT;
        for (channels, mask) in OUTPUTS {
            let mixer = Mixer::new(o::STATIC, channels, mask);
            let speakers: Vec<u32> = sounds(mask).collect();
            for sound in left {
                for (channel, value) in alone(&mixer, sound).into_iter().enumerate() {
                    assert!(value == 0.0 || speakers[channel] & right == 0, "{sound:#x} on the right of {mask:#x}");
                }
            }
        }
    }

    #[test]
    fn frames_keep_their_order_and_what_is_no_number_is_left_out() {
        let mixer = Mixer::new(BED_51, 6, 0x3F);
        let mut out = vec![0.0; 18];
        mixer.add(o::FRONT_CENTER, 1.0, &[0.25, f32::NAN, -0.5], &mut out);
        mixer.add(o::SIDE_RIGHT, 0.5, &[1.0, f32::INFINITY, 1.0], &mut out);
        let mut want = vec![0.0; 18];
        (want[2], want[14], want[5], want[17]) = (0.25, -0.5, 0.5, 0.5);
        assert_eq!(out, want);
        // A volume above 1 or that is no number does not make it louder.
        for volume in [2.0, f32::NAN] {
            let mut out = vec![0.0; 6];
            mixer.add(o::FRONT_LEFT, volume, &[1.0], &mut out);
            assert!(out[0] <= 1.0);
        }
        // Fewer samples than frames, and more: only what both have.
        let mut out = vec![0.0; 12];
        mixer.add(o::FRONT_LEFT, 1.0, &[1.0; 5], &mut out);
        assert_eq!((out[0], out[6]), (1.0, 1.0));
    }

    #[test]
    fn an_output_without_a_mask_gets_the_usual_one() {
        assert_eq!(alone(&Mixer::new(BED_51, 6, 0), o::SIDE_LEFT)[4], 1.0);
        assert_eq!(alone(&Mixer::new(BED_71, 8, 0), o::SIDE_LEFT)[6], 1.0);
        assert_eq!(alone(&Mixer::new(BED_51, 2, 0), o::FRONT_LEFT)[1], 0.0);
        // A mask with more speakers than channels names the first ones; with fewer, the rest stay silent.
        assert_eq!(alone(&Mixer::new(BED_51, 2, 0x3F), o::FRONT_RIGHT).len(), 2);
        let wide = Mixer::new(BED_51, 8, 0x3F);
        let mut out = vec![0.0; 8];
        sounds(BED_51).for_each(|sound| wide.add(sound, 1.0, &[1.0], &mut out));
        assert_eq!(out[6..], [0.0, 0.0]);
        assert_eq!(Mixer::new(BED_51, 0, 0).channels(), 0);
    }
}
