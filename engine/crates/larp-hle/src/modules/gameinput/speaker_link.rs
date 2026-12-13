//! Single owner for the DualSense speaker. The HID reader is the only writer.
//! Opus runs off the input, audio mixer and rendering threads. One queued packet
//! bounds latency when the adapter is busy. A failed write only pauses playback.
use super::{haptics as mix, playstation::crc32, speaker_bt as bt};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

static WIRED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[cfg(test)]
pub(super) static AUDIO_SENT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static CLAIMED: AtomicBool = AtomicBool::new(false);

fn headphones(report: &[u8], bluetooth: bool) -> Option<bool> {
    let index = match (bluetooth, report.first()) {
        (false, Some(0x01)) => 54,
        (true, Some(0x31)) => 55,
        _ => return None,
    };
    report.get(index).map(|status| status & 1 != 0)
}

/// The audio-only control report leaves motors, LEDs and adaptive triggers
/// untouched. The CRC covers the 78-byte control report, before HID padding.
fn control(bluetooth: bool, len: usize, enable: bool) -> Option<Vec<u8>> {
    let mut msg = vec![0; len];
    let start = if bluetooth {
        if len != bt::REPORT_BYTES {
            return None;
        }
        msg[0] = 0x31;
        msg[2] = 0x10;
        3
    } else {
        if len < 39 {
            return None;
        }
        msg[0] = 0x02;
        1
    };
    if !bt::route_speaker(&mut msg[start..], enable) {
        return None;
    }
    if bluetooth {
        if enable {
            enable_bt(&mut msg, 0);
        } else {
            seal_control(&mut msg);
        }
    }
    Some(msg)
}

fn seal_control(msg: &mut [u8]) {
    let crc = crc32(&[&[0xa2], &msg[..74]]);
    msg[74..78].copy_from_slice(&crc.to_le_bytes());
}

// This is the path for the built-in Bluetooth speaker only. Firmware can
// attenuate the speaker if NoiseCancelEnable is cleared (DS5Dongle #263).
// Do not touch the microphone or the shared power-save/mute validity flag.
fn enable_bt(msg: &mut [u8], stamp: u32) {
    msg[10] |= 8;
    msg[35..39].copy_from_slice(&stamp.to_le_bytes());
    seal_control(msg);
}

// Keep the clock running for a short tail between phone key presses.
// No continuous traffic when the game isn't using the speaker.
const TAIL: u8 = 14;
const IDLE: Duration = Duration::from_millis(180);
const ECHO_BUDGET: Duration = Duration::from_millis(14);

struct Packet {
    resume: bool,
    created: Instant,
    bytes: [u8; bt::REPORT_BYTES],
    peak: f32,
    output_peak: f32,
    gain: f32,
}

struct Encoder {
    packets: mpsc::Receiver<Packet>,
    stop: Arc<AtomicBool>,
}

impl Encoder {
    fn start() -> std::io::Result<Self> {
        let (send, packets) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        std::thread::Builder::new()
            .name("VI DualSense Opus".into())
            .spawn(move || {
                let Ok(mut stream) = bt::Stream::new() else {
                    return;
                };
                let now = Instant::now();
                let Ok(bytes) = stream.encode(now, &[], 0.0) else {
                    return;
                };
                if send
                    .send(Packet {
                        bytes,
                        resume: false,
                        created: now,
                        peak: 0.0,
                        output_peak: 0.0,
                        gain: 0.0,
                    })
                    .is_err()
                {
                    return;
                }
                let mut audio = [[0f32; 2]; bt::FRAMES];
                let mut level = mix::SpeakerLevel::default();
                let mut filled = 0;
                let mut tail = 0;
                let mut last_packet = now;
                let mut since = Instant::now();
                while !done.load(Ordering::Acquire) {
                    let now = Instant::now();
                    if filled < bt::FRAMES {
                        let got = mix::pop_speaker(mix::BLUETOOTH, &mut audio[filled..]);
                        if got > 0 && filled == 0 {
                            since = now;
                        }
                        filled += got;
                    }
                    // Do not truncate short intermittent events (phone keys etc.).
                    let due = filled == bt::FRAMES
                        || (filled > 0 && now.duration_since(since) >= bt::PERIOD);
                    if (!due && !(filled == 0 && tail > 0)) || !stream.ready(now) {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    let frames = &mut audio[..filled];
                    let peak = frames
                        .iter()
                        .flatten()
                        .filter(|v| v.is_finite())
                        .fold(0.0f32, |p, v| p.max(v.abs()));
                    filled = 0;
                    let gain = mix::volume();
                    let output_peak = level.apply(frames, gain);
                    let audible = output_peak > 0.000001;
                    if !audible && tail == 0 {
                        continue;
                    }
                    if audible && now.duration_since(last_packet) >= IDLE {
                        // Repeat the hardware probe's known working wake-up:
                        // select, one quiet Opus slot, then the original PCM.
                        // Never consume or trim the start of a short phone cue.
                        let Ok(bytes) = stream.encode(now, &[], 0.0) else {
                            break;
                        };
                        if send
                            .send(Packet {
                                resume: true,
                                created: now,
                                bytes,
                                peak: 0.0,
                                output_peak: 0.0,
                                gain,
                            })
                            .is_err()
                        {
                            break;
                        }
                        while !done.load(Ordering::Acquire) && !stream.ready(Instant::now()) {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        if done.load(Ordering::Acquire) {
                            break;
                        }
                    }
                    let now = Instant::now();
                    let Ok(bytes) = stream.encode(now, frames, 1.0) else {
                        tracing::warn!("VI: DualSense Opus encoding failed");
                        break;
                    };
                    if send
                        .send(Packet {
                            resume: false,
                            created: now,
                            bytes,
                            peak,
                            output_peak,
                            gain,
                        })
                        .is_err()
                    {
                        break;
                    }
                    last_packet = now;
                    tail = if audible {
                        TAIL
                    } else {
                        tail.saturating_sub(1)
                    };
                }
            })?;
        Ok(Self { packets, stop })
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WriteError {
    Transient(u32),
    Failed(u32),
    Short(u32),
    Encoder,
    Unsupported,
}

type Delivery = Result<(), WriteError>;

fn due(last: &mut Option<Instant>, now: Instant) -> bool {
    if last.is_some_and(|t| now.duration_since(t) < Duration::from_secs(5)) {
        return false;
    }
    *last = Some(now);
    true
}

pub(super) struct Speaker {
    wireless: bool,
    len: usize,
    owns: bool,
    encoder: Option<Encoder>,
    retry: Instant,
    packets: u64,
    started: Instant,
    pending: Option<Packet>,
    retried: bool,
    wake_retry: bool,
    motors: [u8; 2],
    restore: bool,
    gain: u32,
    refresh_at: Option<Instant>,
    route_pending: Option<(u32, Instant)>,
    route_counter: u32,
    route_confirmed: bool,
    route_log: Option<Instant>,
    success_log: Option<Instant>,
    failure_log: Option<Instant>,
}

impl Speaker {
    pub(super) fn new(wireless: bool, len: usize) -> Self {
        if !wireless {
            WIRED.fetch_add(1, Ordering::AcqRel);
        }
        Self {
            wireless,
            len,
            owns: false,
            encoder: None,
            retry: Instant::now(),
            packets: 0,
            started: Instant::now(),
            pending: None,
            retried: false,
            wake_retry: false,
            motors: [0; 2],
            restore: false,
            gain: 0,
            refresh_at: None,
            route_pending: None,
            route_counter: 0,
            route_confirmed: false,
            route_log: None,
            success_log: None,
            failure_log: None,
        }
    }

    fn transport(&self) -> usize {
        if self.wireless {
            mix::BLUETOOTH
        } else {
            mix::USB
        }
    }

    fn start(&mut self, write: &mut impl FnMut(&[u8]) -> Delivery) -> Delivery {
        self.packets = 0;
        self.route_pending = None;
        self.route_confirmed = false;
        self.gain = mix::volume().to_bits();
        self.refresh_at = None;
        self.retried = false;
        self.wake_retry = false;
        let mut msg = control(self.wireless, self.len, true).ok_or(WriteError::Unsupported)?;
        self.keep_rumble(&mut msg);
        write(&msg)?;
        if self.wireless {
            self.encoder = Some(Encoder::start().map_err(|_| WriteError::Encoder)?);
            // Defer route selection until the first full audio report succeeds.
            self.started = Instant::now();
        } else if !mix::publish_transport(mix::USB) {
            return Err(WriteError::Unsupported);
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn service(&mut self, report: &[u8], mut write: impl FnMut(&[u8]) -> bool) {
        self.service_io(report, |msg| {
            write(msg).then_some(()).ok_or(WriteError::Failed(0))
        });
    }

    pub(super) fn service_io(&mut self, report: &[u8], mut write: impl FnMut(&[u8]) -> Delivery) {
        if self.restore
            || !mix::can_select(self.transport())
            || (!self.wireless && WIRED.load(Ordering::Acquire) != 1)
            || headphones(report, self.wireless) == Some(true)
        {
            self.close(write);
            return;
        }
        if headphones(report, self.wireless).is_none() {
            return;
        }
        if !self.owns {
            if Instant::now() < self.retry || CLAIMED.swap(true, Ordering::AcqRel) {
                return;
            }
            self.owns = true;
            if let Err(error) = self.start(&mut write) {
                self.suspend(error);
            }
            return;
        }
        let waiting = self.wireless && self.packets == 0;
        if (!waiting && !mix::playing(self.transport()))
            || (waiting && self.started.elapsed() >= Duration::from_secs(1))
        {
            self.close(write);
            return;
        }
        if self.route_pending.is_some() && self.wait_echo(report, Instant::now()) {
            return;
        }
        if self.wireless
            && !waiting
            && self.pending.is_none()
            && self.refresh_gain(mix::volume(), Instant::now(), &mut write)
        {
            return;
        }
        self.write_pending(waiting, &mut write);
    }

    pub(super) fn owns_bluetooth(&self) -> bool {
        self.wireless && self.owns && !self.restore && self.encoder.is_some()
    }

    // Controller effects share the same 0x31 report. Reapply the speaker
    // fields only for the owner. Never omit an explicit stop of running motors.
    pub(super) fn merge_effects(&self, msg: &mut [u8], stopping: bool) {
        if !self.owns_bluetooth() || msg.len() != bt::REPORT_BYTES || msg[..3] != [0x31, 0, 0x10] {
            return;
        }
        if !stopping && msg[5] == 0 && msg[6] == 0 {
            msg[3] &= !3;
        }
        bt::route_speaker(&mut msg[3..], true);
        enable_bt(msg, self.route_pending.map_or(0, |(tag, _)| tag));
    }

    /// A control-only 0x31 report must not stop motors while an unchanged
    /// rumble is playing. Track only confirmed sends, including explicit stops.
    pub(super) fn note_effects(&mut self, msg: &[u8]) {
        if self.wireless && msg.len() >= 7 && msg[0] == 0x31 {
            self.motors.copy_from_slice(&msg[5..7]);
        }
    }

    fn keep_rumble(&self, msg: &mut [u8]) {
        if self.wireless && self.motors != [0; 2] {
            msg[3] |= 3;
            msg[5..7].copy_from_slice(&self.motors);
            seal_control(msg);
        }
    }

    fn select_route(&mut self, write: &mut impl FnMut(&[u8]) -> Delivery) -> Delivery {
        let mut msg = control(true, self.len, true).ok_or(WriteError::Unsupported)?;
        // HostTimestamp (output common offset 32) is mirrored by the pad in
        // input common offset 43. Ignore any echo from a previous selection.
        self.route_counter = self.route_counter.wrapping_add(1);
        let tag = 0x56490000 | (self.route_counter & 0xffff);
        self.keep_rumble(&mut msg);
        enable_bt(&mut msg, tag);
        self.route_confirmed = false;
        write(&msg)?;
        self.route_pending = Some((tag, Instant::now()));
        Ok(())
    }

    // Only defer the queued packet. This HID reader continues servicing every
    // input report, and devices without a timestamp echo can still play.
    fn wait_echo(&mut self, report: &[u8], now: Instant) -> bool {
        let Some((tag, start)) = self.route_pending else {
            return false;
        };
        let echoed = report.first() == Some(&0x31)
            && report.get(45..49) == Some(tag.to_le_bytes().as_slice());
        let elapsed = now.saturating_duration_since(start);
        if !echoed && elapsed < ECHO_BUDGET {
            return true;
        }
        self.route_confirmed = echoed;
        self.route_pending = None;
        if due(&mut self.route_log, now) {
            let battery = report.get(54).copied().unwrap_or(0xff);
            eprintln!(
                "VI: DualSense Bluetooth route echo={echoed} wait_us={} battery_level={} power_state={}",
                elapsed.as_micros(),
                battery & 15,
                battery >> 4
            );
        }
        false
    }

    /// Reassert the speaker path after an F1 volume adjustment. Keep the
    /// existing encoder, counters and mixer route intact. Holding an arrow
    /// coalesces changes and never writes an enable report on every step.
    fn refresh_gain(
        &mut self,
        gain: f32,
        now: Instant,
        write: &mut impl FnMut(&[u8]) -> Delivery,
    ) -> bool {
        if self.gain != gain.to_bits() {
            self.gain = gain.to_bits();
            self.refresh_at = Some(now + Duration::from_millis(220));
        }
        if !self.refresh_at.is_some_and(|at| now >= at) {
            return false;
        }
        self.refresh_at = None;
        match self.select_route(write) {
            Ok(()) => eprintln!(
                "VI: DualSense Bluetooth volume applied gain_db={}",
                (20.0 * gain.log10()).round() as i32
            ),
            Err(error) => self.log_error(error, "speaker selection refresh failed"),
        }
        true
    }

    fn log_error(&mut self, error: WriteError, action: &str) {
        if due(&mut self.failure_log, Instant::now()) {
            let code = match error {
                WriteError::Transient(code) | WriteError::Failed(code) => code,
                _ => 0,
            };
            eprintln!(
                "VI: DualSense audio {action} wireless={} packets={} win32={code} error={error:?}",
                self.wireless, self.packets
            );
        }
    }

    fn suspend(&mut self, error: WriteError) {
        self.log_error(error, "paused");
        let quick = self.packets != 0 || matches!(error, WriteError::Transient(_));
        self.retry = Instant::now()
            + if quick {
                Duration::from_millis(250)
            } else {
                Duration::from_secs(3)
            };
        self.pending = None;
        self.encoder = None;
        if self.owns {
            // Keep exclusive routing. Restore the jack on the next poll,
            // never a second timed write on the failed poll.
            mix::publish_transport(0);
            self.restore = true;
        }
    }

    fn write_pending(&mut self, waiting: bool, write: &mut impl FnMut(&[u8]) -> Delivery) {
        let Some(worker) = &self.encoder else {
            return;
        };
        let mut packet = match self.pending.take() {
            // Retry the identical report and sequence before the next packet.
            // If it is already a full slot old, prefer the next fresh packet.
            Some(p) if p.resume || !self.retried || p.created.elapsed() < bt::PERIOD => p,
            _ => match worker.packets.try_recv() {
                Ok(p) => p,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => return self.suspend(WriteError::Encoder),
            },
        };
        // A delayed input poll is not a failed write.
        if !waiting && packet.created.elapsed() >= Duration::from_millis(100) {
            self.wake_retry = false;
            self.retried = false;
            return;
        }
        if packet.resume {
            let retry = match self.select_route(write) {
                Ok(()) => false,
                Err(error) => {
                    self.log_error(error, "speaker wake failed");
                    !self.wake_retry && matches!(error, WriteError::Transient(_))
                }
            };
            packet.resume = retry;
            self.wake_retry = retry;
            self.pending = Some(packet);
            return;
        }
        if let Err(error) = write(&packet.bytes) {
            if !waiting && !self.retried && matches!(error, WriteError::Transient(_)) {
                self.log_error(error, "transient write");
                self.retried = true;
                if packet.created.elapsed() < bt::PERIOD {
                    self.pending = Some(packet);
                }
                return;
            }
            self.suspend(error);
            return;
        }
        if waiting && !mix::publish_transport(mix::BLUETOOTH) {
            self.suspend(WriteError::Unsupported);
            return;
        }
        self.retried = false;
        self.packets += 1;
        if packet.output_peak > 0.000001 {
            #[cfg(test)]
            AUDIO_SENT.fetch_add(1, Ordering::Release);
            if due(&mut self.success_log, Instant::now()) {
                let db = (20.0 * packet.gain.log10()).round() as i32;
                eprintln!(
                    "VI: DualSense Bluetooth game audio sent packets={} peak={:.5} output_peak={:.5} gain_db={db} route_echo={}",
                    self.packets, packet.peak, packet.output_peak, self.route_confirmed,
                );
            }
        }
    }

    pub(super) fn close(&mut self, mut write: impl FnMut(&[u8]) -> Delivery) {
        self.pending = None;
        self.route_pending = None;
        self.restore = false;
        self.retried = false;
        if self.owns {
            mix::publish_transport(0);
            self.encoder = None;
            if let Some(mut msg) = control(self.wireless, self.len, false) {
                self.keep_rumble(&mut msg);
                let _ = write(&msg);
            }
            self.owns = false;
            CLAIMED.store(false, Ordering::Release);
        }
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.close(|_| Ok(()));
        if !self.wireless {
            WIRED.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_full_dualsense_status_can_enable_the_speaker() {
        let mut usb = [0u8; 64];
        usb[0] = 1;
        assert_eq!(headphones(&usb, false), Some(false));
        usb[54] = 1;
        assert_eq!(headphones(&usb, false), Some(true));
        assert_eq!(headphones(&usb[..54], false), None);
        let mut b = [0u8; 78];
        b[0] = 0x31;
        b[55] = 3;
        assert_eq!(headphones(&b, true), Some(true));
        b[0] = 1;
        assert_eq!(headphones(&b, true), None);
    }
    fn mock_stream() -> (Speaker, mpsc::SyncSender<Packet>) {
        let (send, packets) = mpsc::sync_channel(2);
        let mut speaker = Speaker::new(true, bt::REPORT_BYTES);
        speaker.packets = 10;
        speaker.encoder = Some(Encoder {
            packets,
            stop: Arc::new(AtomicBool::new(false)),
        });
        (speaker, send)
    }

    fn packet(id: u8) -> Packet {
        let mut bytes = [0; bt::REPORT_BYTES];
        bytes[..2].copy_from_slice(&[0x39, id]);
        Packet {
            resume: false,
            // Keep this synthetic packet fresh even if the test is preempted.
            created: Instant::now() + Duration::from_secs(10),
            bytes,
            peak: 0.1,
            output_peak: 0.0,
            gain: 1.0,
        }
    }

    #[test]
    fn idle_resume_selects_and_waits_for_the_correct_echo_without_losing_first_packet() {
        let (mut link, send) = mock_stream();
        link.owns = true;
        let mut first = packet(0xb0);
        first.resume = true;
        send.send(first).unwrap();
        send.send(packet(0xc0)).unwrap();
        let mut data = Vec::new();
        link.write_pending(false, &mut |buf| {
            data.push(buf.to_vec());
            Ok(())
        });
        assert_eq!(data.len(), 1);
        let control = &data[0];
        assert_eq!([control[0], control[8], control[10]], [0x31, 100, 0x38]);
        let tag = &control[35..39];
        assert_ne!(tag, &[0; 4]);
        assert_eq!(
            &control[74..78],
            &crc32(&[&[0xa2], &control[..74]]).to_le_bytes()
        );
        let mut input = [0; 78];
        input[0] = 0x31;
        let now = link.route_pending.unwrap().1;
        assert!(link.wait_echo(&input, now));
        assert!(link.wait_echo(&input[..10], now));
        input[45..49].copy_from_slice(tag);
        assert!(!link.wait_echo(&input, now + Duration::from_millis(6)));
        assert!(link.route_pending.is_none());
        for expected in [0xb0, 0xc0] {
            link.write_pending(false, &mut |buf| {
                assert_eq!(&buf[..2], &[0x39, expected]);
                Ok(())
            });
        }
        assert_eq!(link.packets, 12);
        link.owns = false;
    }

    #[test]
    fn missing_echo_does_not_block_audio_or_require_a_disconnect() {
        let (mut link, send) = mock_stream();
        let mut resume = packet(0x20);
        resume.resume = true;
        send.send(resume).unwrap();
        link.write_pending(false, &mut |m| {
            assert_eq!(m[0], 0x31);
            Ok(())
        });
        let start = link.route_pending.unwrap().1;
        assert!(!link.wait_echo(&[0; 78], start + Duration::from_millis(17)));
        assert!(link.route_pending.is_none());
        link.write_pending(false, &mut |m| {
            assert_eq!(m[0], 0x39);
            Ok(())
        });
        assert_eq!(link.packets, 11);
        assert!(link.encoder.is_some());
    }

    #[test]
    fn failed_rearm_never_drops_or_reorders_the_first_sound() {
        let (mut link, send) = mock_stream();
        let mut p = packet(0x70);
        p.resume = true;
        p.created = Instant::now() - Duration::from_millis(30);
        send.send(p).unwrap();
        send.send(packet(0x80)).unwrap();
        link.write_pending(false, &mut |m| {
            assert_eq!(m[0], 0x31);
            Err(WriteError::Transient(995))
        });
        assert!(link.route_pending.is_none());
        link.write_pending(false, &mut |m| {
            assert_eq!(m[0], 0x31);
            Err(WriteError::Transient(995))
        });
        assert!(!link.retried);
        assert!(!link.wake_retry);
        for id in [0x70, 0x80] {
            link.write_pending(false, &mut |m| {
                assert_eq!(&m[..2], &[0x39, id]);
                Ok(())
            });
        }
        assert!(link.encoder.is_some());
    }

    #[test]
    fn bluetooth_effects_keep_audio_and_preserve_lightbar_triggers_and_motor_stop() {
        let (mut link, _send) = mock_stream();
        let mut effects = [0; bt::REPORT_BYTES];
        effects[..7].copy_from_slice(&[0x31, 0, 0x10, 0x0f, 0x04, 57, 79]);
        effects[13] = 5;
        effects[24] = 2;
        effects[47..50].copy_from_slice(&[59, 38, 77]);
        let orig = effects;
        link.merge_effects(&mut effects, false);
        assert_eq!(effects, orig);
        link.owns = true;
        link.merge_effects(&mut effects, false);
        assert_eq!(&effects[3..7], &[0xaf, 0x84, 57, 79]);
        assert_eq!([effects[8], effects[10], effects[40]], [100, 56, 2]);
        assert_eq!(&effects[13..35], &orig[13..35]);
        assert_eq!(&effects[47..50], &orig[47..50]);
        assert_eq!(
            &effects[74..78],
            &crc32(&[&[0xa2], &effects[..74]]).to_le_bytes()
        );
        link.note_effects(&effects);
        link.select_route(&mut |m| {
            assert_eq!(m[3] & 3, 3);
            assert_eq!(&m[5..7], &[57, 79]);
            assert_eq!(&m[74..78], &crc32(&[&[0xa2], &m[..74]]).to_le_bytes());
            Ok(())
        })
        .unwrap();
        effects[5..7].fill(0);
        link.merge_effects(&mut effects, true);
        assert_eq!(effects[3] & 3, 3);
        link.note_effects(&effects);
        link.select_route(&mut |m| {
            assert_eq!(m[3] & 3, 0);
            assert_eq!(&m[5..7], &[0, 0]);
            Ok(())
        })
        .unwrap();
        link.merge_effects(&mut effects, false);
        assert_eq!(effects[3], 0xac);
        assert_eq!(
            &effects[74..78],
            &crc32(&[&[0xa2], &effects[..74]]).to_le_bytes()
        );
        link.owns = false;
    }

    #[test]
    fn raising_to_max_reasserts_route_once_and_preserves_live_audio() {
        let (mut link, send) = mock_stream();
        send.send(packet(0x20)).unwrap();
        let now = Instant::now();
        for db in 16..=24 {
            let at = now + Duration::from_millis((db - 16) * 70);
            assert!(
                !link.refresh_gain(10.0_f32.powf(db as f32 / 20.0), at, &mut |_| panic!(
                    "unexpected write"
                ))
            );
        }
        let max = 10.0_f32.powf(24.0 / 20.0);
        let later = now + Duration::from_secs(1);
        assert!(link.refresh_gain(max, later, &mut |buf| {
            assert_eq!(buf[0], 0x31);
            assert_eq!(buf[8], 100);
            assert_eq!(buf[10] & 0x30, 0x30);
            Ok(())
        }));
        assert!(!link.refresh_gain(max, later, &mut |_| panic!("duplicate refresh")));
        link.write_pending(false, &mut |buf| {
            assert_eq!(&buf[..2], &[0x39, 0x20]);
            Ok(())
        });
        assert_eq!(link.packets, 11);
        assert!(link.encoder.is_some());
    }

    #[test]
    fn one_aborted_packet_retries_before_the_next_sequence() {
        let (mut link, send) = mock_stream();
        send.send(packet(0x20)).unwrap();
        send.send(packet(0x30)).unwrap();
        let mut seen = Vec::new();
        link.write_pending(false, &mut |buf| {
            seen.push(buf[1]);
            Err(WriteError::Transient(995))
        });
        assert_eq!(seen, [0x20]);
        assert_eq!(link.packets, 10);
        assert!(link.encoder.is_some());
        for _ in 0..2 {
            link.write_pending(false, &mut |buf| {
                seen.push(buf[1]);
                Ok(())
            });
        }
        assert_eq!(seen, [0x20, 0x20, 0x30]);
        assert_eq!(link.packets, 12);
        assert!(!link.retried);
        assert!(link.pending.is_none());
    }

    #[test]
    fn expired_retry_is_skipped_without_a_write_burst() {
        let (mut link, send) = mock_stream();
        link.pending = Some(Packet {
            created: Instant::now() - bt::PERIOD,
            ..packet(0x10)
        });
        link.retried = true;
        send.send(packet(0x20)).unwrap();
        let mut writes = 0;
        link.write_pending(false, &mut |data| {
            writes += 1;
            assert_eq!(data[1], 0x20);
            Ok(())
        });
        assert_eq!(writes, 1);
        assert_eq!(link.packets, 11);
        assert!(link.pending.is_none());
        assert!(!link.retried);
    }

    #[test]
    fn repeated_abort_stops_retries_and_uses_short_reconnect() {
        let (mut link, send) = mock_stream();
        send.send(packet(0x10)).unwrap();
        let mut writes = 0;
        for _ in 0..2 {
            link.write_pending(false, &mut |_| {
                writes += 1;
                Err(WriteError::Transient(995))
            });
        }
        assert_eq!(writes, 2);
        assert!(link.encoder.is_none());
        assert!(link.pending.is_none());
        assert!(link.retry <= Instant::now() + Duration::from_millis(250));
    }

    #[test]
    fn no_replay_for_short_writes_device_removal_or_handshake() {
        for (error, waiting) in [
            (WriteError::Short(155), false),
            (WriteError::Failed(1167), false),
            (WriteError::Transient(995), true),
        ] {
            let (mut link, send) = mock_stream();
            if waiting {
                link.packets = 0;
            }
            send.send(packet(0x10)).unwrap();
            link.write_pending(waiting, &mut |_| Err(error));
            assert!(link.encoder.is_none());
            assert!(link.pending.is_none());
            assert!(link.retry <= Instant::now() + Duration::from_millis(250));
        }
    }

    #[test]
    fn diagnostic_interval_survives_multiple_failures() {
        let now = Instant::now();
        let mut last = None;
        assert!(due(&mut last, now));
        assert!(!due(&mut last, now + Duration::from_millis(4999)));
        assert!(due(&mut last, now + Duration::from_secs(5)));
    }

    #[test]
    fn expired_audio_is_discarded_without_a_disconnect_or_a_write() {
        let (mut speaker, send) = mock_stream();
        for age in [120, 0] {
            send.send(Packet {
                resume: false,
                created: Instant::now() - Duration::from_millis(age),
                bytes: [0; bt::REPORT_BYTES],
                peak: 0.1,
                output_peak: 0.0,
                gain: 0.0,
            })
            .unwrap();
        }
        speaker.write_pending(false, &mut |_| panic!("sent stale audio"));
        assert_eq!(speaker.packets, 10);
        assert!(speaker.encoder.is_some());
        speaker.write_pending(false, &mut |_| Ok(()));
        assert_eq!(speaker.packets, 11);
        speaker.write_pending(false, &mut |_| panic!("wrote from empty queue"));
        assert_eq!(speaker.packets, 11);
    }

    #[test]
    fn output_path_is_audio_only_and_crc_precedes_hid_padding() {
        for enable in [false, true] {
            let usb = control(false, 48, enable).unwrap();
            let b = control(true, 547, enable).unwrap();
            assert_eq!(usb[0], 2);
            assert_eq!(&b[..3], &[0x31, 0, 0x10]);
            let mut expected_bt = usb[1..].to_vec();
            if enable {
                expected_bt[7] |= 8;
            }
            assert_eq!(expected_bt, &b[3..50]);
            assert_eq!(b[4] & 2, 0);
            assert_eq!(usb[1] & 15, 0);
            assert_eq!(usb[8], if enable { 0x30 } else { 0 });
            assert_eq!(&b[74..78], &crc32(&[&[0xa2], &b[..74]]).to_le_bytes());
            assert!(b[78..].iter().all(|v| *v == 0));
        }
        assert!(control(true, 78, true).is_none());
        assert!(control(false, 32, true).is_none());
    }
}
