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
        let crc = crc32(&[&[0xa2], &msg[..74]]);
        msg[74..78].copy_from_slice(&crc.to_le_bytes());
    }
    Some(msg)
}

struct Packet {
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
                let mut flush = false;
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
                    if (!due && !(filled == 0 && flush)) || !stream.ready(now) {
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
                    if !audible && !flush {
                        continue;
                    }
                    let Ok(bytes) = stream.encode(now, frames, 1.0) else {
                        tracing::warn!("VI: DualSense Opus encoding failed");
                        break;
                    };
                    if send
                        .send(Packet {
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
                    flush = audible;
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
    restore: bool,
    gain: u32,
    refresh_at: Option<Instant>,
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
            restore: false,
            gain: 0,
            refresh_at: None,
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
        self.gain = mix::volume().to_bits();
        self.refresh_at = None;
        self.retried = false;
        let msg = control(self.wireless, self.len, true).ok_or(WriteError::Unsupported)?;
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
        if self.wireless
            && !waiting
            && self.pending.is_none()
            && self.refresh_gain(mix::volume(), Instant::now(), &mut write)
        {
            return;
        }
        self.write_pending(waiting, &mut write);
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
        let Some(msg) = control(true, self.len, true) else {
            return false;
        };
        match write(&msg) {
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
        let packet = match self.pending.take() {
            // Retry the identical report and sequence before the next packet.
            // If it is already a full slot old, prefer the next fresh packet.
            Some(p) if p.created.elapsed() < bt::PERIOD => p,
            _ => match worker.packets.try_recv() {
                Ok(p) => p,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => return self.suspend(WriteError::Encoder),
            },
        };
        // A delayed input poll is not a failed write.
        if !waiting && packet.created.elapsed() >= Duration::from_millis(100) {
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
                    "VI: DualSense Bluetooth game audio sent packets={} peak={:.5} output_peak={:.5} gain_db={db}",
                    self.packets, packet.peak, packet.output_peak,
                );
            }
        }
    }

    pub(super) fn close(&mut self, mut write: impl FnMut(&[u8]) -> Delivery) {
        self.pending = None;
        self.restore = false;
        self.retried = false;
        if self.owns {
            mix::publish_transport(0);
            self.encoder = None;
            if let Some(msg) = control(self.wireless, self.len, false) {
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
            // Keep this synthetic packet fresh even if the test is preempted.
            created: Instant::now() + Duration::from_secs(10),
            bytes,
            peak: 0.1,
            output_peak: 0.0,
            gain: 1.0,
        }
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
            assert_eq!(&usb[1..], &b[3..50]);
            assert_eq!(usb[1] & 15, 0);
            assert_eq!(usb[8], if enable { 0x30 } else { 0 });
            assert_eq!(&b[74..78], &crc32(&[&[0xa2], &b[..74]]).to_le_bytes());
            assert!(b[78..].iter().all(|v| *v == 0));
        }
        assert!(control(true, 78, true).is_none());
        assert!(control(false, 32, true).is_none());
    }
}
