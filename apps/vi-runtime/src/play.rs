//! `vi-runtime play`, and `vi-runtime` started with no command at all (a double
//! click): the title with the settings this fork plays with, so that the
//! program alone, put beside the title's `game_scarlett_master.exe`, is all
//! there is to start. What `scripts\vi-run-profile.ps1` does, built in.
//!
//! Nothing is written beside the program or into the title's folder: the
//! settings the F1 menu saves (`vi-settings.txt`), the logs and NVIDIA's
//! files are kept under `%LOCALAPPDATA%\VI`, where the caches and the
//! saves already are.
//!
//! DLSS upscaling and AMD FSR frame generation use the vendors' original
//! files. `vi-runtime get-dlss` and `vi-runtime get-fsr` fetch them separately.
//!
//! The one thing that goes beside the program: on a PC whose Direct3D 12 runs
//! no shader model 6.6 (Windows 10's own stops at 6.5), Microsoft's newer
//! runtime, `D3D12\D3D12Core.dll` from Microsoft's NuGet package, after asking
//! (`vi-runtime get-d3d12`). Windows loads it only from there (main.rs).
//!
use std::collections::BTreeMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// The title's executable, looked for beside this program.
const GAME: &str = "game_scarlett_master.exe";

/// `scripts\get-nvidia-sdks.ps1`, run by Windows PowerShell.
const FETCH: &str = include_str!("../../../scripts/get-nvidia-sdks.ps1");

/// `scripts\get-amd-fsr.ps1`, run by Windows PowerShell.
const FETCH_FSR: &str = include_str!("../../../scripts/get-amd-fsr.ps1");

/// `scripts\get-d3d12.ps1`, run by Windows PowerShell.
const FETCH_D3D12: &str = include_str!("../../../scripts/get-d3d12.ps1");

/// The settings the title is started with (`scripts\vi-run-profile.ps1` has
/// the same, with what each is for).
const SETTINGS: &[(&str, &str)] = &[
    // Submission and copy machinery
    ("VI_THIN", "1"),
    ("VI_JOIN_PARTS", "8"),
    ("VI_RELAY", "2"),
    ("VI_RELAY_COPY", "1"),
    ("VI_WIDE_BACK", "1"),
    ("VI_CARD_REHASH_RUNS", "1"),
    ("VI_JOIN_COPIES", "1"),
    ("VI_CARD_STEPS", "2"),
    ("VI_CARD_AWAKE", "1"),
    ("VI_CARD_BUFFERS_MIN_KB", "64"),
    ("VI_INDIRECT_WINDOW", "1"),
    ("VI_INDIRECT_BATCH", "2"),
    ("VI_UPLOAD_AHEAD", "1"),
    ("VI_SHOW_AFTER", "1"),
    ("VI_MAP_THREADS", "1"),
    // Group refreshes across lists and keep small flushes on the submitting
    // thread. In the 1080p opening scene the fast path took 11-31 ms of
    // refresh work per frame where the earlier run took about 32-39 ms.
    ("VI_REFRESH_SET", "1"),
    ("VI_TITLE_WRITE_RANGE", "1"),
    ("VI_DECLARE_ACROSS_LISTS", "1"),
    ("VI_REFRESH_PROBE_US", "300"),
    ("VI_REFRESH_PROBE_TEXTURES", "1"),
    ("VI_TEXTURE_READ_AHEAD", "1"),
    // A frame's texture passes within 8 ms together; helpers woken at each submission's start
    // (foxhound 0.2.0-pre.4, from its PR #13; its launcher sets 8 and 1)
    ("VI_TEXSPK_PASS_MS", "8"),
    ("VI_PASSES_HOT", "1"),
    // The layer's threads a frame waits for, above normal priority (foxhound: cutscene worst second 74.8 -> 63.8 ms)
    ("VI_HELPER_PRIORITY", "1"),
    // Shader writes into big write-combined copies stay on the card
    ("VI_WC_NO_BACK", "1"),
    ("VI_WC_NO_BACK_MIN_KB", "1024"),
    // The title's page-mapping copies kept without Windows views
    ("VI_SOFT_VIEWS", "copies"),
    // Textures
    ("VI_TEXTURE_POOL", "1"),
    ("VI_RIPE_BLOCKS", "0"),
    ("VI_TEXTURE_NO_WAIT", "1"),
    ("VI_TEXTURE_CATCHUP", "0"),
    ("VI_TEXTURE_STAGE_MS", "16"),
    ("VI_LEVELS_ON_DEMAND", "0"),
    ("VI_PRELUDE_UPLOADS", "1"),
    ("VI_SHOW_NEW_LATER", "1"),
    ("VI_POOL_SMALL", "0"),
    ("VI_TABLED_REREAD", "1"),
    ("VI_QUEUE_HOST_TEXTURES", "0"),
    // Descriptor heaps' records
    ("VI_DESCRIPTOR_MIRROR_BATCH", "1"),
    ("VI_HEAP_SYNC_FIRST", "1"),
    ("VI_SYNC_IN_PLACE", "1"),
    ("VI_SPANS_QUICK", "1"),
    ("VI_SYNC_FINE", "1"),
    ("VI_HEAP_SYNC_AT_SUBMIT", "1"),
    // Light without the title's ray tracing
    ("VI_AMBIENT", "0.8"),
    ("VI_AMBIENT_AIR", "1.5"),
    ("VI_AMBIENT_SPECULAR", "1"),
    // Pixel programs keep the console's early depth test
    ("VI_EARLY_DEPTH", "1"),
    ("VI_HIDE_GAME_CURSOR", "1"),
    // Left out: the decal heap's defragmentation and the heat-haze pass
    ("VI_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"),
    // Pipelines the title makes are written down, for `vi-runtime warm`
    ("VI_PIPELINE_BOOK", "1"),
];

/// The tested Series S, 1080p, DLSS Quality and FSR 2× combination.
/// The initial upload worker still checks host memory pressure before allocating.
/// Saved graphics settings and explicit CLI overrides are applied afterwards.
const SERIES_S_FULL_HD_FSR: &[(&str, &str)] = &[
    ("VI_AMBIENT_ONCE", "1"),
    ("VI_AMBIENT_SPECULAR", "0.35"),
    ("VI_BATCH_DYNAMIC_RELEASE", "1"),
    ("VI_CARD_ROOM_FOR_TARGETS_MB", "1792"),
    ("VI_CARD_STEP_SLOT_BATCH", "1"),
    ("VI_DESCRIPTOR_RELEASE_ON_FENCE", "1"),
    ("VI_DYNAMIC_BEST_FIT", "1"),
    ("VI_FAULT_UNLOCKED", "1"),
    ("VI_FSR_REAL_ON_RESET", "1"),
    ("VI_FSR_SKIP_STALE", "1"),
    ("VI_LINEAR_READBACK_HAZARDS", "1"),
    ("VI_PIPELINE_KEEP_FIRST", "1"),
    ("VI_PIPELINE_WAIT_MS", "12"),
    ("VI_PIPELINE_WAIT_ONCE", "1"),
    ("VI_READ_THERE_NO_ZERO", "1"),
    ("VI_REFRESH_FAST_CORES", "1"),
    ("VI_REFRESH_OWN_BATCH", "1"),
    ("VI_RELAY_CARD_PREP_UNLOCK", "1"),
    ("VI_RELAY_DEFER_BURY", "1"),
    ("VI_SEND_FIT_LARGE", "1"),
    ("VI_SEND_NO_ZERO_LARGE", "1"),
    ("VI_SEND_PACK_TOGETHER", "1"),
    ("VI_SEND_RELEASE_ON_FENCE", "1"),
    ("VI_SEND_WARM_STARTUP", "1"),
    ("VI_SEND_WARM_STARTUP_LARGE_MB", "960"),
    ("VI_SHADOW_PENDING_FAST", "1"),
    ("VI_STALE_TEXTURES", "packed"),
    ("VI_STARTUP_TEXTURES", "1"),
    ("VI_TEXTURE_POOL_REUSE_WHEN_FULL", "1"),
    ("VI_TEXTURE_REUSE_RETRY", "1"),
    ("VI_TEXTURE_ROW_PLAN", "1"),
    ("VI_UNDER_PARTS", "1"),
    ("VI_WATCH_AHEAD_INDEX", "1"),
    ("VI_WATCH_SINGLE_PAGE", "1"),
];

/// Path settings a start keeps from its surroundings; every other
/// `VI_...` variable is cleared before the settings are put in (a
/// restart from the menu inherits the last run's).
const KEPT: &[&str] = &[
    "VI_CONFIG",
    "VI_HOME",
    "VI_GAME_DIR",
    "VI_CACHE_DIR",
    "VI_DATA_DIR",
    "VI_STREAMLINE_DIR",
    "VI_FIDELITYFX_DIR",
    "VI_LOG",
    "VI_PRELOAD_PROGRESS",
];

const RESOLUTIONS: [&str; 6] = ["1440", "1080to1440", "4k", "wide", "ultrawide", "1080"];
const DLSS_MODES: [&str; 5] = ["off", "dlaa", "quality", "balanced", "performance"];
const FG_TYPES: [&str; 4] = ["auto", "dlss", "fsr", "multi"];

#[derive(clap::Args, Clone, Debug)]
pub(crate) struct Play {
    /// The title's executable. Without it: `game_scarlett_master.exe` beside
    /// this program, else in the current folder.
    exe: Option<PathBuf>,
    /// The Series S profile (1280x720 inside: faster, softer).
    #[arg(long)]
    series_s: bool,
    /// 1080: output 1920x1080; 1440: output 2560x1440; 1080to1440: scene
    /// 1920x1080 upscaled to 2560x1440; 4k: the stock 3840x2160 output.
    /// DLSS selects the internal scene size when enabled. Wide: the Series X
    /// output and scene made for 5120x1440 (32:9), the interface kept 16:9 in the
    /// middle (VI_DISPLAY_WIDE; another size: --set VI_DISPLAY_WIDE=3840x1440
    /// with --res 1440); ultrawide: the same at 3440x1440 (21:9).
    #[arg(long, default_value = "1440", value_parser = RESOLUTIONS)]
    res: String,
    /// DLSS in place of the title's upscaling (needs NVIDIA's files).
    #[arg(long, default_value = "quality", value_parser = DLSS_MODES)]
    dlss: String,
    /// Frame generation on from the start. Multi FG supports 2x to 6x, FSR 2x, and DLSS checks the GPU.
    #[arg(long, value_parser = clap::value_parser!(u32).range(2..=6))]
    framegen: Option<u32>,
    /// Select the frame generation backend. Auto uses DLSS FG when supported and FSR otherwise.
    #[arg(long, default_value = "auto", value_parser = FG_TYPES)]
    fg_type: String,
    /// Start with no frame interpolation swap chain.
    #[arg(long)]
    no_framegen_ready: bool,
    /// Use the launcher's explicit profile choices instead of saved F1 profile choices.
    #[arg(long)]
    launcher_options: bool,
    /// Frames a second at most (30: the title's own rate; 1000: no cap).
    #[arg(long, default_value_t = 1000, value_parser = clap::value_parser!(u32).range(1..=1000))]
    fps: u32,
    /// Add or override a switch, as often as needed: `--set VI_X=1`.
    #[arg(long = "set", value_name = "NAME=VALUE")]
    more: Vec<String>,
    /// Preload shaders before the title starts, reusing a saved preload when
    /// compatible. The F1 menu and `vi-runtime preload` can refresh it.
    #[arg(long)]
    pub(crate) preload: bool,
    /// Prepare the shader cache for this profile, then exit.
    #[arg(long)]
    pub(crate) preload_only: bool,
    /// Import the completion marker from the runtime being replaced.
    #[arg(long, hide = true, requires = "preload_only", value_name = "EXE")]
    pub(crate) migrate_preload_from: Option<PathBuf>,
}

/// What a preload is, said before it begins.
pub(crate) fn explain_preload() {
    println!();
    println!("Preloading shaders: every shader of the title is translated, then the pipelines the game");
    println!("made in earlier runs are built, and those it needs while loading are stored where it loads");
    println!("them from at the start, so it does not stop to make them while you play.");
    println!("This takes a while, and possibly a long time, depending on your hardware (CPU above all).");
    println!("What is done is kept: stopped (close this window), the next preload goes on from there.");
    println!("A later update of this build, or a new graphics driver, may need a new preload.");
    println!();
}

/// Runs `vi-runtime preload` over the title's folder with this start's settings
/// (the translations depend on them).
pub(crate) fn preload(exe: &Path, reuse: bool, play_after: bool) -> Result<()> {
    let folder = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let began = std::time::Instant::now();
    let program = std::env::current_exe();
    let next = if play_after { " Starting the game." } else { "" };
    if reuse
        && let Ok(program) = &program
        && let Ok(saved) = crate::preload_cache::Saved::for_launch(program, exe)
        && saved.complete()
    {
        crate::preload_progress::emit("cached", 1, 1);
        println!("Using saved shader preload.{next}");
        return Ok(());
    }
    let done = program.and_then(|program| {
        // The child owns the cache lock for the whole preload, even if
        // its launcher goes away before the result arrives.
        let mut child = std::process::Command::new(program);
        child
            .arg("preload")
            .arg("--record-for")
            .arg(exe)
            .arg(&folder)
            // Its own lines in this window; the start's log is the title's.
            .env_remove("VI_LOG_FILE");
        if reuse {
            child.arg("--reuse");
        }
        child.status()
    });
    let minutes = began.elapsed().as_secs_f64() / 60.0;
    match done {
        Ok(s) if s.success() => {
            println!("Shaders preloaded in {minutes:.1} min.{next}");
            Ok(())
        }
        Ok(s) => {
            crate::preload_progress::emit("failed", 0, 0);
            let message = format!("The preload stopped ({s}) after {minutes:.1} min; what it did is kept.{next}");
            if play_after {
                println!("{message}");
            }
            Err(anyhow::Error::msg(message))
        }
        Err(e) => {
            crate::preload_progress::emit("failed", 0, 0);
            if play_after {
                println!("The preload did not start ({e}).{next}");
            }
            Err(e).context("starting shader preload")
        }
    }
}

/// During an upgrade, verify the old marker without running another preload.
pub(crate) fn migrate_preload(exe: &Path, previous: &Path) -> Result<()> {
    let program = std::env::current_exe()?;
    let saved = crate::preload_cache::Saved::for_launch(&program, exe)?;
    if !saved.complete() {
        if saved.has_legacy(&program, previous, exe)? {
            anyhow::bail!("the old shader cache can be reused, but its completion must be checked with --preload-only");
        }
        anyhow::bail!("no matching completed shader preload was found");
    }
    crate::preload_progress::emit("cached", 1, 1);
    println!("Using saved shader preload.");
    Ok(())
}

/// `%LOCALAPPDATA%\VI`, or the folder `VI_HOME` names.
fn home() -> Result<PathBuf> {
    if let Some(home) = vi_core::config::home_override() {
        return Ok(home);
    }
    let base = std::env::var_os("LOCALAPPDATA").context("no %LOCALAPPDATA% to keep settings and logs in")?;
    Ok(PathBuf::from(base).join("VI"))
}

/// Where `vi-runtime get-dlss` puts NVIDIA's files.
fn nvidia_home() -> Result<PathBuf> {
    Ok(home()?.join("nvidia-sdk"))
}

fn has_streamline(dir: &Path) -> bool {
    dir.join("sl.interposer.dll").is_file()
}

/// The folder with NVIDIA's files: the one `VI_STREAMLINE_DIR` names,
/// where `get-dlss` puts them, or beside this program (a repository's
/// `nvidia-sdk`, or the files themselves).
fn streamline_dir(here: &Path) -> Option<PathBuf> {
    let named = std::env::var_os("VI_STREAMLINE_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    let ours = nvidia_home().ok().map(|d| d.join("Streamline").join("bin").join("x64"));
    let beside = [here.join("nvidia-sdk").join("Streamline").join("bin").join("x64"), here.to_path_buf()];
    named.into_iter().chain(ours).chain(beside).find(|d| has_streamline(d))
}

/// Where `vi-runtime get-fsr` puts AMD's files.
fn amd_home() -> Result<PathBuf> {
    Ok(home()?.join("amd-fidelityfx"))
}

fn has_fsr(dir: &Path) -> bool {
    vi_hle::streamline::has_pinned_fsr_sdk(dir)
}

/// The folder with AMD's FSR 3 files: the one `VI_FIDELITYFX_DIR` names,
/// where `get-fsr` puts them, or beside this program (a `fidelityfx` folder,
/// a repository's `amd-sdk`, or the files themselves).
fn fidelityfx_dir(here: &Path) -> Option<PathBuf> {
    let named = std::env::var_os("VI_FIDELITYFX_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    let ours = amd_home().ok();
    let beside = [here.join("fidelityfx"), here.join("amd-sdk").join("FidelityFX").join("bin"), here.to_path_buf()];
    named.into_iter().chain(ours).chain(beside).find(|d| has_fsr(d))
}

/// The lines `NAME=value` of the menu's file.
fn parse_menu(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .filter(|(k, _)| {
            k.starts_with("VI_") && k.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
        .collect()
}

/// The settings of a start and whether it is the Series S profile: the
/// options, what the menu saved over them (`menu`), `--set` over both.
/// `streamline`: the folder with NVIDIA's files, if there is one.
fn settings(o: &Play, menu: &[(String, String)], streamline: Option<&Path>) -> (BTreeMap<String, String>, bool) {
    let saved_profile = if o.launcher_options { &[] } else { menu };
    let saved = |k: &str| saved_profile.iter().rev().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let series_s = saved("VI_MENU_CONSOLE").map_or(o.series_s, |c| c == "series-s");
    let res = saved("VI_MENU_RES").filter(|r| RESOLUTIONS.contains(r)).unwrap_or(&o.res);
    let dlss = saved("VI_MENU_DLSS").filter(|d| DLSS_MODES.contains(d)).unwrap_or(&o.dlss);
    let fg_type = saved("VI_MENU_FG_TYPE").filter(|v| FG_TYPES.contains(v)).unwrap_or(&o.fg_type);
    let requested = saved("VI_MENU_FRAMEGEN")
        .and_then(|n| n.parse::<u32>().ok())
        .filter(|n| *n <= 6)
        .or(o.framegen)
        .unwrap_or(0);
    let factor = match (requested, fg_type, o.no_framegen_ready) {
        (_, _, true) | (0, _, _) => 0,
        (1, _, _) | (_, "fsr", _) => 2,
        (n, _, _) => n,
    };
    let framegen_x = factor.to_string();
    let fps = saved("VI_MENU_FPS")
        .and_then(|f| f.parse::<u32>().ok())
        .filter(|f| (1..=1000).contains(f))
        .unwrap_or(o.fps);

    let mut s: BTreeMap<String, String> = SETTINGS.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
    if !series_s {
        match res {
            "1080" => set("VI_NATIVE_1080P", "1"),
            "1440" => set("VI_NATIVE_1440P", "1"),
            "1080to1440" => set("VI_RENDER_1080P", "1"),
            "wide" => {
                set("VI_NATIVE_1440P", "1");
                set("VI_DISPLAY_WIDE", "5120x1440");
            }
            // 21:9, made the same way as 32:9
            "ultrawide" => {
                set("VI_NATIVE_1440P", "1");
                set("VI_DISPLAY_WIDE", "3440x1440");
            }
            _ => {}
        }
    }
    let streamline = streamline.filter(|_| dlss != "off");
    if let Some(dir) = streamline {
        set("VI_DLSS", "1");
        set("VI_DLSS_MODE", dlss);
        set("VI_STREAMLINE_DIR", &dir.to_string_lossy());
    }
    let dlss_fg = !o.no_framegen_ready && matches!(fg_type, "auto" | "dlss") && streamline.is_some();
    let fsr_fg = !o.no_framegen_ready && matches!(fg_type, "auto" | "fsr");
    let multi_fg = !o.no_framegen_ready && fg_type == "multi";
    if multi_fg {
        set("VI_MULTI_FG_REPROJECTION", "1");
        set("VI_MULTI_FG_REAL_FIRST", "1");
    }
    if series_s && res == "1080" && dlss == "quality" && streamline.is_some() && fg_type == "fsr" && factor == 2 {
        for &(key, value) in SERIES_S_FULL_HD_FSR {
            set(key, value);
        }
    }
    // Multi FG keeps one GPU-local scene history. It does not allocate a
    // vendor interpolation heap, so title textures keep their usual budget.
    if dlss_fg || fsr_fg {
        set("VI_TEXTURE_ROOM_PERCENT", if factor != 0 { "80" } else { "86" });
    }
    let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
    set("VI_FRAME_INTERVAL_US", &(1_000_000.0 / f64::from(fps)).round().to_string());
    for (k, v) in menu.iter().filter(|(k, _)| !k.starts_with("VI_MENU_")) {
        if v.is_empty() {
            s.remove(k);
        } else {
            s.insert(k.clone(), v.clone());
        }
    }
    for (k, v) in o.more.iter().filter_map(|m| m.split_once('=')) {
        s.insert(k.trim().to_owned(), v.trim().to_owned());
    }
    // Backend choice is resolved above. Old profiles cannot load the third-party unlocker.
    for key in ["VI_FRAMEGEN", "VI_FSR_FRAMEGEN", "VI_MULTI_FRAMEGEN", "VI_MFG_UNLOCKER", "VI_MFG_UNLOCKER_DLL"] {
        s.remove(key);
    }
    if dlss_fg {
        s.insert("VI_FRAMEGEN".to_owned(), "1".to_owned());
    }
    if fsr_fg {
        s.insert("VI_FSR_FRAMEGEN".to_owned(), "1".to_owned());
        s.entry("VI_FSR_HITCH_RESET".to_owned()).or_insert_with(|| "1".to_owned());
    }
    if multi_fg {
        s.insert("VI_MULTI_FRAMEGEN".to_owned(), "1".to_owned());
    }
    s.insert("VI_FRAMEGEN_X".to_owned(), framegen_x.clone());
    // For the menu: what it shows as the current choices.
    let mut set = |k: &str, v: &str| drop(s.insert(k.to_owned(), v.to_owned()));
    set("VI_MENU_CONSOLE", if series_s { "series-s" } else { "series-x" });
    set("VI_MENU_RES", res);
    set("VI_MENU_DLSS", if streamline.is_some() { dlss } else { "off" });
    set("VI_MENU_FRAMEGEN", &framegen_x);
    set("VI_MENU_FG_TYPE", fg_type);
    set("VI_MENU_FPS", &fps.to_string());
    (s, series_s)
}

/// `year-month-day-hour-minute-second` (UTC) of `seconds` since 1970.
fn stamp(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    // (Howard Hinnant's civil-from-days.)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// A new log file's name under `logs`, the ten newest of ours kept. The
/// process id is part of it: two starts in one second (a test beside a
/// player's own start, 2026-11-26) had the same name, and one of them was
/// left without a log.
fn log_file(logs: &Path) -> Result<PathBuf> {
    std::fs::create_dir_all(logs).with_context(|| format!("creating {}", logs.display()))?;
    let mut old: Vec<PathBuf> = std::fs::read_dir(logs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        // ("play-": the name before 2026-11-27; it sorts first, so goes first.)
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(LOG_PREFIX) || n.to_string_lossy().starts_with("play-")))
        .collect();
    old.sort();
    for gone in old.iter().rev().skip(9) {
        let _ = std::fs::remove_file(gone);
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    Ok(logs.join(format!("{LOG_PREFIX}{}-{}.log", stamp(now), std::process::id())))
}

/// The start of the built-in launcher's log names (scripts\vi-run-profile.ps1's
/// are `vi-nvidia-<date>-<time>.log`, kept apart from these).
const LOG_PREFIX: &str = "vi-nvidia-play-";

/// Runs the fetcher: NVIDIA's files from NVIDIA's GitHub into `to`.
fn fetch(to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let script = to.join("get-nvidia-sdks.ps1");
    std::fs::write(&script, FETCH).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && has_streamline(&to.join("Streamline").join("bin").join("x64")),
        "NVIDIA's files did not arrive (see above); the title runs without DLSS and frame generation"
    );
    Ok(())
}

/// `vi-runtime get-dlss`.
pub(crate) fn get_dlss() -> Result<()> {
    let to = nvidia_home()?;
    let _ = std::fs::remove_file(to.join("declined"));
    fetch(&to)
}

/// Asks once, at a start without NVIDIA's files, whether to fetch them.
fn offer_dlss() {
    let Ok(to) = nvidia_home() else { return };
    let declined = to.join("declined");
    if declined.exists() || !std::io::stdin().is_terminal() {
        println!("No NVIDIA files: running without DLSS and frame generation (`vi-runtime get-dlss` fetches them).");
        return;
    }
    println!("NVIDIA's DLSS upscaling and Reflex files are not on this PC yet. They are NVIDIA's own,");
    println!("under NVIDIA's licences, and come from github.com/NVIDIA-RTX/Streamline.");
    print!("Download them now? [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    if answer.trim().to_ascii_lowercase().starts_with('n') {
        let _ = std::fs::create_dir_all(&to);
        let _ = std::fs::write(&declined, "asked once; `vi-runtime get-dlss` fetches them\r\n");
        println!("Not downloaded. `vi-runtime get-dlss` does it later; the title runs with its own upscaling.");
    } else if let Err(e) = fetch(&to) {
        println!("{e:#}");
    }
}

/// Runs the AMD fetcher: AMD's FSR 3 files from AMD's GitHub into `to`.
fn fetch_fsr(to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {}", to.display()))?;
    let script = to.join("get-amd-fsr.ps1");
    std::fs::write(&script, FETCH_FSR).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && has_fsr(to),
        "AMD's files did not arrive (see above); the title runs without FSR 3 frame generation"
    );
    Ok(())
}

/// `vi-runtime get-fsr`.
pub(crate) fn get_fsr() -> Result<()> {
    let to = amd_home()?;
    let _ = std::fs::remove_file(to.join("declined"));
    fetch_fsr(&to)
}

/// Asks once, at a start that would use FSR 3 without AMD's files, whether to fetch them.
fn offer_fsr() {
    let Ok(to) = amd_home() else { return };
    let declined = to.join("declined");
    if declined.exists() || !std::io::stdin().is_terminal() {
        println!("No AMD FSR 3 files: frame generation stays off on this card (`vi-runtime get-fsr` fetches them).");
        return;
    }
    println!("AMD's FSR SDK 2.4.0 frame generation files are missing.");
    println!("They are AMD's own, under AMD's licence, and come from github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK");
    println!("(about 30 MB, once).");
    print!("Download them now? [Y/n] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    let _ = std::io::stdin().read_line(&mut answer);
    if answer.trim().to_ascii_lowercase().starts_with('n') {
        let _ = std::fs::create_dir_all(&to);
        let _ = std::fs::write(&declined, "asked once; `vi-runtime get-fsr` fetches them\r\n");
        println!("Not downloaded. `vi-runtime get-fsr` does it later; the title runs without frame generation.");
    } else if let Err(e) = fetch_fsr(&to) {
        println!("{e:#}");
    }
}

/// `D3D12` beside this program: where Windows looks for Microsoft's newer
/// Direct3D 12 runtime (main.rs's `D3D12SDKPath`).
fn d3d12_dir() -> Result<PathBuf> {
    let program = std::env::current_exe().context("this program's own path")?;
    Ok(program.parent().map(Path::to_path_buf).unwrap_or_default().join("D3D12"))
}

/// The highest shader model the default GPU runs, asked by a process of our
/// own (`vi-runtime shader-model`: a process keeps the first Direct3D 12 runtime
/// it loads, and this one is yet to choose). `None`: no answer.
fn shader_model() -> Option<(u32, u32)> {
    let program = std::env::current_exe().ok()?;
    let out = std::process::Command::new(program)
        .arg("shader-model")
        .env_remove("VI_LOG_FILE")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let (major, minor) = text.lines().rev().find_map(|l| l.trim().split_once('.'))?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// Runs the fetcher: Microsoft's D3D12Core.dll from nuget.org into `to`.
fn fetch_d3d12(to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).with_context(|| format!("creating {} (beside vi-runtime.exe)", to.display()))?;
    let script = std::env::temp_dir().join(format!("vi-get-d3d12-{}.ps1", std::process::id()));
    std::fs::write(&script, FETCH_D3D12).with_context(|| format!("writing {}", script.display()))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&script)
        .arg("-To")
        .arg(to)
        .status()
        .context("starting Windows PowerShell")?;
    let _ = std::fs::remove_file(&script);
    anyhow::ensure!(
        status.success() && to.join("D3D12Core.dll").is_file(),
        "Microsoft's Direct3D 12 runtime did not arrive (see above)"
    );
    Ok(())
}

/// `vi-runtime get-d3d12`.
pub(crate) fn get_d3d12() -> Result<()> {
    fetch_d3d12(&d3d12_dir()?)
}

/// Makes sure the GPU runs the translated shaders' model (6.6) before the
/// title starts: where Windows' own Direct3D 12 does not (Windows 10),
/// Microsoft's newer runtime is fetched beside this program, after asking.
/// Below 6.6 every pipeline is refused and the title closes within seconds,
/// so a start that still cannot run it stops here, saying why.
///
/// On Windows 10 the runtime is fetched even where its own reports 6.6 or
/// more (an up-to-date driver says 6.8): Windows 10's own Direct3D 12
/// refuses the root signatures the translated shaders need (descriptor
/// heaps indexed directly), and the title closed a second after its first
/// frame (2026-11-27, Windows 10 21H2 LTSC with an RTX 4060, issue #290;
/// #123 and discussion #186 found the same refusal).
fn check_shader_model() -> Result<()> {
    let needed = vi_hle::streamline::SHADER_MODEL_NEEDED;
    let Some(found) = shader_model() else { return Ok(()) };
    let to = d3d12_dir()?;
    let had = to.join("D3D12Core.dll").is_file();
    let windows_10 = !had && crate::windows_build().is_some_and(|build| build < 22000);
    if found >= needed && !windows_10 {
        return Ok(());
    }
    if !had {
        if found < needed {
            println!("This PC's Direct3D 12 runs shader model {}.{}, and the game's translated shaders need 6.6.", found.0, found.1);
            println!("Windows 10's own Direct3D 12 stops at 6.5; Microsoft's newer runtime (the D3D12 Agility SDK)");
            println!("runs 6.6.");
        } else {
            println!("This is Windows 10: its own Direct3D 12 refuses root signatures the game's translated shaders");
            println!("need, and the game would close at the start. Microsoft's newer runtime (the D3D12 Agility SDK)");
            println!("takes them.");
        }
        println!("It is Microsoft's own, under Microsoft's licence, from nuget.org (about 22 MB, once),");
        println!("and goes into {}.", to.display());
        let yes = if std::io::stdin().is_terminal() {
            print!("Download it now? [Y/n] ");
            let _ = std::io::stdout().flush();
            let mut answer = String::new();
            let _ = std::io::stdin().read_line(&mut answer);
            !answer.trim().to_ascii_lowercase().starts_with('n')
        } else {
            true
        };
        if yes {
            match fetch_d3d12(&to) {
                Ok(()) => match {
                    // This process is yet to load Direct3D 12: it asks for the file now there.
                    crate::match_d3d12_core();
                    shader_model()
                } {
                    Some(now) if now >= needed => {
                        println!("Shader model {}.{} with Microsoft's runtime. Starting the game.", now.0, now.1);
                        return Ok(());
                    }
                    now => {
                        let now = now.unwrap_or(found);
                        println!("With Microsoft's runtime the GPU still runs shader model {}.{}.", now.0, now.1);
                    }
                },
                Err(e) => println!("{e:#}"),
            }
        }
    }
    if found >= needed {
        println!("Starting with Windows 10's own Direct3D 12: the game may close at the start.");
        println!("`vi-runtime get-d3d12` fetches Microsoft's newer runtime later.");
        return Ok(());
    }
    let now = shader_model().unwrap_or(found);
    anyhow::bail!(
        "this PC's Direct3D 12 runs shader model {}.{}, and the game needs 6.6: every shader would be \
         refused and the game would close at once. {}",
        now.0,
        now.1,
        if to.join("D3D12Core.dll").is_file() {
            "Microsoft's newer runtime is in place (D3D12 beside vi-runtime.exe), so it is the graphics \
             driver: update it, or use Windows 11"
        } else {
            "`vi-runtime get-d3d12` fetches Microsoft's newer runtime into D3D12 beside vi-runtime.exe; \
             or use Windows 11"
        }
    )
}

/// Logs proxy DLLs beside this program that Windows may prefer over system DLLs.
fn mod_dlls(here: &Path) -> Vec<String> {
    const NAMES: [&str; 7] = ["winmm.dll", "version.dll", "dxgi.dll", "d3d12.dll", "xinput1_4.dll", "dinput8.dll", "winhttp.dll"];
    NAMES.iter().filter(|n| here.join(n).is_file()).map(|n| (*n).to_owned()).collect()
}

/// How long the first start of a new vi-runtime.exe plays before it restarts.
const WARMUP_SECONDS: u32 = 30;

/// The file that says this vi-runtime.exe (its bytes) had its warm-up start:
/// `%LOCALAPPDATA%\VI\warmed\<hash>`. `None`: the exe could not be read.
fn warmup_mark(home: &Path, program: &Path) -> Option<PathBuf> {
    let bytes = std::fs::read(program).ok()?;
    let hash = blake3::hash(&bytes).to_hex();
    Some(home.join("warmed").join(&hash.as_str()[..16]))
}

/// What a start needs once its settings are in the environment.
pub(crate) struct Ready {
    pub(crate) exe: PathBuf,
    pub(crate) series_s: bool,
}

/// Finds the title, puts the settings into the environment and names the
/// log file (`VI_LOG_FILE`). Called first thing, before any thread of
/// ours is started and before logging is set up.
pub(crate) fn prepare(o: &Play) -> Result<Ready> {
    let program = std::env::current_exe().context("this program's own path")?;
    let here = program.parent().map(Path::to_path_buf).unwrap_or_default();
    let exe = match &o.exe {
        Some(exe) => exe.clone(),
        None => [here.join(GAME), PathBuf::from(GAME)].into_iter().find(|p| p.is_file()).with_context(|| {
            format!(
                "no {GAME} beside this program ({}): put the program into your own dump's folder, \
                 or name the title's executable (`vi-runtime play <path to {GAME}>`)",
                here.display()
            )
        })?,
    };
    anyhow::ensure!(exe.is_file(), "no {}", exe.display());
    let exe = std::fs::canonicalize(&exe).unwrap_or(exe);
    // Convert the ordinary drive and UNC forms without losing Unicode paths
    // or turning a device path into a relative path.
    let exe = match exe.to_str().and_then(|name| name.strip_prefix(r"\\?\")) {
        Some(name) if name.starts_with(r"UNC\") => PathBuf::from(format!(r"\\{}", &name[4..])),
        Some(name) if name.as_bytes().get(1) == Some(&b':') => PathBuf::from(name),
        _ => exe,
    };

    check_shader_model()?;

    let home = home()?;
    std::fs::create_dir_all(&home).with_context(|| format!("creating {}", home.display()))?;
    let menu_file = home.join("vi-settings.txt");
    let menu = parse_menu(&std::fs::read_to_string(&menu_file).unwrap_or_default());
    let wants_dlss = menu
        .iter()
        .rev()
        .find(|(k, _)| !o.launcher_options && k == "VI_MENU_DLSS")
        .map_or(o.dlss.as_str(), |(_, v)| v.as_str())
        != "off";
    if !o.preload_only && wants_dlss && streamline_dir(&here).is_none() {
        offer_dlss();
    }
    let streamline = streamline_dir(&here);
    let (mut s, series_s) = settings(o, &menu, streamline.as_deref());
    let title_dir = exe.parent().unwrap_or(Path::new("."));
    let cache_dir = match s.remove("VI_CACHE_DIR").filter(|path| !path.is_empty()) {
        Some(path) => std::path::absolute(&path)
            .with_context(|| format!("resolving cache directory {path}"))?,
        None => vi_core::Config::load_for_title(title_dir)?.cache_dir,
    };
    vi_core::ensure_outside_repo(&cache_dir)?;
    if !o.preload_only && s.contains_key("VI_MULTI_FRAMEGEN") && s.get("VI_FRAMEGEN_X").is_some_and(|factor| factor != "0") {
        anyhow::ensure!(s.get("VI_DLSS").is_some_and(|v| v == "1"), "Multi FG requires DLSS upscaling to supply motion vectors and depth");
        anyhow::ensure!(s.get("VI_HDR").is_none_or(|v| v != "1"), "Multi FG currently supports SDR output");
    }
    if s.contains_key("VI_FSR_FRAMEGEN") {
        let dir = fidelityfx_dir(&here).or_else(|| {
            if o.preload_only {
                return None;
            }
            offer_fsr();
            fidelityfx_dir(&here)
        });
        if let Some(dir) = dir {
            s.insert("VI_FIDELITYFX_DIR".to_owned(), dir.to_string_lossy().into_owned());
        }
    }
    let mods = mod_dlls(&here);
    // The first start of this vi-runtime.exe (no mark for its bytes yet): the game plays a little
    // and starts again by itself (crates\vi-gpu\src\host\menu.rs, `warmup`), since a new
    // exe's first run stays at about 14 fps. `--set VI_WARMUP_RESTART=0`: not done.
    if !o.preload_only
        && !s.contains_key("VI_WARMUP_RESTART")
        && let Some(mark) = warmup_mark(&home, &program)
        && !mark.exists()
    {
        println!("First start of this version of vi-runtime.exe: the game restarts by itself {WARMUP_SECONDS} seconds after it");
        println!("loads into the game (press A at the title screen), once (a new version's first run otherwise stays at about 14 fps).");
        s.insert("VI_WARMUP_RESTART".to_owned(), WARMUP_SECONDS.to_string());
        s.insert("VI_WARMUP_MARK".to_owned(), mark.to_string_lossy().into_owned());
    }
    // Where the menu saves, and how it starts the title again (`--set` is not carried over).
    let quoted = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "''"));
    s.insert("VI_MENU_FILE".to_owned(), menu_file.to_string_lossy().into_owned());
    s.insert("VI_MENU_PLAY".to_owned(), program.to_string_lossy().into_owned());
    s.insert(
        "VI_MENU_ARGS".to_owned(),
        format!("play {} --fg-type {}{}", quoted(&exe), o.fg_type, if o.no_framegen_ready { " --no-framegen-ready" } else { "" }),
    );
    let log = log_file(&home.join("logs"))?;
    let console = if series_s { "series-s" } else { "series-x" };
    let line: Vec<String> = s.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let mods_line = if mods.is_empty() {
        String::new()
    } else {
        println!("Beside this program, loaded in its place by Windows: {} (a mod).", mods.join(", "));
        format!("# beside vi-runtime.exe (mods, loaded instead of Windows' own): {}\n", mods.join(" "))
    };
    std::fs::write(&log, format!("# console={console} build=release switches: {}\n{mods_line}", line.join(" ")))
        .with_context(|| format!("writing {}", log.display()))?;
    println!("Log: {}", log.display());
    println!("Cache: {}", cache_dir.display());
    s.insert("VI_LOG_FILE".to_owned(), log.to_string_lossy().into_owned());

    let leftover: Vec<String> = std::env::vars_os()
        .filter_map(|(k, _)| k.into_string().ok())
        .filter(|k| k.starts_with("VI_") && !KEPT.contains(&k.as_str()))
        .collect();
    // SAFETY: the first thing this process does: no other thread of ours runs yet.
    unsafe {
        for k in leftover {
            std::env::remove_var(k);
        }
        for (k, v) in &s {
            std::env::set_var(k, v);
        }
        std::env::set_var("VI_CACHE_DIR", cache_dir);
    }
    Ok(Ready { exe, series_s })
}

/// After a start that went wrong in a window of its own (a double click):
/// the text stays until a key is pressed.
pub(crate) fn hold_window() {
    if std::io::stdin().is_terminal() {
        print!("Press Enter to close this window.");
        let _ = std::io::stdout().flush();
        let _ = std::io::stdin().read_line(&mut String::new());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Play {
        Play {
            exe: None,
            series_s: false,
            res: "1440".to_owned(),
            dlss: "quality".to_owned(),
            framegen: None,
            fg_type: "auto".to_owned(),
            no_framegen_ready: false,
            launcher_options: false,
            fps: 1000,
            more: Vec::new(),
            preload: false,
            preload_only: false,
            migrate_preload_from: None,
        }
    }

    #[test]
    fn full_hd_output_is_distinct_from_a_1080p_scene_upscaled_to_1440p() {
        let mut o = options();
        o.res = "1080".to_owned();
        let (settings_1080, _) = settings(&o, &[], None);
        assert_eq!(settings_1080.get("VI_NATIVE_1080P").map(String::as_str), Some("1"));
        // the opening spent more time waiting for title memory reads when
        // the placed-read optimization was enabled for this profile.
        assert!(!settings_1080.contains_key("VI_PLACED_READS"));
        assert!(!settings_1080.contains_key("VI_RENDER_1080P"));

        let saved = parse_menu("VI_MENU_RES=1080to1440\n");
        let (settings_1440, _) = settings(&o, &saved, None);
        assert_eq!(settings_1440.get("VI_RENDER_1080P").map(String::as_str), Some("1"));
        assert!(!settings_1440.contains_key("VI_NATIVE_1080P"));

        o.series_s = true;
        let (series_s, is_series_s) = settings(&o, &[], None);
        assert!(is_series_s);
        assert!(!series_s.contains_key("VI_NATIVE_1080P"));
        assert_eq!(series_s.get("VI_MENU_RES").map(String::as_str), Some("1080"));
    }

    #[test]
    fn full_hd_series_s_fsr_uses_the_tested_upload_profile() {
        let mut o = options();
        o.series_s = true;
        o.res = "1080".into();
        o.fg_type = "fsr".into();
        o.framegen = Some(2);
        let sdk = Some(Path::new("nvidia"));
        let (tuned, _) = settings(&o, &[], sdk);
        assert_eq!(tuned.get("VI_SEND_WARM_STARTUP_LARGE_MB").map(String::as_str), Some("960"));
        assert_eq!(tuned.get("VI_WATCH_AHEAD_INDEX").map(String::as_str), Some("1"));
        assert!(!settings(&o, &[], None).0.contains_key("VI_SEND_WARM_STARTUP"));
        o.more.push("VI_SEND_WARM_STARTUP=0".into());
        assert_eq!(settings(&o, &[], sdk).0.get("VI_SEND_WARM_STARTUP").map(String::as_str), Some("0"));
        o.more.clear();
        o.res = "1440".into();
        assert!(!settings(&o, &[], sdk).0.contains_key("VI_SEND_WARM_STARTUP"));
    }

    #[test]
    fn multi_fg_uses_only_its_own_backend_and_keeps_the_requested_factor() {
        let mut o = options();
        o.launcher_options = true;
        o.fg_type = "multi".to_owned();
        o.framegen = Some(5);
        let old = parse_menu("VI_FSR_FRAMEGEN=1\nVI_FRAMEGEN=1\n");
        let (switches, _) = settings(&o, &old, Some(Path::new("nvidia")));
        assert_eq!(switches.get("VI_MULTI_FRAMEGEN").map(String::as_str), Some("1"));
        assert_eq!(switches.get("VI_FRAMEGEN_X").map(String::as_str), Some("5"));
        assert!(!switches.contains_key("VI_FSR_FRAMEGEN"));
        assert!(!switches.contains_key("VI_FRAMEGEN"));
        o.no_framegen_ready = true;
        let (switches, _) = settings(&o, &old, Some(Path::new("nvidia")));
        assert!(!switches.contains_key("VI_MULTI_FRAMEGEN"));
    }

    #[test]
    fn explicit_launcher_backend_wins_over_saved_framegen() {
        let menu = parse_menu("VI_MENU_FG_TYPE=dlss\nVI_MENU_FRAMEGEN=6\nVI_MFG_UNLOCKER=1\n");
        let mut o = options();
        o.launcher_options = true;
        o.fg_type = "fsr".to_owned();
        o.framegen = Some(2);
        o.more = vec!["VI_FRAMEGEN=1".to_owned(), "VI_FRAMEGEN_X=6".to_owned()];
        let (s, _) = settings(&o, &menu, Some(Path::new("nvidia")));
        assert_eq!(s.get("VI_FSR_FRAMEGEN").map(String::as_str), Some("1"));
        assert_eq!(s.get("VI_FRAMEGEN_X").map(String::as_str), Some("2"));
        assert!(!s.contains_key("VI_FRAMEGEN"));
        assert!(!s.contains_key("VI_MFG_UNLOCKER"));
        o.fg_type = "dlss".to_owned();
        let (s, _) = settings(&o, &menu, Some(Path::new("nvidia")));
        assert_eq!(s.get("VI_FRAMEGEN").map(String::as_str), Some("1"));
        assert!(!s.contains_key("VI_FSR_FRAMEGEN"));
    }

    #[test]
    fn a_plain_start_is_the_launchers() {
        let dir = Path::new(r"C:\nvidia");
        let (s, series_s) = settings(&options(), &[], Some(dir));
        assert!(!series_s);
        for (k, v) in SETTINGS {
            assert_eq!(s.get(*k).map(String::as_str), Some(*v), "{k}");
        }
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!(get("VI_NATIVE_1440P"), Some("1"));
        assert_eq!((get("VI_DLSS"), get("VI_DLSS_MODE")), (Some("1"), Some("quality")));
        assert_eq!(get("VI_STREAMLINE_DIR"), Some(r"C:\nvidia"));
        // frame generation ready, off, with a little memory held back for it
        assert_eq!((get("VI_FSR_FRAMEGEN"), get("VI_FRAMEGEN_X")), (Some("1"), Some("0")));
        assert_eq!(get("VI_FSR_HITCH_RESET"), Some("1"));
        assert_eq!(get("VI_TEXTURE_ROOM_PERCENT"), Some("86"));
        assert_eq!(get("VI_FRAME_INTERVAL_US"), Some("1000"));
        assert_eq!((get("VI_MENU_DLSS"), get("VI_MENU_FRAMEGEN")), (Some("quality"), Some("0")));
        assert_eq!((get("VI_MENU_CONSOLE"), get("VI_MENU_FPS")), (Some("series-x"), Some("1000")));
    }

    #[test]
    fn without_nvidias_files_there_is_no_dlss() {
        let (s, _) = settings(&options(), &[], None);
        let get = |k: &str| s.get(k).map(String::as_str);
        assert!(!s.contains_key("VI_DLSS") && !s.contains_key("VI_FRAMEGEN"));
        assert_eq!(get("VI_MENU_DLSS"), Some("off"));
        // FSR 3 frame generation is made ready instead (the layer says whether it can run)
        assert_eq!((get("VI_FSR_FRAMEGEN"), get("VI_FRAMEGEN_X")), (Some("1"), Some("0")));
        assert_eq!(get("VI_TEXTURE_ROOM_PERCENT"), Some("86"));
        assert_eq!(get("VI_MENU_FG_TYPE"), Some("auto"));
    }

    #[test]
    fn what_the_menu_saved_goes_over_the_options() {
        let menu = parse_menu(
            "# Saved by the F1 menu\r\nVI_MENU_FRAMEGEN=6\r\nVI_MENU_CONSOLE=series-s\r\n\
             VI_MENU_DLSS=performance\r\nVI_MENU_FPS=60\r\nVI_BVH_BUILDER=\r\n\
             VI_AMBIENT=0.5\r\nVI_EARLY_DEPTH=\r\nnot a setting=1\r\n",
        );
        let (s, series_s) = settings(&options(), &menu, Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert!(series_s);
        // the Series S profile has no picture size of its own
        assert_eq!(get("VI_NATIVE_1440P"), None);
        assert_eq!((get("VI_DLSS_MODE"), get("VI_FRAMEGEN_X")), (Some("performance"), Some("6")));
        assert_eq!(get("VI_TEXTURE_ROOM_PERCENT"), Some("80"));
        assert_eq!(get("VI_FRAME_INTERVAL_US"), Some("16667"));
        // a switch with a value is set, an empty one unset; the menu's own choices are not switches
        assert_eq!((get("VI_AMBIENT"), get("VI_EARLY_DEPTH")), (Some("0.5"), None));
        assert_eq!(get("VI_BVH_BUILDER"), None);
        assert_eq!(get("VI_MENU_FRAMEGEN"), Some("6"));
    }

    #[test]
    fn options_and_set_are_applied() {
        let mut o = options();
        (o.res, o.dlss, o.framegen, o.fps) = ("1080to1440".to_owned(), "off".to_owned(), Some(2), 30);
        o.more = vec!["VI_AMBIENT=0".to_owned(), "VI_NEW = 2".to_owned()];
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!((get("VI_RENDER_1080P"), get("VI_NATIVE_1440P")), (Some("1"), None));
        // no DLSS, so no frame generation either
        assert_eq!((get("VI_DLSS"), get("VI_FRAMEGEN")), (None, None));
        assert_eq!(get("VI_FRAME_INTERVAL_US"), Some("33333"));
        assert_eq!((get("VI_AMBIENT"), get("VI_NEW")), (Some("0"), Some("2")));
    }

    /// AMD's files are offered only to cards without DLSS Frame Generation (or FSR 3 chosen).
    #[test]
    fn cards_with_dlss_frame_generation() {
        use vi_hle::streamline::dlss_framegen_card as fg;
        assert!(fg("NVIDIA GeForce RTX 5070") && fg("NVIDIA GeForce RTX 4070 SUPER") && fg("NVIDIA GeForce RTX 5090 Laptop GPU"));
        assert!(!fg("NVIDIA GeForce RTX 3080 Ti") && !fg("NVIDIA GeForce RTX 2060") && !fg("NVIDIA GeForce GTX 1080"));
        assert!(!fg("AMD Radeon RX 7900 XTX") && !fg("Intel(R) Arc(TM) A770 Graphics") && !fg(""));
    }

    #[test]
    fn the_wide_picture_sets_the_display_size() {
        let mut o = options();
        o.res = "wide".to_owned();
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!((get("VI_NATIVE_1440P"), get("VI_DISPLAY_WIDE")), (Some("1"), Some("5120x1440")));
        assert_eq!((get("VI_MENU_RES"), get("VI_RENDER_1080P")), (Some("wide"), None));
        // the Series S profile has no picture size of its own, wide included
        o.series_s = true;
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        assert_eq!((s.get("VI_DISPLAY_WIDE"), s.get("VI_NATIVE_1440P")), (None, None));
        // the picture the F1 menu saved is accepted too
        let menu = parse_menu("VI_MENU_RES=wide\r\n");
        let (s, _) = settings(&options(), &menu, Some(Path::new("x")));
        assert_eq!(s.get("VI_DISPLAY_WIDE").map(String::as_str), Some("5120x1440"));
        // and 21:9, from the command line or the menu
        let mut o = options();
        o.res = "ultrawide".to_owned();
        let (s, _) = settings(&o, &[], Some(Path::new("x")));
        let get = |k: &str| s.get(k).map(String::as_str);
        assert_eq!((get("VI_NATIVE_1440P"), get("VI_DISPLAY_WIDE")), (Some("1"), Some("3440x1440")));
        let menu = parse_menu("VI_MENU_RES=ultrawide\r\n");
        let (s, _) = settings(&options(), &menu, Some(Path::new("x")));
        assert_eq!(s.get("VI_DISPLAY_WIDE").map(String::as_str), Some("3440x1440"));
    }

    #[test]
    fn stamps_are_dates() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_795_753_200), "20261127-042000");
        assert_eq!(stamp(951_782_400), "20000229-000000");
    }
}
