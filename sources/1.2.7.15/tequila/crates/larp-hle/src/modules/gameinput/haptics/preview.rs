//! Short volume preview for the controller speaker, before the normal gain stage.

#[derive(Default)]
pub(crate) struct Preview {
    remaining: usize,
}

impl Preview {
    const FRAMES: usize = 48 * 95;
    const FADE: usize = 48 * 6;
    const STEP: f32 = std::f32::consts::TAU * 880.0 / 48_000.0;
    const PEAK: f32 = 0.022;

    pub(crate) fn active(&self) -> bool {
        self.remaining != 0
    }

    pub(crate) fn trigger(&mut self) {
        // A held arrow changes the gain on the current sound. Never restart
        // its envelope mid-cycle or queue a second note behind it.
        if !self.active() {
            self.remaining = Self::FRAMES;
        }
    }

    /// At -100 dBFS even the maximum boost leaves the input below -76 dBFS.
    /// Ignore numerical residue but yield to real audio on either channel.
    pub(crate) fn can_render(&self, valid: &[[f32; 2]]) -> bool {
        self.active() && valid.iter().flatten().all(|v| v.abs() <= 1.0e-5)
    }

    /// The rest of the buffer can still hold samples from the previous call.
    pub(crate) fn render(&mut self, pcm: &mut [[f32; 2]], valid: usize) -> usize {
        if !self.can_render(&pcm[..valid]) {
            self.remaining = 0;
            return valid;
        }

        let count = pcm.len().min(self.remaining);
        for frame in &mut pcm[..count] {
            let i = Self::FRAMES - self.remaining;
            let edge = i.min(self.remaining - 1);
            let envelope = if edge < Self::FADE {
                let ramp = edge as f32 * std::f32::consts::FRAC_PI_2 / Self::FADE as f32;
                ramp.sin().powi(2)
            } else {
                1.0
            };
            *frame = [Self::PEAK * envelope * (i as f32 * Self::STEP).sin(); 2];
            self.remaining -= 1;
        }
        valid.max(count)
    }
}

#[cfg(test)]
mod tests {
    use super::Preview;

    #[test]
    fn one_soft_stereo_note_is_bounded_and_fades_at_both_ends() {
        let mut note = Preview::default();
        let mut pcm = vec![[1.0; 2]; 4800];
        assert_eq!(note.render(&mut pcm, 0), 0);
        note.trigger();
        assert_eq!(note.render(&mut pcm, 0), 4560);
        assert!(!note.active());
        assert_eq!(pcm[4560], [1.0; 2]);
        let tone = &pcm[..4560];
        assert_eq!(tone[0], [0.0; 2]);
        assert_eq!(tone[4559], [0.0; 2]);
        assert!(tone[1][0].abs() < 0.000001 && tone[4558][0].abs() < 0.000001);
        assert!(tone.iter().all(|p| p[0] == p[1] && p[0].abs() <= 0.022));
        assert!(tone.iter().any(|p| p[0] > 0.0219));
        let rises = tone
            .windows(2)
            .filter(|p| p[0][0] <= 0.0 && p[1][0] > 0.0)
            .count();
        assert_eq!(rises, 84);
    }

    #[test]
    fn repeated_edits_do_not_restart_extend_or_queue_a_note() {
        let mut whole = vec![[0.0; 2]; 4560];
        let mut note = Preview::default();
        note.trigger();
        assert_eq!(note.render(&mut whole, 0), whole.len());
        let mut parts = vec![[0.0; 2]; 5120];
        for slot in parts.chunks_mut(1024) {
            note.trigger();
            let len = slot.len();
            assert_eq!(note.render(slot, len), len);
        }
        assert_eq!(&parts[..4560], whole.as_slice());
        assert!(parts[4560..].iter().all(|p| *p == [0.0; 2]));
        assert!(!note.active());
        assert_eq!(note.render(&mut parts, 0), 0);
    }

    #[test]
    fn real_audio_cancels_immediately_and_stale_tail_is_ignored() {
        for channel in 0..2 {
            let mut note = Preview::default();
            note.trigger();
            let mut pcm = [[1.0; 2]; 256];
            pcm[..4].fill([-1.0e-12, 1.0e-8]);
            assert_eq!(note.render(&mut pcm, 4), 256);
            assert!(pcm[255][0].abs() <= 0.022);
            pcm.fill([0.0; 2]);
            pcm[98][channel] = -0.0001;
            let original = pcm;
            assert_eq!(note.render(&mut pcm, 99), 99);
            assert_eq!(pcm, original);
            assert!(!note.active());
            assert_eq!(note.render(&mut pcm, 0), 0);
        }
    }
}
