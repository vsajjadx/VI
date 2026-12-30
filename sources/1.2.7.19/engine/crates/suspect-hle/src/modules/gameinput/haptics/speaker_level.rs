//! The built-in speaker plays only one channel. Fold both Pad inputs down and
//! apply gain once on the output worker, away from the title mixer and motors.
//! Use the PCM already buffered for delivery. No additional output queue.
const LIMIT: f32 = 0.84;
const BLOCK: usize = 256;
const RECOVER: f32 = 1.0 / 4800.0; // ~100 ms at 48 kHz

pub(crate) struct SpeakerLevel {
    attenuation: f32,
    last: Option<std::time::Instant>,
}

impl Default for SpeakerLevel {
    fn default() -> Self {
        Self {
            attenuation: 1.0,
            last: None,
        }
    }
}

fn clean(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-2.0, 2.0)
    } else {
        0.0
    }
}

// The controller accepts whole speaker steps up to 100. Put half of the
// attenuation on the pad and leave the fractional step after the limiter.
// This keeps full scale at +24 and lets even a limited cue change on each
// click. Hardware dB is a nominal mapping, not a sound-pressure calibration.
pub(crate) fn hardware_volume(db: i32) -> u8 {
    let relative = db.clamp(super::SPEAKER_MIN_DB, super::SPEAKER_MAX_DB) - super::SPEAKER_MAX_DB;
    (100 + relative / 2) as u8
}

impl SpeakerLevel {
    pub(crate) fn apply_live(&mut self, pcm: &mut [[f32; 2]], db: i32) -> f32 {
        let db = db.clamp(super::SPEAKER_MIN_DB, super::SPEAKER_MAX_DB);
        let half = (db - super::SPEAKER_MAX_DB) as f32 * 0.5;
        let pre = 10.0_f32.powf((super::SPEAKER_MAX_DB as f32 + half) / 20.0);
        let post = 10.0_f32.powf(half.fract() / 20.0);
        self.process(pcm, pre, post)
    }

    pub(crate) fn apply(&mut self, pcm: &mut [[f32; 2]], gain: f32) -> f32 {
        self.process(pcm, gain, 1.0)
    }

    /// Returns the actual pre-codec peak for the diagnostic log.
    fn process(&mut self, pcm: &mut [[f32; 2]], gain: f32, post: f32) -> f32 {
        if !(gain.is_finite() && gain > 0.0) {
            pcm.fill([0.0; 2]);
            *self = Self::default();
            return 0.0;
        }
        if pcm.is_empty() {
            return 0.0;
        }
        let now = std::time::Instant::now();
        if self
            .last
            .replace(now)
            .is_some_and(|last| now.duration_since(last) >= std::time::Duration::from_millis(400))
        {
            // The Pad group is intermittent. Missing buffers are also silence.
            self.attenuation = 1.0;
        }
        let mut output_peak = 0.0f32;
        for block in pcm.chunks_mut(BLOCK) {
            let (mut left, mut right, mut mid) = (0.0f32, 0.0f32, 0.0f32);
            for frame in &mut *block {
                *frame = frame.map(clean);
                left = left.max(frame[0].abs());
                right = right.max(frame[1].abs());
                mid = mid.max(((frame[0] + frame[1]) * 0.5).abs());
            }
            // Keep duplicated mono at unity. Preserve single-channel cues and
            // avoid nulling a phase-inverted pair in the mono speaker.
            let (l, r, peak) = if right <= left * 0.001 {
                (1.0, 0.0, left)
            } else if left <= right * 0.001 || mid < 0.25 * left.max(right) {
                (0.0, 1.0, right)
            } else {
                (0.5, 0.5, mid)
            };
            // Attack before the loud sample. A short hold over the whole mixer
            // block prevents gain changes from reshaping individual peaks.
            let ceiling = LIMIT / (peak * gain).max(LIMIT);
            self.attenuation = self.attenuation.min(ceiling);
            for frame in block {
                self.attenuation += (ceiling - self.attenuation) * RECOVER;
                let sample = (frame[0] * l + frame[1] * r) * (gain * self.attenuation) * post;
                *frame = [sample; 2];
                output_peak = output_peak.max(sample.abs());
            }
        }
        output_peak
    }
}

#[cfg(test)]
mod tests {
    use super::super::speaker_scale;
    use super::*;

    #[test]
    fn live_steps_are_monotonic_even_through_the_limiter_without_double_attenuation() {
        for input in [0.02, 0.05417, 0.2511, 0.95] {
            let mut last = 0.0;
            let mut level = SpeakerLevel::default();
            for db in -30..=24 {
                let hw = hardware_volume(db);
                assert!((73..=100).contains(&hw));
                let peak = level.apply_live(&mut [[input; 2]; 256], db);
                let combined = peak * speaker_scale(hw as i32 - 100);
                assert!(peak <= LIMIT + 1e-5 && combined > last, "{input} at {db}");
                if input == 0.02 {
                    assert!((combined - input * speaker_scale(db)).abs() < 1e-5);
                }
                if db == 24 {
                    assert_eq!(hw, 100);
                    assert!((peak - (input * speaker_scale(db)).min(LIMIT)).abs() < 1e-5);
                }
                last = combined;
            }
        }
    }

    #[test]
    fn quiet_effects_get_the_requested_boost_on_both_transports() {
        for db in -30..=24 {
            for pair in [[0.04, 0.04], [0.04, 0.0], [0.0, 0.04], [-0.04, 0.04]] {
                let mut pcm = [pair; 1024];
                let peak = SpeakerLevel::default().apply(&mut pcm, speaker_scale(db));
                assert!((peak - 0.04 * 10f32.powf(db as f32 / 20.0)).abs() < 1e-6);
                assert!(pcm.iter().all(|v| *v == [peak; 2]));
            }
        }
    }

    #[test]
    fn transients_are_limited_without_flat_tops_and_quiet_audio_recovers() {
        let mut level = SpeakerLevel::default();
        let mut input = [[0.01; 2]; 1024];
        input[254] = [-0.5; 2];
        input[255] = [1.0; 2];
        let gain = speaker_scale(24);
        let peak = level.apply(&mut input, gain);
        assert!((peak - LIMIT).abs() < 1e-5);
        assert_eq!(input[254][1], -0.5 * input[255][1]);
        assert!((input[256][1] - input[253][1]).abs() < 0.0001);
        let mut quiet = [[0.01; 2]; 24000];
        level.apply(&mut quiet, gain);
        assert!(quiet.windows(2).all(|p| p[0][1] <= p[1][1]));
        assert!(quiet.last().unwrap()[1] > 0.99 * 0.01 * gain);
    }

    #[test]
    fn idle_transport_and_a_nearly_silent_channel_preserve_the_next_cue() {
        let mut level = SpeakerLevel::default();
        let gain = speaker_scale(16);
        level.apply(&mut [[0.98; 2]; 64], gain);
        level.last = Some(std::time::Instant::now() - std::time::Duration::from_millis(500));
        level.apply(&mut [], gain);
        let mut cue = [[0.057, 1e-8]; 96];
        let peak = level.apply(&mut cue, gain);
        assert!((peak - gain * 0.057).abs() < 1e-5);
        assert_eq!(cue[0], [peak; 2]);
    }

    #[test]
    fn silence_mute_and_invalid_inputs_stay_silent() {
        let mut level = SpeakerLevel::default();
        let mut bad = [[f32::NAN, f32::INFINITY], [0.0; 2]];
        assert_eq!(level.apply(&mut bad, speaker_scale(24)), 0.0);
        assert_eq!(bad, [[0.0; 2]; 2]);
        for gain in [f32::NAN, 0.0, -1.0, f32::INFINITY] {
            let mut pcm = [[0.1, -0.1]; 31];
            assert_eq!(level.apply(&mut pcm, gain), 0.0);
            assert_eq!(pcm, [[0.0; 2]; 31]);
        }
    }
}
