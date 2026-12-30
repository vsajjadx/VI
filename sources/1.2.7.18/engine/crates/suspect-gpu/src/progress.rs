//! Atomic JSON startup & shader-prewarm progress writer (`--progress-file` / `SUSPECT_PROGRESS_FILE`).
//!
//! Polled by `victory-suspect-launcher.exe` on the Launching screen until `phase == "window_ready"`, or
//! `"preload_done"` in a run that only makes the pipelines (`SUSPECT_PRELOAD`), which never says the other one.
//! Zero external dependencies; writes atomically via sibling temp file + `sync_all` + replace,
//! throttled to ~4 Hz within the same phase and immediate on phase transitions.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::time::{Duration, Instant};

const THROTTLE: Duration = Duration::from_millis(250);

struct ProgressState {
    path: PathBuf,
    last_phase: String,
    last_sent: Option<Instant>,
}

static STATE: Mutex<Option<ProgressState>> = Mutex::new(None);
static WINDOW_READY_EMITTED: AtomicBool = AtomicBool::new(false);
static NONCE: AtomicU64 = AtomicU64::new(1);
/// The step that is counted and how many there are, a byte each; 0 where the start goes in one.
static STEP: AtomicU16 = AtomicU16::new(0);
const PRELOAD_DONE: &str = "preload_done";

/// Says which of how many steps is being counted from now on, for a start that goes in several.
pub fn set_step(step: Option<(u8, u8)>) {
    STEP.store(step.map_or(0, |(step, of)| u16::from_be_bytes([step, of])), Ordering::Relaxed);
}

/// `json` with whole numbers added at its end.
fn with_numbers(mut json: String, numbers: &[(&str, u64)]) -> String {
    json.pop();
    for (name, value) in numbers {
        json.push_str(&format!(",\"{name}\":{value}"));
    }
    json.push('}');
    json
}

/// Initializes the progress writer from `SUSPECT_PROGRESS_FILE` if set and non-empty.
pub fn init_from_env() {
    let path = std::env::var_os("SUSPECT_PROGRESS_FILE")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty());
    set_path(path);
}

/// Sets (or clears) the active progress JSON output path.
pub fn set_path(path: Option<PathBuf>) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    *guard = path.map(|p| ProgressState {
        path: p,
        last_phase: String::new(),
        last_sent: None,
    });
    WINDOW_READY_EMITTED.store(false, Ordering::Relaxed);
}

/// Formats a single progress JSON payload.
pub fn format_json(phase: &str, done: u64, total: u64, message: &str, pid: u32) -> String {
    let mut out = String::with_capacity(128);
    out.push_str("{\"phase\":\"");
    push_json_escaped(&mut out, phase);
    out.push_str("\",\"done\":");
    out.push_str(&done.to_string());
    out.push_str(",\"total\":");
    out.push_str(&total.to_string());
    out.push_str(",\"message\":\"");
    push_json_escaped(&mut out, message);
    out.push_str("\",\"pid\":");
    out.push_str(&pid.to_string());
    out.push('}');
    out
}

fn push_json_escaped(out: &mut String, s: &str) {
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            other => out.push(other),
        }
    }
}

/// Emits a progress update if a progress file is configured.
/// Phase transitions and completion (`total > 0 && done >= total`) flush immediately;
/// repeated updates within the same phase are throttled to ~4 Hz.
/// `"window_ready"` is the last phase: pipelines are still made while the game runs, and their
/// updates would take it from the launcher before it reads the file.
pub fn emit(phase: &str, done: u64, total: u64, message: &str) {
    emit_with_work(phase, done, total, message, None);
}

/// [`emit`] with how much of the work is done and how much there is, where what is counted differs much in cost: the
/// bar and the time left go by it.
pub(crate) fn emit_with_work(phase: &str, done: u64, total: u64, message: &str, work: Option<(u64, u64)>) {    // Held through the write, so that an update begun before the window cannot land after it.
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(st) = guard.as_mut() else {
        return;
    };
    if st.last_phase == "window_ready" || st.last_phase == PRELOAD_DONE {
        return;
    }
    let (phase, done, total, message) = if WINDOW_READY_EMITTED.load(Ordering::Acquire) {
        ("window_ready", 1, 1, "Game window ready")
    } else {
        (phase, done, total, message)
    };
    let now = Instant::now();
    let phase_changed = st.last_phase != phase;
    let finished = total > 0 && done >= total;
    let throttle_ok = st
        .last_sent
        .is_none_or(|prev| now.duration_since(prev) >= THROTTLE);
    if !phase_changed && !finished && !throttle_ok {
        return;
    }
    st.last_phase.clear();
    st.last_phase.push_str(phase);
    st.last_sent = Some(now);

    let mut json = format_json(phase, done, total, message, std::process::id());
    if let Some((work_done, work_total)) = work.filter(|_| phase != "window_ready") {
        json = with_numbers(json, &[("work_done", work_done), ("work_total", work_total)]);
    }
    let [step, steps] = STEP.load(Ordering::Relaxed).to_be_bytes();
    if step != 0 && phase != "window_ready" {
        json = with_numbers(json, &[("step", step.into()), ("steps", steps.into())]);
    }
    if let Err(e) = write_atomic(&st.path, json.as_bytes()) {
        tracing::debug!(path = %st.path.display(), error = %e, "progress file write skipped");
        // Not written (the launcher may have the file open): the next update tries again, with
        // the window's phase if that is the one lost.
        st.last_phase.clear();
    }
}

/// The last word of a run that only makes the pipelines: how many it made and how many of them, as far as it knows,
/// did not reach the disk. Said again while the reader has the file open: what comes after a preparation goes by it.
pub(crate) fn emit_preload_done(made: u64, not_written: u64) {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(st) = guard.as_mut() else {
        return;
    };
    let kept = made.saturating_sub(not_written);
    let json = format_json(PRELOAD_DONE, kept, made, "Shaders prepared", std::process::id());
    let json = with_numbers(json, &[("not_written", not_written)]);
    st.last_phase.clear();
    st.last_phase.push_str(PRELOAD_DONE);
    for _ in 0..50 {
        match write_atomic(&st.path, json.as_bytes()) {
            Ok(()) => return,
            Err(e) => tracing::debug!(path = %st.path.display(), error = %e, "the last progress is written again"),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    tracing::warn!(path = %st.path.display(), "the end of the preparation could not be said");
}

/// Emits `"window_ready"` once when the game window presents its first frame. Not in a run that only makes the
/// pipelines: its window is no game to play, and the count goes on behind it.
pub fn emit_window_ready_once() {
    if crate::pipeline::make::preload_run() {
        return;
    }
    if !WINDOW_READY_EMITTED.swap(true, Ordering::AcqRel) {
        emit("window_ready", 1, 1, "Game window ready");
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("progress.json");
    let nonce = NONCE.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!("{name}.tmp.{}.{nonce}", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = replace_file(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

#[cfg(windows)]
fn replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(src: *const u16, dst: *const u16, flags: u32) -> i32;
    }
    let src_w: Vec<u16> = src.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let dst_w: Vec<u16> = dst.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: NUL-terminated UTF-16 paths valid for the duration of the Win32 call.
    let ok = unsafe {
        MoveFileExW(
            src_w.as_ptr(),
            dst_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(not(windows))]
fn replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::rename(src, dst)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_valid_escaped_json_and_emits_atomically() {
        let j = format_json("prewarm", 412, 1280, "Warming \"shaders\" (412 / 1280)...", 12345);
        assert_eq!(
            j,
            r#"{"phase":"prewarm","done":412,"total":1280,"message":"Warming \"shaders\" (412 / 1280)...","pid":12345}"#
        );

        let dir = std::env::temp_dir().join(format!("suspect-prog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("prewarm-progress.json");
        set_path(Some(path.clone()));

        emit("starting", 0, 0, "Starting engine...");
        let text1 = std::fs::read_to_string(&path).unwrap();
        assert!(text1.contains("\"phase\":\"starting\""), "{text1}");

        emit("loading_cache", 10, 100, "Loading cache...");
        let text2 = std::fs::read_to_string(&path).unwrap();
        assert!(text2.contains("\"phase\":\"loading_cache\""), "{text2}");
        assert!(text2.contains("\"done\":10,\"total\":100"), "{text2}");

        emit_window_ready_once();
        let text3 = std::fs::read_to_string(&path).unwrap();
        assert!(text3.contains("\"phase\":\"window_ready\""), "{text3}");

        set_path(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The launcher turns the PC off by this: the count goes on after the first picture, its last word stays, and what
    /// is not on disk is in it.
    #[test]
    fn a_preload_run_never_says_the_window_and_ends_with_what_was_not_written() {
        const NAME: &str = "a_preload_run_never_says_the_window_and_ends_with_what_was_not_written";
        // SAFETY: set for the child alone, which runs this one test on one thread; it is not read here.
        if std::env::var_os("SUSPECT_PRELOAD").is_none() {
            let name = format!("progress::tests::{NAME}");
            let run = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &name, "--test-threads=1", "--nocapture"])
                .env("SUSPECT_PRELOAD", "1")
                .status()
                .unwrap();
            assert!(run.success(), "{run}");
            return;
        }
        let dir = std::env::temp_dir().join(format!("suspect-prog-preload-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("first-build.json");
        let text = || std::fs::read_to_string(&path).unwrap();
        set_path(Some(path.clone()));
        emit("prewarm", 3, 9, "Warming shaders (3 / 9)...");
        emit_window_ready_once();
        assert!(text().contains("\"phase\":\"prewarm\""), "{}", text());
        emit("loading_cache", 4, 9, "Loading shader cache (4 / 9)...");
        assert!(text().contains("\"done\":4"), "the count goes on: {}", text());

        emit_preload_done(9, 2);
        let last = text();
        assert!(last.starts_with(r#"{"phase":"preload_done","done":7,"total":9,"#) && last.ends_with(r#","not_written":2}"#), "{last}");
        emit("prewarm", 9, 9, "Warming shaders (9 / 9)...");
        emit_window_ready_once();
        assert_eq!(text(), last, "nothing is said after it");

        set_path(Some(path.clone()));
        emit_preload_done(9, 0);
        assert!(text().contains(r#""done":9,"total":9"#) && text().ends_with(r#""not_written":0}"#), "{}", text());

        // A reader that has the file open for a moment does not lose the last word.
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            set_path(Some(path.clone()));
            let reader = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
            let held = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                drop(reader);
            });
            emit_preload_done(5, 1);
            held.join().unwrap();
            assert!(text().contains(r#""done":4,"total":5"#), "{}", text());
        }
        set_path(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_start_in_steps_says_which_one_is_counted_and_any_other_start_says_nothing_of_steps() {
        if crate::overlay::ingame::tests::run_in_child_of(
            "progress::tests",
            "a_start_in_steps_says_which_one_is_counted_and_any_other_start_says_nothing_of_steps",
        ) {
            return;
        }
        let dir = std::env::temp_dir().join(format!("suspect-prog-step-{}", std::process::id()));
        let path = dir.join("first-build.json");
        let text = || std::fs::read_to_string(&path).unwrap();
        set_path(Some(path.clone()));
        emit("prewarm", 3, 9, "one");
        assert!(!text().contains("step"), "{}", text());
        set_step(Some((1, 2)));
        emit("loading_cache", 3, 9, "two");
        assert!(text().ends_with(r#","step":1,"steps":2}"#), "{}", text());
        std::thread::sleep(THROTTLE);
        emit_with_work("loading_cache", 4, 9, "two", Some((30, 40)));
        assert!(text().ends_with(r#","work_done":30,"work_total":40,"step":1,"steps":2}"#), "{}", text());
        emit_window_ready_once();
        assert!(!text().contains("step") && !text().contains("work"), "{}", text());
        set_step(None);
        set_path(None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Pipelines are made in play too: the launcher, which reads the file every 300 ms, still
    /// finds the window, also when the write that said it failed.
    #[test]
    fn nothing_is_written_over_the_windows_phase() {
        // (The writer is the process's: another test may be using it.)
        if crate::overlay::ingame::tests::run_in_child_of("progress::tests", "nothing_is_written_over_the_windows_phase") {
            return;
        }
        let dir = std::env::temp_dir().join(format!("suspect-prog-last-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("prewarm-progress.json");
        let phase_is = |phase: &str| {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(&format!("\"phase\":\"{phase}\"")), "{phase}: {text}");
        };
        set_path(Some(path.clone()));
        emit("prewarm", 3, 9, "Warming shaders (3 / 9)...");
        phase_is("prewarm");
        emit_window_ready_once();
        emit("prewarm", 4, 9, "Warming shaders (4 / 9)...");
        emit("loading_cache", 9, 9, "Loading shader cache (9 / 9)...");
        phase_is("window_ready");

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            set_path(Some(path.clone()));
            emit("prewarm", 3, 9, "Warming shaders (3 / 9)...");
            // Open without leave to replace it, as a reader may have it.
            let reader = std::fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
            emit_window_ready_once();
            phase_is("prewarm");
            drop(reader);
            emit("prewarm", 4, 9, "Warming shaders (4 / 9)...");
            phase_is("window_ready");
        }

        set_path(None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
