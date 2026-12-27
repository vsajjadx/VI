use super::super::speaker_link::Speaker;
use super::*;
use std::time::{Duration, Instant};

#[test]
#[ignore = "run alone with exclusive controller globals, no title or physical devices"]
fn bluetooth_live_gain_during_continuous_title_audio() {
    // Simulate the resident audio worker. No trainer, WASAPI, real HID or
    // timestamp echoes. Keep one connection, encoder and decoder throughout.
    PAD_GROUP.store(1, Ordering::Release);
    SPEAKER_ROUTING.store(true, Ordering::Release);
    PLAYER_STARTED.store(true, Ordering::Release);
    ACTIVE.store(true, Ordering::Release);
    *lock_speaker() = Some(Ring::new(RING));
    let connection = DualSenseConnection::acquire();
    let mut pad = Speaker::new(true, 547);
    let mut status = [0; 78];
    status[0] = 0x31;
    let mut decoder = larp_opus::Decoder::new(48_000, 2).unwrap();
    // Five cycles per 256 title frames become twenty per 960 decoded frames.
    let tone: [f32; FRAME] = std::array::from_fn(|i| {
        0.02 * (std::f32::consts::TAU * 5.0 * i as f32 / FRAME as f32).sin()
    });
    let mut hw = 0;
    let mut packets = 0;
    let mut measured = [0.0f32; 4];
    for (stage, db) in [9, 15, 24, 9].into_iter().enumerate() {
        set_menu_speaker(true, db, true);
        let expected = 100 + (db - 24) / 2;
        let mut settled = 0;
        let start = Instant::now();
        while settled < 10 {
            assert!(start.elapsed() < Duration::from_secs(3), "db={db} hw={hw}");
            if packets > 0 {
                assert!(playing(BLUETOOTH), "stream interrupted at {db} dB");
                let mut queue = lock_speaker();
                let ring = queue.as_mut().unwrap();
                while ring.len < BACKLOG {
                    ring.push(&tone, &tone);
                }
            }
            pad.service(&status, |r| {
                if r[0] == 0x31 {
                    assert_ne!(r[3] & 0x20, 0);
                    hw = i32::from(r[8]);
                    return true;
                }
                assert_eq!(r[0], 0x39);
                let (mut power, mut sin, mut cos) = (0.0, 0.0, 0.0);
                for opus in r[142..542].chunks_exact(200) {
                    let mut pcm = [0.0; 960];
                    assert_eq!(decoder.decode(opus, 480, &mut pcm), Ok(480));
                    for (i, &v) in pcm[1..].iter().step_by(2).enumerate() {
                        let (s, c) = (std::f32::consts::TAU * i as f32 / 48.0).sin_cos();
                        power += v * v;
                        sin += v * s;
                        cos += v * c;
                    }
                }
                packets += 1;
                if packets > 3 {
                    // Reject preview sounds mixed over the title's single tone.
                    // A gain step within an Opus report briefly widens the peak.
                    let purity = 2.0 * (sin * sin + cos * cos) / (960.0 * power);
                    assert!(purity > 0.70, "unexpected audio at {db} dB: {purity}");
                    if hw == expected {
                        settled += 1;
                        if settled > 5 {
                            assert!(purity > 0.96, "mixed audio at {db} dB: {purity}");
                            measured[stage] += (power / 960.0).sqrt() / 5.0;
                        }
                    }
                }
                true
            });
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(hw, expected);
        eprintln!(
            "VI live speaker: {db} dB, HID {hw}, right RMS {}",
            measured[stage]
        );
    }
    let [low, mid, high, back] = measured;
    assert!(mid > low * 1.2 && high > mid * 1.2, "{measured:?}");
    assert!((back / low - 1.0).abs() < 0.10, "{measured:?}");
    // Silent speaker, no new title frames. Only a volume edit should
    // produce a local feedback sound. Exercise the idle wake and volume
    // reassertion path with no echo from a physical controller.
    let mut pump = |duration: Duration, expected: u8| {
        let start = Instant::now();
        let mut peak = 0.0_f32;
        while start.elapsed() < duration {
            pad.service(&status, |r| {
                if r[0] == 0x31 {
                    assert_eq!(r[8], expected);
                } else {
                    for opus in r[142..542].chunks_exact(200) {
                        let mut pcm = [0.0; 960];
                        assert_eq!(decoder.decode(opus, 480, &mut pcm), Ok(480));
                        peak = pcm[1..].iter().step_by(2).fold(peak, |a, b| a.max(b.abs()));
                    }
                }
                true
            });
            std::thread::sleep(Duration::from_millis(1));
        }
        peak
    };
    pump(Duration::from_millis(750), 93);
    set_menu_speaker(true, 9, false);
    assert_eq!(pump(Duration::from_millis(100), 93), 0.0);
    set_menu_speaker(true, 15, false);
    let feedback = pump(Duration::from_millis(700), 96);
    eprintln!("VI live speaker: preview decoded peak {feedback}");
    assert!(feedback > 0.10 && feedback < 0.35);
    assert_eq!(pump(Duration::from_millis(120), 96), 0.0);
    drop(pump);
    drop(pad);
    drop(connection);
    SPEAKER.store(false, Ordering::Release);
    SPEAKER_ROUTING.store(false, Ordering::Release);
    PLAYER_STARTED.store(false, Ordering::Release);
    PAD_GROUP.store(0, Ordering::Release);
    *lock_speaker() = None;
    reset_for_test();
}
