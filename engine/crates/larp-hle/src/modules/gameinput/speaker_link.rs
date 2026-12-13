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

pub(super) struct Speaker {
    wireless: bool,
    len: usize,
    owns: bool,
    encoder: Option<Encoder>,
    retry: Instant,
    packets: u64,
    announced: Instant,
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
            announced: Instant::now(),
        }
    }

    fn transport(&self) -> usize {
        if self.wireless {
            mix::BLUETOOTH
        } else {
            mix::USB
        }
    }

    fn start(&mut self, write: &mut impl FnMut(&[u8]) -> bool) -> bool {
        let Some(msg) = control(self.wireless, self.len, true) else {
            return false;
        };
        if !write(&msg) {
            return false;
        }
        self.packets = 0;
        if self.wireless {
            let Ok(encoder) = Encoder::start() else {
                return false;
            };
            self.encoder = Some(encoder);
            // Defer route selection until the first full audio report succeeds.
            self.announced = Instant::now();
            return true;
        }
        mix::publish_transport(mix::USB)
    }

    pub(super) fn service(&mut self, report: &[u8], mut write: impl FnMut(&[u8]) -> bool) {
        if !mix::can_select(self.transport())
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
            if !self.start(&mut write) {
                tracing::warn!(
                    bluetooth = self.wireless,
                    "VI: DualSense speaker handshake failed, controller effects remain muted"
                );
                self.close(write);
                self.retry = Instant::now() + Duration::from_secs(3);
            }
            return;
        }
        let waiting = self.wireless && self.packets == 0;
        if (!waiting && !mix::playing(self.transport()))
            || (waiting && self.announced.elapsed() >= Duration::from_secs(1))
        {
            self.close(write);
            return;
        }
        self.write_pending(waiting, &mut write);
    }

    fn write_pending(&mut self, waiting: bool, write: &mut impl FnMut(&[u8]) -> bool) {
        let Some(worker) = &self.encoder else {
            return;
        };
        match worker.packets.try_recv() {
            // The input loop may briefly pause while a scene loads. Stale
            // PCM isn't a failed HID write. Let the next fresh packet play.
            Ok(packet) if !waiting && packet.created.elapsed() >= Duration::from_millis(100) => {
                tracing::debug!("VI: discarded stale controller audio");
            }
            Ok(packet) if write(&packet.bytes) => {
                if waiting && !mix::publish_transport(mix::BLUETOOTH) {
                    self.close(write);
                    return;
                }
                self.packets += 1;
                #[cfg(test)]
                if packet.output_peak > 0.000001 {
                    AUDIO_SENT.fetch_add(1, Ordering::Release);
                }
                if packet.output_peak > 0.000001
                    && (self.packets == 2 || self.announced.elapsed() >= Duration::from_secs(5))
                {
                    tracing::info!(
                        packets = self.packets,
                        peak = packet.peak,
                        output_peak = packet.output_peak,
                        gain_db = (20.0 * packet.gain.log10()).round() as i32,
                        "VI: DualSense Bluetooth game audio sent"
                    );
                    self.announced = Instant::now();
                }
            }
            Err(mpsc::TryRecvError::Empty) => (),
            _ => {
                // Retry a transient write quickly once. A repeated handshake
                // failure must not spin or monopolize the input reader.
                let retry = if self.packets > 1 {
                    Duration::from_millis(250)
                } else {
                    Duration::from_secs(3)
                };
                tracing::warn!(
                    retry_ms = retry.as_millis() as u64,
                    "VI: Bluetooth audio unavailable, controller effects remain muted"
                );
                self.close(write);
                self.retry = Instant::now() + retry;
            }
        }
    }

    pub(super) fn close(&mut self, mut write: impl FnMut(&[u8]) -> bool) {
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
        self.close(|_| false);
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
    #[test]
    fn expired_audio_is_discarded_without_a_disconnect_or_a_write() {
        let (send, packets) = mpsc::sync_channel(2);
        let mut speaker = Speaker::new(true, bt::REPORT_BYTES);
        speaker.packets = 10;
        speaker.encoder = Some(Encoder {
            packets,
            stop: Arc::new(AtomicBool::new(false)),
        });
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
        speaker.write_pending(false, &mut |_| true);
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
