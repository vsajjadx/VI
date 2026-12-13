//! DualSense Bluetooth loudspeaker transport. The game supplies 48 kHz stereo
//! frames, with mono Pad duplicated. Only a controller worker may encode them.
//!
//! Protocol references: vsajjadx/shadPS4 64178007 (dualsense_speaker.cpp),
//! vsajjadx/KytyPS5 ca572792 (dualSenseBluetooth.cpp, dualSenseHaptics.cpp)
//! and awalol/DS5Dongle. The packet builder, filtering and tests are native Rust.

use std::time::{Duration, Instant};

use larp_opus::{Error, StereoEncoder};

use super::playstation::crc32;

type Frame = [f32; 2];
pub(super) const FRAMES: usize = 1024;
pub(super) const PERIOD: Duration = Duration::from_nanos(FRAMES as u64 * 1_000_000_000 / 48_000);
pub(super) const REPORT_BYTES: usize = 547;
type Report = [u8; REPORT_BYTES];
const TAPS: usize = 32;

/// Merge the speaker selection into the common DualSense output fields, before
/// the caller computes its HID CRC. Off restores the jack. Preserve independent
/// vibration, trigger, microphone and LED flags in the same report.
pub(super) fn route_speaker(common: &mut [u8], enabled: bool, volume: u8) -> bool {
    if common.len() < 38 {
        return false;
    }
    common[0] |= 0x80; // Audio output path valid
    common[7] &= !0x30;
    if enabled {
        common[0] |= 0x20; // Speaker volume valid
        common[1] |= 0x80; // Second audio control valid
        common[5] = volume.min(100);
        common[7] |= 0x30; // Right channel to speaker
        common[37] = (common[37] & !7) | 2;
    } else {
        common[0] &= !0x20;
        common[1] &= !0x80;
        common[5] = 0;
        common[37] &= !7;
    }
    true
}

fn level(sample: f32, gain: f32) -> f32 {
    let v = sample * gain;
    if v.is_finite() {
        v.clamp(-1.0, 1.0)
    } else {
        0.0
    }
}

/// The device consumes two 480-frame Opus packets over 1024 mixer frames.
/// Its effective sample rate is 45 kHz. A 15-phase windowed sinc gives exactly
/// 960 output frames per report, including across packet and report boundaries.
fn filter_bank() -> [[f32; TAPS]; 15] {
    use std::f64::consts::PI;
    std::array::from_fn(|phase| {
        let mut kernel: [f32; TAPS] = std::array::from_fn(|i| {
            let at = i as f64 - TAPS as f64 * 0.5 - phase as f64 / 15.0;
            let x = PI * at * 0.81;
            let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
            let w = 2.0 * PI * i as f64 / (TAPS - 1) as f64;
            (sinc * (0.42 - 0.5 * w.cos() + 0.08 * (2.0 * w).cos())) as f32
        });
        let sum: f32 = kernel.iter().sum();
        for tap in &mut kernel {
            *tap /= sum;
        }
        kernel
    })
}

fn packet_header(index: u8) -> Report {
    let mut report = [0; REPORT_BYTES];
    let counter = index.wrapping_add(1).wrapping_mul(2);
    report[..12].copy_from_slice(&[
        0x39,
        index << 4,
        0x91,
        6,
        0x7e,
        48,
        48,
        48,
        48,
        counter,
        0xd2,
        64,
    ]);
    report[140..142].copy_from_slice(&[0xd3, StereoEncoder::BYTES as u8]);
    report
}

fn seal(report: &mut Report) {
    let (body, checksum) = report.split_at_mut(REPORT_BYTES - 4);
    checksum.copy_from_slice(&crc32(&[&[0xa2], body]).to_le_bytes());
}

/// State belongs to one open controller. Drop it after a failed HID write or
/// disconnect, so a new connection starts at sequence zero with fresh audio.
pub(super) struct Stream {
    encoder: StereoEncoder,
    history: [Frame; TAPS],
    filters: [[f32; TAPS]; 15],
    index: u8,
    next: Option<Instant>,
}

impl Stream {
    pub(super) fn new() -> Result<Self, Error> {
        Ok(Self {
            encoder: StereoEncoder::new()?,
            history: [[0.0; 2]; TAPS],
            filters: filter_bank(),
            index: 0,
            next: None,
        })
    }

    pub(super) fn ready(&self, now: Instant) -> bool {
        self.next.is_none_or(|t| now >= t)
    }

    pub(super) fn encode(
        &mut self,
        now: Instant,
        audio: &[Frame],
        gain: f32,
    ) -> Result<Report, Error> {
        self.encode_with_haptics(now, audio, gain, &[], 0.0)
    }

    /// Take one 48 kHz slot from each independent source after ready() returns
    /// true. Short buffers are padded with silence. Send an empty slot after
    /// the last active one to drain the filter and Opus lookahead.
    pub(super) fn encode_with_haptics(
        &mut self,
        now: Instant,
        audio: &[Frame],
        gain: f32,
        haptics: &[Frame],
        haptics_gain: f32,
    ) -> Result<Report, Error> {
        let mut report = packet_header(self.index);
        // Haptic actuators take signed stereo bytes at 3 kHz. Average each
        // group of 16 mixer samples, leaving unused channels silent.
        for (pair, block) in report[12..140].chunks_exact_mut(2).zip(haptics.chunks(16)) {
            for ch in 0..2 {
                let sum: f32 = block
                    .iter()
                    .map(|frame| level(frame[ch], haptics_gain))
                    .sum();
                pair[ch] = (sum * (127.0 / 16.0)).round() as i8 as u8;
            }
        }

        let mut input = [[0.0; 2]; TAPS + FRAMES];
        input[..TAPS].copy_from_slice(&self.history);
        for (dst, src) in input[TAPS..].iter_mut().zip(audio) {
            *dst = src.map(|x| level(x, gain));
        }
        for packet in 0..2 {
            let pcm = std::array::from_fn(|frame| {
                let n = packet * StereoEncoder::FRAMES + frame;
                let start = n * 16 / 15;
                let mut mix = [0.0; 2];
                for (src, weight) in input[start..start + TAPS].iter().zip(&self.filters[n % 15]) {
                    mix[0] += src[0] * weight;
                    mix[1] += src[1] * weight;
                }
                mix.map(|value| value.clamp(-1.0, 1.0))
            });
            let offset = 142 + packet * StereoEncoder::BYTES;
            let bytes = &mut report[offset..offset + StereoEncoder::BYTES];
            self.encoder
                .encode(&pcm, bytes.try_into().expect("fixed Opus slot"))?;
        }
        seal(&mut report);
        self.history.copy_from_slice(&input[FRAMES..]);
        self.index = self.index.wrapping_add(1);
        // Keep a steady clock, without a burst of writes after a stall.
        // A fresh burst starts on a new clock, not a half-period catch-up
        // from the last sound several minutes earlier.
        self.next = Some(match self.next {
            Some(due) if now.saturating_duration_since(due) < PERIOD * 4 => {
                (due + PERIOD).max(now + PERIOD / 2)
            }
            _ => now + PERIOD,
        });
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_opus::Decoder;

    #[test]
    fn header_crc_and_both_counters_match_protocol_vectors() {
        let mut report = packet_header(0);
        assert_eq!(
            &report[..12],
            &[0x39, 0, 0x91, 6, 0x7e, 48, 48, 48, 48, 2, 0xd2, 64]
        );
        assert_eq!(&report[140..142], &[0xd3, 200]);
        seal(&mut report);
        // zlib.crc32 on 0xa2 + a header with zero haptic and audio payloads.
        assert_eq!(&report[543..], &[0x08, 0xe1, 0x9f, 0x40]);
        assert_eq!(packet_header(15)[1], 0xf0);
        assert_eq!(packet_header(16)[1], 0);
        assert_eq!(packet_header(127)[9], 0);
        assert_eq!(packet_header(128)[9], 2);
    }

    #[test]
    fn speaker_selection_preserves_triggers_lightbar_and_motors() {
        let mut control = [0; 47];
        control[0] = 0x0f;
        control[1] = 4;
        control[2] = 139;
        control[11] = 64;
        control[44] = 233;
        let original = control;
        assert!(!route_speaker(&mut control[..37], true, 93));
        assert_eq!(control, original);
        assert!(route_speaker(&mut control, true, 93));
        assert_eq!(
            [control[0], control[1], control[5], control[7], control[37]],
            [0xaf, 0x84, 93, 0x30, 2]
        );
        assert!(route_speaker(&mut control, false, 93));
        let mut restore = original;
        restore[0] |= 0x80; // The pad must apply the restored output path.
        assert_eq!(control, restore);
    }

    fn decode(decoder: &mut Decoder, report: &Report) -> [f32; 1920] {
        assert_eq!(report[542], 0);
        assert_eq!(
            &report[543..],
            &crc32(&[&[0xa2], &report[..543]]).to_le_bytes()
        );
        let mut pcm = [0.0; 1920];
        for (in_bytes, out) in report[142..542]
            .chunks_exact(200)
            .zip(pcm.chunks_exact_mut(960))
        {
            assert_eq!(decoder.decode(in_bytes, 480, out), Ok(480));
            assert!(out.iter().all(|v| v.is_finite()));
        }
        pcm
    }

    #[test]
    fn speaker_pitch_and_dual_actuator_isolation_across_reports() {
        let mut stream = Stream::new().unwrap();
        let mut decoder = Decoder::new(48_000, 2).unwrap();
        let start = Instant::now();
        // 20 cycles in each 21.33 ms slot. The controller plays the right channel.
        let audio: [Frame; FRAMES] = std::array::from_fn(|i| {
            let v = (std::f32::consts::TAU * 20.0 * i as f32 / FRAMES as f32).sin();
            [v, v]
        });
        let haptics = [[0.5, -0.5]; FRAMES];
        for i in 0..4 {
            let report = stream
                .encode_with_haptics(start + PERIOD * i, &audio, 0.4, &haptics, 2.0)
                .unwrap();
            assert!(
                report[12..140]
                    .chunks_exact(2)
                    .all(|pair| pair == [127, 129])
            );
            let pcm = decode(&mut decoder, &report);
            if i > 0 {
                let rises = pcm[1..]
                    .windows(3)
                    .step_by(2)
                    .filter(|w| w[0] <= 0.0 && w[2] > 0.0)
                    .count();
                assert!((19..=21).contains(&rises), "positive crossings: {rises}");
            }
        }
    }

    #[test]
    fn boosted_phone_audio_survives_opus_with_limited_loud_peaks() {
        use super::super::haptics::SpeakerLevel;
        let measure = |amplitude: f32, db: f32| {
            let mut level = SpeakerLevel::default();
            let mut stream = Stream::new().unwrap();
            let mut decoder = Decoder::new(48_000, 2).unwrap();
            let start = Instant::now();
            let mut rms = 0.0;
            let mut peak = 0.0f32;
            for i in 0..5 {
                let mut audio: [Frame; FRAMES] = std::array::from_fn(|j| {
                    let v =
                        amplitude * (std::f32::consts::TAU * 20.0 * j as f32 / FRAMES as f32).sin();
                    [v, 0.0] // the speaker listens to the opposite channel
                });
                level.apply(&mut audio, 10f32.powf(db / 20.0));
                let packet = stream.encode(start + PERIOD * i, &audio, 1.0).unwrap();
                assert!(packet[12..140].iter().all(|v| *v == 0));
                let pcm = decode(&mut decoder, &packet);
                if i > 0 {
                    for &sample in pcm[1..].iter().step_by(2) {
                        peak = peak.max(sample.abs());
                        rms += sample * sample;
                    }
                }
            }
            ((rms / 3840.0).sqrt(), peak)
        };
        let quiet = measure(0.057, 6.0);
        let boosted = measure(0.057, 16.0);
        let loud = measure(0.2511, 24.0);
        eprintln!(
            "Decoded right-channel (RMS, peak) +6 {quiet:?} +16 {boosted:?} loud +24 {loud:?}"
        );
        assert!((2.9..3.4).contains(&(boosted.0 / quiet.0)));
        assert!((0.5..0.65).contains(&loud.0) && loud.1 < 1.0);
    }

    #[test]
    fn invalid_or_missing_samples_produce_silence_and_no_haptic_leakage() {
        let mut stream = Stream::new().unwrap();
        let mut decoder = Decoder::new(48_000, 2).unwrap();
        let now = Instant::now();
        let bad = [[f32::NAN, f32::INFINITY]; 64];
        let report = stream.encode(now, &bad, 2.0).unwrap();
        assert!(report[12..140].iter().all(|v| *v == 0));
        assert!(
            decode(&mut decoder, &report)
                .iter()
                .all(|v| v.abs() < 0.001)
        );
        let report = stream
            .encode_with_haptics(now + PERIOD, &[], 1.0, &[[1.0, -1.0]; 16], 1.0)
            .unwrap();
        assert_eq!(&report[12..16], &[127, 129, 0, 0]);
        assert!(
            decode(&mut decoder, &report)
                .iter()
                .all(|v| v.abs() < 0.001)
        );
    }

    #[test]
    fn final_audio_survives_packet_boundary_and_reconnect_starts_silent() {
        let start = Instant::now();
        let mut stream = Stream::new().unwrap();
        let mut decoder = Decoder::new(48_000, 2).unwrap();
        let mut audio = [[0.0; 2]; FRAMES];
        for (i, dst) in audio[FRAMES - 96..].iter_mut().enumerate() {
            *dst = [(std::f32::consts::TAU * i as f32 / 48.0).sin(); 2];
        }
        let report = stream.encode(start, &audio, 0.5).unwrap();
        decode(&mut decoder, &report);
        // Both the resampling filter and the codec retain a short tail.
        let drain = stream.encode(start + PERIOD, &[], 1.0).unwrap();
        assert!(
            decode(&mut decoder, &drain)[1..]
                .iter()
                .step_by(2)
                .any(|v| v.abs() > 0.05)
        );
        let mut fresh = Stream::new().unwrap();
        let report = fresh.encode(start, &[], 1.0).unwrap();
        assert_eq!([report[1], report[9]], [0, 2]);
        let mut receiver = Decoder::new(48_000, 2).unwrap();
        assert!(
            decode(&mut receiver, &report)
                .iter()
                .all(|v| v.abs() < 0.001)
        );
    }

    #[test]
    fn resampler_preserves_dc_and_rejects_high_frequencies_above_device_band() {
        for phase in filter_bank() {
            assert!((phase.iter().sum::<f32>() - 1.0).abs() < 0.00001);
            // 23.625 kHz would fold back into the 45 kHz stream.
            let step = std::f32::consts::TAU * 23_625.0 / 48_000.0;
            let response = |shift: f32| -> f32 {
                phase
                    .iter()
                    .enumerate()
                    .map(|(i, weight)| weight * (step * i as f32 + shift).sin())
                    .sum()
            };
            assert!(response(0.0).hypot(response(std::f32::consts::FRAC_PI_2)) < 0.01);
        }
    }

    #[test]
    fn late_writes_recover_without_bursting_or_drifting() {
        let mut stream = Stream::new().unwrap();
        let start = Instant::now();
        assert!(stream.ready(start));
        let first = stream.encode(start, &[], 1.0).unwrap();
        assert_eq!(first[1], 0);
        assert!(!stream.ready(start + PERIOD - Duration::from_nanos(1)));
        assert!(stream.ready(start + PERIOD));
        let second = stream
            .encode(start + PERIOD + Duration::from_millis(1), &[], 1.0)
            .unwrap();
        assert_eq!([second[1], second[9]], [0x10, 4]);
        assert!(stream.ready(start + PERIOD * 2));
        let late = start + Duration::from_secs(2);
        stream.encode(late, &[], 1.0).unwrap();
        assert!(!stream.ready(late + Duration::from_millis(10)));
        assert!(!stream.ready(late + PERIOD / 2));
        assert!(stream.ready(late + PERIOD));
    }
}
