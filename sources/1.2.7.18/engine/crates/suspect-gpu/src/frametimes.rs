//! What the launcher and the measuring scripts read of the title's frames: the
//! file of every time between presents (`SUSPECT_FRAME_TIMES`, off by default)
//! and the log's line of each long one (`SUSPECT_HITCH_MS`).
//!
//! `SUSPECT_FRAME_TIMES=<absolute path>`: every time between the title's
//! presents that the frame meter's five-second line sums up, in microseconds,
//! one a line, appended with that line, after a first line of the run's
//! settings ([`settings_line`]). Each block opens with
//! `# <seconds since the first block> startup=<0|1> made_in_play=<pipelines>
//! unix_ms=<wall clock at its end>` so a run's loading and in-play pipeline
//! work can be told apart and other samples lined up with it. For frame
//! time percentiles and lows over a whole run (A/B tests); nothing else
//! changes, and unset it costs one check every 5 s.

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// What a block's first line says, taken where the block ends: on the thread
/// that presents. The file is written later, by the meter's own thread.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stamp {
    since: f64,
    startup: bool,
    made_in_play: u64,
    unix_ms: u64,
}

impl Stamp {
    /// Now; `None` where no file is asked for.
    pub(crate) fn now() -> Option<Stamp> {
        static FIRST: OnceLock<Instant> = OnceLock::new();
        file()?;
        Some(Stamp {
            since: FIRST.get_or_init(Instant::now).elapsed().as_secs_f64(),
            startup: crate::pipeline::make::is_startup_held(),
            made_in_play: crate::pipeline::make::made_in_play().map_or(0, |(all, _)| all),
            unix_ms: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        })
    }

    /// Appends the block of `times`, microseconds.
    pub(crate) fn write(self, times: &[u32]) {
        let Some(file) = file().filter(|_| !times.is_empty()) else { return };
        let mut out = file.lock().unwrap_or_else(|e| e.into_inner());
        let _ = block(&mut *out, self, times);
        let _ = out.flush();
    }
}

/// The file, made (emptied) at the first ask.
fn file() -> Option<&'static Mutex<std::io::BufWriter<std::fs::File>>> {
    static FILE: OnceLock<Option<Mutex<std::io::BufWriter<std::fs::File>>>> = OnceLock::new();
    FILE.get_or_init(|| {
        let asked = std::env::var("SUSPECT_FRAME_TIMES").ok()?;
        let path = std::path::PathBuf::from(asked.trim());
        if path.as_os_str().is_empty() {
            return None;
        }
        if !path.is_absolute() {
            tracing::warn!(path = %path.display(), "frame times: SUSPECT_FRAME_TIMES needs an absolute path; not written");
            return None;
        }
        match std::fs::File::create(&path) {
            Ok(file) => {
                tracing::info!(path = %path.display(), "frame times: every time between presents written (SUSPECT_FRAME_TIMES)");
                let mut out = std::io::BufWriter::new(file);
                // The run's settings, to tell runs with the same settings apart.
                let vars = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
                let _ = out.write_all(settings_line(vars).as_bytes());
                Some(Mutex::new(out))
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "frame times: cannot make the file; not written");
                None
            }
        }
    })
    .as_ref()
}

/// The file's first line: `# settings ` and the run's `SUSPECT_*`/`VICTORY_*`
/// switches, sorted, without folders and paths (what the scripts set from the
/// machine) and without the A/B test's own file (`SUSPECT_FRAME_TIMES`), so
/// equal lines mean the same settings.
fn settings_line(vars: impl Iterator<Item = (String, String)>) -> String {
    let mut set: Vec<String> = vars
        .filter(|(k, v)| {
            (k.starts_with("SUSPECT_") || k.starts_with("VICTORY_"))
                && k != "SUSPECT_FRAME_TIMES"
                && !k.ends_with("_DIR")
                && !k.ends_with("_PATH")
                && !v.contains(['\\', '/', ':', '\n', '\r'])
        })
        .map(|(k, v)| format!("{k}={}", v.trim()))
        .collect();
    set.sort();
    format!("# settings {}\n", set.join(" "))
}

/// One block of the file.
fn block(out: &mut impl Write, stamp: Stamp, times: &[u32]) -> std::io::Result<()> {
    let Stamp { since, startup, made_in_play, unix_ms } = stamp;
    writeln!(out, "# {since:.1} startup={} made_in_play={made_in_play} unix_ms={unix_ms}", u8::from(startup))?;
    for us in times {
        writeln!(out, "{us}")?;
    }
    Ok(())
}

/// From this long on a time between presents has a line of its own in the
/// log, microseconds (`SUSPECT_HITCH_MS`, 65 ms); 0: never.
fn hitch_from() -> u32 {
    static FROM: OnceLock<u32> = OnceLock::new();
    *FROM.get_or_init(|| hitch_from_of(std::env::var("SUSPECT_HITCH_MS").ok().as_deref()))
}

fn hitch_from_of(value: Option<&str>) -> u32 {
    value.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(65).saturating_mul(1000)
}

/// One of the title's frames came `us` microseconds after the one before it,
/// with `draws` draws: the line, where it was long and the start is over. Of
/// that time, `pso_us` went by with title threads waiting for a pipeline and
/// `card_us` with the submitting thread waiting for the card; both can be
/// over several threads, so they are not parts of a sum.
#[inline]
pub(crate) fn frame(us: u32, draws: u64, pso_us: u64, card_us: u64) {
    let from = hitch_from();
    if from == 0 || us < from || crate::pipeline::make::is_startup_held() {
        return;
    }
    hitch(us, draws, pso_us, card_us);
}

#[cold]
#[inline(never)]
fn hitch(us: u32, draws: u64, pso_us: u64, card_us: u64) {
    let ms = |us: u64| us as f64 / 1e3;
    tracing::warn!(
        dt_ms = format_args!("{:.1}", ms(u64::from(us))),
        prep_ms = format_args!("{:.1}", suspect_core::flight::last_cpu_ms()),
        gpu_wait_ms = format_args!("{:.1}", ms(card_us)),
        pso_wait_ms = format_args!("{:.1}", ms(pso_us)),
        draws,
        making = crate::pipeline::making(),
        "hitch: frame interval exceeded threshold"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_leave_paths_and_the_ab_switches_out_of_the_settings() {
        let vars = [
            ("VICTORY_LAUNCHER_SWITCHES", "GPU_VENDOR=NVIDIA;FRAME_GENERATION=off"),
            ("SUSPECT_FRAME_TIMES", r"C:\r\f.txt"),
            ("SUSPECT_GAME_DIR", r"D:\Games\VI"),
            ("SUSPECT_LOG", "C:/x"),
            ("SUSPECT_HITCH_MS", "50"),
            ("PATH", "x"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(
            settings_line(vars.into_iter()),
            "# settings SUSPECT_HITCH_MS=50 VICTORY_LAUNCHER_SWITCHES=GPU_VENDOR=NVIDIA;FRAME_GENERATION=off\n"
        );
    }

    #[test]
    fn should_write_a_block_as_a_header_and_one_time_a_line() {
        let mut out = Vec::new();
        let stamp = Stamp { since: 12.34, startup: false, made_in_play: 3, unix_ms: 1_765_843_200_000 };
        block(&mut out, stamp, &[16_667, 51_000]).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "# 12.3 startup=0 made_in_play=3 unix_ms=1765843200000\n16667\n51000\n"
        );
    }

    #[test]
    fn should_say_hitches_from_65_ms_unless_told_otherwise() {
        assert_eq!(hitch_from_of(None), 65_000);
        assert_eq!(hitch_from_of(Some(" 40 ")), 40_000);
        assert_eq!(hitch_from_of(Some("0")), 0, "never");
        assert_eq!(hitch_from_of(Some("many")), 65_000);
    }

    /// The file as the launcher's reader and the measuring scripts take it.
    #[test]
    fn should_make_the_file_once_with_its_settings_first() {
        const CHILD: &str = "SUSPECT_FRAME_TIMES";
        const NAME: &str = "frametimes::tests::should_make_the_file_once_with_its_settings_first";
        if let Some(path) = std::env::var_os(CHILD) {
            Stamp::now().expect("a file is asked for").write(&[16_667]);
            Stamp::now().unwrap().write(&[]);
            Stamp::now().unwrap().write(&[20_000, 21_000]);
            let text = std::fs::read_to_string(path).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            assert!(lines[0].starts_with("# settings") && lines[0].contains("SUSPECT_HITCH_MS=50"), "{text}");
            assert!(lines[1].starts_with("# 0.0 startup=0 made_in_play=0 unix_ms="), "{text}");
            assert_eq!((lines[2], lines.len()), ("16667", 6), "a block of nothing is not written: {text}");
            assert!(lines[3].starts_with("# ") && lines[4..] == ["20000", "21000"], "{text}");
            return;
        }
        assert!(Stamp::now().is_none(), "nothing asked for");
        let path = std::env::temp_dir().join(format!("suspect-frame-times-{}.txt", std::process::id()));
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", NAME, "--test-threads=1"])
            .env(CHILD, &path)
            .env("SUSPECT_HITCH_MS", "50")
            .output()
            .unwrap();
        let _ = std::fs::remove_file(&path);
        let stdout = String::from_utf8_lossy(&child.stdout);
        assert!(child.status.success() && stdout.contains("1 passed"), "{stdout}{}", String::from_utf8_lossy(&child.stderr));
    }
}
