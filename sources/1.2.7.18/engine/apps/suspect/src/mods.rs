//! Native mod DLL/ASI loader and MFG Unlocker loader for `suspect`.
//!
//! - `SUSPECT_MFG_UNLOCKER=1` (or `true`/`on`) or `SUSPECT_MFG_UNLOCKER_DLL=<path>`: enables the
//!   built-in native MFG unlocker (`2x`–`6x` on RTX 40 Ada / RTX 50 Blackwell) and also loads
//!   an external MFG Unlocker DLL (`winmm.dll` or `MFGUnlocker.dll`) before the D3D12 device or
//!   Streamline initializes when present (picking Streamline automatically if external proxy +
//!   Streamline files exist on RTX 30/20-series GPUs via `fg_choice`).
//! - Built-in `mods\` loader: loads every `.dll` / `.asi` in `SUSPECT_MODS_DIR` (the launcher's folder),
//!   `<suspect-root>\mods`, `<exe-dir>\mods`, `%LOCALAPPDATA%\Suspect\mods` and
//!   `%LOCALAPPDATA%\VIctorySuspect\mods` (`suspect_core::config::homes`; deduplicated by filename).
//!   Set `SUSPECT_NO_MODS=1` to disable.
//!   Non-proxy `.dll` and `.asi` plugins load after the title image is ready. When a delegated plugin
//!   host (ViceHook, or the one `SUSPECT_PLUGIN_HOST=<dll>` names) is in a mods folder and loads
//!   successfully, it owns neighboring `.asi` plugins; if the host fails to load, suspect still tries
//!   those plugins itself.
//! - A `winmm.dll` proxy beside `victory-suspect.exe`: `winmm.dll` is delay-loaded (`build.rs`), so it is
//!   loaded here, first, by its full path, instead of while Windows starts the process (the
//!   log and the run summary say which `winmm.dll` was loaded and from where).
//! - `SUSPECT_HOST_NAME=<file name>` (`host_name`): the main module goes by that name while all of
//!   the above load, for mods that only start in a host program they know.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Non-system `winmm.dll` proxy loaded beside `victory-suspect.exe` by [`load_winmm`].
static WINMM_PROXY: OnceLock<PathBuf> = OnceLock::new();

#[cfg(windows)]
fn without_load_dialogs<T>(load: impl FnOnce() -> Result<T, u32>) -> Result<T, u32> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::Diagnostics::Debug::{
        GetThreadErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX, SetThreadErrorMode,
    };

    struct RestoreErrorMode(u32);
    impl Drop for RestoreErrorMode {
        fn drop(&mut self) {
            // SAFETY: restore the mode saved on this thread by SetThreadErrorMode.
            unsafe { SetThreadErrorMode(self.0, std::ptr::null_mut()) };
        }
    }

    let mut previous = 0;
    // SAFETY: the flags are valid and the out pointer lives through the call.
    unsafe {
        let mode = GetThreadErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX;
        if SetThreadErrorMode(mode, &mut previous) == 0 {
            return Err(GetLastError());
        }
    }
    let _restore = RestoreErrorMode(previous);
    load()
}

#[cfg(windows)]
fn load_library_wide(path: &[u16]) -> Result<windows_sys::Win32::Foundation::HMODULE, u32> {
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

    assert_eq!(path.last(), Some(&0));
    without_load_dialogs(|| {
        // SAFETY: the UTF-16 name or path is NUL-terminated.
        let handle = unsafe { LoadLibraryW(path.as_ptr()) };
        if handle.is_null() {
            Err(unsafe { GetLastError() })
        } else {
            Ok(handle)
        }
    })
}

#[cfg(windows)]
fn load_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    load_library_wide(&wide).map(|_| ())
}

#[cfg(not(windows))]
fn load_library(_path: &Path) -> Result<(), u32> {
    Err(0)
}

/// The plugin host of a mods folder when none is named: the usual one of `.asi` plugins. Only there:
/// VISE keeps a `ViceHook.dll` of its own beside the program and loads it itself, so what is beside the
/// program goes by [`configured_plugin_host`] alone.
const MODS_PLUGIN_HOST: &str = "vicehook.dll";

/// Optional delegated plugin-host DLL filename (`SUSPECT_PLUGIN_HOST=<name.dll>`).
fn configured_plugin_host() -> Option<String> {
    let raw = std::env::var("SUSPECT_PLUGIN_HOST").ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains(['/', '\\']) {
        return None;
    }
    Some(trimmed.to_ascii_lowercase())
}

/// Matches an XInput forwarding proxy that tries to bootstrap a delegated
/// plugin host early, using both UTF-16 marker literals so unrelated XInput
/// proxies keep their startup behavior.
fn is_plugin_host_xinput_proxy(bytes: &[u8], host_dll: &str, loader_log: &str) -> bool {
    [loader_log, host_dll].into_iter().all(|text| {
        let marker: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        bytes.windows(marker.len()).any(|window| window == marker)
    })
}

/// Select XInput while it is still delay-loaded. If a forwarding proxy would
/// bootstrap a configured plugin host early, load system XInput instead and
/// let the native plugin loader run after the title image is ready.
#[cfg(windows)]
pub(crate) fn load_xinput() -> anyhow::Result<()> {
    use anyhow::Context;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

    let exe = std::env::current_exe()?;
    let Some(bin) = exe.parent() else { return Ok(()) };
    let proxy = bin.join("xinput1_4.dll");
    if !proxy.is_file() {
        return Ok(());
    }
    let bytes = std::fs::read(&proxy)?;
    let skip_proxy = configured_plugin_host().is_some_and(|host| {
        let stem = Path::new(&host).file_stem().and_then(|s| s.to_str()).unwrap_or(&host);
        let log = format!("{stem}Loader.log");
        is_plugin_host_xinput_proxy(&bytes, &host, &log)
    });
    if skip_proxy {
        let name: Vec<u16> = "xinput1_4.dll\0".encode_utf16().collect();
        without_load_dialogs(|| {
            // SAFETY: NUL-terminated name; System32 is the only directory searched.
            let handle = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if handle.is_null() {
                Err(unsafe { GetLastError() })
            } else {
                Ok(())
            }
        })
        .map_err(|code| std::io::Error::from_raw_os_error(code as i32))
        .context("loading system XInput for the native plugin loader")?;
        tracing::info!(path = %proxy.display(), "using system XInput and deferring plugin host to the native mod loader");
    } else if let Err(code) = load_library(&proxy) {
        tracing::warn!(path = %proxy.display(), error = code, "XInput proxy failed to load");
    }
    Ok(())
}

#[cfg(not(windows))]
pub(crate) fn load_xinput() -> anyhow::Result<()> {
    Ok(())
}

/// Whether an external MFG Unlocker DLL was loaded.
#[allow(dead_code)]
pub fn winmm_proxy_loaded() -> bool {
    WINMM_PROXY.get().is_some()
}

pub fn mfg_loaded() -> bool {
    suspect_hle::mfg::external_loaded()
}

/// Auto can use an available external proxy. On can also use the built-in path.
fn mfg_asked_with(has_external: bool, mode: suspect_hle::mfg::Mode) -> bool {
    use suspect_hle::mfg::Mode;
    mode == Mode::On || (mode == Mode::Auto && has_external)
}

fn auto_external_mfg_allowed(backend: Option<&str>, generator: Option<&str>, multiplier: Option<&str>, runtime_found: bool) -> bool {
    fn names(value: Option<&str>, tokens: &[&str]) -> bool {
        value.is_some_and(|value| tokens.iter().any(|token| value.trim().eq_ignore_ascii_case(token)))
    }

    runtime_found
        && !names(backend, &["ngx", "dlss_ngx", "native", "mvfg", "fsr", "xess", "off", "0", "false", "no"])
        && !names(generator, &["fsr", "xess", "mvfg"])
        && !names(multiplier, &["off", "0", "1x"])
}

fn unlocker_yields_to_framewarp(framewarp: bool, explicit_dll: bool) -> bool {
    framewarp && !explicit_dll
}

fn proxy_stands_down_builtin(is_system: bool, external_loaded: bool) -> bool {
    !is_system && !external_loaded
}

fn winmm_beside_exe() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("winmm.dll")))
}

/// Suspect's own folders, today's name first (`suspect_core::config::homes`); none, said once, when they cannot be
/// told.
fn homes() -> Vec<PathBuf> {
    static SAID: std::sync::Once = std::sync::Once::new();
    suspect_core::config::homes(|key| std::env::var_os(key)).unwrap_or_else(|error| {
        SAID.call_once(|| tracing::warn!("no mods are looked for in Suspect's own folder: {error:#}"));
        Vec::new()
    })
}

/// Where an external MFG Unlocker DLL (`winmm.dll` or `MFGUnlocker.dll`) is
/// looked for, in order: `SUSPECT_MFG_UNLOCKER_DLL` alone when set, else the
/// `mfg` folders, falling back to a `winmm.dll` proxy beside `victory-suspect.exe`.
fn mfg_candidates() -> Vec<PathBuf> {
    if let Some(explicit) = std::env::var_os("SUSPECT_MFG_UNLOCKER_DLL")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    {
        return vec![explicit];
    }
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(bin_dir) = exe.parent() {
            dirs.push(bin_dir.join("mfg"));
            if let Some(root) = bin_dir.parent() {
                dirs.push(root.join("mfg"));
            }
        }
    }
    dirs.extend(homes().iter().flat_map(|home| [home.join("mfg"), home.join("mfg-unlocker")]));
    let mut candidates: Vec<PathBuf> = dirs
        .into_iter()
        .flat_map(|dir| [dir.join("winmm.dll"), dir.join("MFGUnlocker.dll")])
        .collect();
    if let Some(beside) = winmm_beside_exe() {
        candidates.push(beside);
    }
    candidates
}

/// What MFG Unlocker needs that is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Missing {
    /// Streamline's files (`suspect_hle::slfg::find_runtime`).
    Streamline,
    /// The unlocker's own `winmm.dll`.
    Proxy,
    Both,
}

/// What is done about the frame generation backend at the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FgChoice {
    /// The Streamline backend is picked for the unlocker
    /// (`suspect_hle::slfg::prefer`); else the backend is as without it.
    streamline: bool,
    /// What the one warning is of, if there is one.
    warn: Option<Missing>,
}

/// The frame generation backend with MFG Unlocker. The unlocker lets DLSS
/// frame generation through only once Streamline has started; on suspect's own
/// NGX path it refuses every creation (`0xBAD00001`). So with the unlocker
/// asked for (`unlocker`), no backend named by the user (`backend_named`:
/// `SUSPECT_FG_BACKEND` is set), Streamline's files found (`streamline`) and
/// the unlocker's `winmm.dll` found (`proxy`), Streamline is picked. A
/// backend the user named stands; without the unlocker nothing is done.
/// Whatever is missing is warned of once and the backend left as it was.
fn fg_choice(unlocker: bool, backend_named: bool, streamline: bool, proxy: bool) -> FgChoice {
    let leave = |warn| FgChoice { streamline: false, warn };
    if !unlocker {
        return leave(None);
    }
    if backend_named {
        // Streamline's own start says what it misses.
        return leave((!proxy).then_some(Missing::Proxy));
    }
    match (streamline, proxy) {
        (true, true) => FgChoice { streamline: true, warn: None },
        (false, true) => leave(Some(Missing::Streamline)),
        (true, false) => leave(Some(Missing::Proxy)),
        (false, false) => leave(Some(Missing::Both)),
    }
}

fn folders(paths: &[PathBuf]) -> String {
    let shown: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
    if shown.is_empty() { "no folder".to_owned() } else { shown.join(", ") }
}

/// The one warning of [`fg_choice`]: each file missing, where it was looked
/// for and what follows, then what to do on a line of its own. `streamline` is what
/// `suspect_hle::slfg::find_runtime` missed, `proxy` every path tried for the
/// unlocker's `winmm.dll`.
fn fg_warning(missing: Missing, streamline: Option<&suspect_hle::slfg::MissingFile>, proxy: &[PathBuf]) -> String {
    let mut lines = Vec::new();
    if matches!(missing, Missing::Proxy | Missing::Both) {
        lines.push(format!(
            "MFG Unlocker: its winmm.dll was not found (looked for: {}), so it is not loaded",
            folders(proxy)
        ));
        lines.push("put it in the mfg folder beside suspect-classic.exe, or set SUSPECT_MFG_UNLOCKER_DLL to the file".to_owned());
    }
    if matches!(missing, Missing::Streamline | Missing::Both) {
        let nowhere: &[PathBuf] = &[];
        let (file, searched) = streamline.map_or(("sl.interposer.dll", nowhere), |m| (m.file, m.searched.as_slice()));
        lines.push(format!(
            "MFG Unlocker: Streamline's {file} was not found (looked in: {}), so frame generation stays on the ngx \
             backend, where the unlocker refuses DLSS frame generation",
            folders(searched)
        ));
        lines.push(
            "put sl.interposer.dll, sl.common.dll, sl.dlss_g.dll, sl.reflex.dll and sl.pcl.dll in the streamline \
             folder beside suspect-classic.exe, or set SUSPECT_STREAMLINE_DIR to their folder"
                .to_owned(),
        );
    }
    lines.join("\n  ")
}

fn should_use_builtin_unlocker(has_dll: bool, explicit_dll: bool, arch: suspect_hle::mfg::Arch) -> bool {
    !has_dll && !explicit_dll && arch != suspect_hle::mfg::Arch::AmpereTuring
}

fn builtin_mfg_arch(
    has_proxy: bool,
    explicit_dll: bool,
    probe: impl FnOnce() -> suspect_hle::mfg::Arch,
) -> Option<suspect_hle::mfg::Arch> {
    // An external proxy must load before a DXGI architecture probe.
    if has_proxy || explicit_dll {
        return None;
    }
    let arch = probe();
    should_use_builtin_unlocker(false, false, arch).then_some(arch)
}

/// Loads MFG Unlocker before D3D12 / Streamline initialization when
/// requested, and picks the frame generation backend it works with
/// ([`fg_choice`]). Returns true when the adjacent winmm candidate must
/// also be skipped by the ordinary WinMM loader.
fn load_mfg() -> bool {
    let explicit_dll = std::env::var_os("SUSPECT_MFG_UNLOCKER_DLL").is_some_and(|v| !v.is_empty());
    let mode = suspect_hle::mfg::mode();
    let searched = mfg_candidates();
    let dll = searched.iter().find(|p| p.is_file()).cloned();
    let beside_proxy = (!explicit_dll).then(|| WINMM_PROXY.get().cloned()).flatten();
    let has_proxy = dll.is_some() || beside_proxy.is_some();
    let adjacent = winmm_beside_exe().filter(|path| path.is_file());
    let same_path = |candidate: &Path, beside: &Path| {
        candidate.to_string_lossy().eq_ignore_ascii_case(&beside.to_string_lossy())
            || (explicit_dll && std::fs::canonicalize(candidate).ok().zip(std::fs::canonicalize(beside).ok())
                .is_some_and(|(a, b)| a == b))
    };
    let selected_adjacent = dll.as_deref().zip(adjacent.as_deref()).is_some_and(|(candidate, beside)| same_path(candidate, beside));
    if !mfg_asked_with(has_proxy || explicit_dll, mode) {
        return explicit_dll && selected_adjacent;
    }
    if unlocker_yields_to_framewarp(suspect_hle::framewarp::wanted(), explicit_dll) {
        tracing::warn!(
            "MFG Unlocker DLL not loaded because Reflex 2 Frame Warp requires the native host-paced presenter"
        );
        return selected_adjacent || (mode == suspect_hle::mfg::Mode::Auto && adjacent.is_some());
    }
    if let Some(arch) = builtin_mfg_arch(has_proxy, explicit_dll, suspect_hle::mfg::arch) {
        tracing::info!(
            ?arch,
            "SUSPECT_MFG_UNLOCKER=1: built-in native MFG unlocker active (no external mfg\\winmm.dll needed on RTX 40/50)"
        );
        return false;
    }
    let backend = std::env::var("SUSPECT_FG_BACKEND").ok();
    let backend_named = backend.as_deref().is_some_and(|v| !v.trim().is_empty());
    let streamline = suspect_hle::slfg::find_runtime();
    if mode == suspect_hle::mfg::Mode::Auto && !explicit_dll
        && !auto_external_mfg_allowed(
            backend.as_deref(),
            std::env::var("SUSPECT_FRAME_GENERATOR").ok().as_deref(),
            std::env::var("SUSPECT_FRAME_GENERATION").ok().as_deref(),
            streamline.is_ok(),
        )
    {
        return adjacent.is_some();
    }
    let choice = fg_choice(true, backend_named, streamline.is_ok(), has_proxy);
    if let Some(missing) = choice.warn {
        tracing::warn!("{}", fg_warning(missing, streamline.as_ref().err(), &searched));
    }
    let already_loaded_beside = beside_proxy.as_ref().is_some_and(|proxy| {
        dll.as_ref().is_none_or(|d| {
            d.to_string_lossy()
                .eq_ignore_ascii_case(&proxy.to_string_lossy())
        })
    });
    if already_loaded_beside
        && let Some(proxy) = beside_proxy
    {
        suspect_hle::mfg::set_external_loaded(true);
        if choice.streamline
            && let Ok(dir) = &streamline
        {
            suspect_hle::slfg::prefer();
            tracing::info!(
                streamline = %dir.display(),
                "frame generation: Streamline backend picked for MFG Unlocker (SUSPECT_FG_BACKEND is not set)"
            );
        }
        tracing::info!(
            path = %proxy.display(),
            "MFG Unlocker active via winmm.dll proxy already loaded beside suspect-classic.exe (Backspace opens its menu)"
        );
        eprintln!("MFG Unlocker active ({}). Backspace opens its menu.", proxy.display());
        warn_ampere_external_unlocker_dlss();
        return false;
    }
    let Some(dll) = dll else { return false };
    match load_library(&dll) {
        Ok(()) => {
            suspect_hle::mfg::set_external_loaded(true);
            if choice.streamline
                && let Ok(dir) = &streamline
            {
                suspect_hle::slfg::prefer();
                tracing::info!(
                    streamline = %dir.display(),
                    "frame generation: Streamline backend picked for MFG Unlocker (SUSPECT_FG_BACKEND is not set)"
                );
            }
            tracing::info!(path = %dll.display(), "MFG Unlocker loaded (Backspace opens its menu)");
            eprintln!("MFG Unlocker loaded ({}). Backspace opens its menu.", dll.display());
            warn_ampere_external_unlocker_dlss();
        }
        Err(code) => {
            tracing::warn!(path = %dll.display(), error = code, "MFG Unlocker failed to load");
            eprintln!("MFG Unlocker did not load (Windows error {code}): running without it.");
        }
    }
    false
}

/// External MFG Unlocker detours NGX; on Ampere/Turing that often breaks suspect's
/// direct DLSS SuperSampling init (`0xBAD00004`) while Streamline FG still works
/// (#818, #1080). Ada/Blackwell use the built-in unlocker path above and skip this.
fn warn_ampere_external_unlocker_dlss() {
    if !matches!(suspect_hle::mfg::arch(), suspect_hle::mfg::Arch::AmpereTuring) {
        return;
    }
    tracing::warn!(
        "MFG Unlocker (external): on RTX 20/30 the unlocker's NGX detours often make suspect's DLSS \
         upscaler fail with 0xBAD00004; Streamline frame generation still works. For DLSS \
         SuperSampling, set mfg_unlocker = \"off\" and remove the unlocker's bin\\winmm.dll \
         if installed there (see #818 / #1080)."
    );
}

/// Installed mods in load order after global filename deduplication.
#[derive(Default)]
struct ModPlan {
    early: Vec<PathBuf>,
    late: DeferredMods,
    skipped: Vec<PathBuf>,
}

#[derive(Default)]
pub(crate) struct DeferredMods(Vec<DeferredMod>);

enum DeferredMod {
    Library(PathBuf),
    PluginHost { dll: PathBuf, plugins: Vec<PathBuf> },
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|value| value.eq_ignore_ascii_case(ext))
}

const XINPUT_PROXIES: [&str; 6] = [
    "xinput1_1.dll",
    "xinput1_2.dll",
    "xinput1_3.dll",
    "xinput1_4.dll",
    "xinput9_1_0.dll",
    "xinputuap.dll",
];

const OTHER_PROXIES: [&str; 14] = [
    "dxgi.dll",
    "d3d9.dll",
    "d3d11.dll",
    "d3d12.dll",
    "dinput8.dll",
    "winmm.dll",
    "version.dll",
    "winhttp.dll",
    "dsound.dll",
    "mfgunlocker.dll",
    "nvngx.dll",
    "nvngx_dlss.dll",
    "nvngx_dlssd.dll",
    "nvngx_dlssg.dll",
];

fn is_xinput_proxy(name: &str) -> bool {
    XINPUT_PROXIES.contains(&name)
}

fn is_proxy_dll(name: &str) -> bool {
    is_xinput_proxy(name) || OTHER_PROXIES.contains(&name)
}

fn is_plugin_host_forwarder(path: &Path, host_dll: Option<&str>) -> bool {
    let Some(host) = host_dll else { return false };
    let stem = Path::new(host).file_stem().and_then(|s| s.to_str()).unwrap_or(host);
    let log = format!("{stem}Loader.log");
    std::fs::read(path).is_ok_and(|bytes| is_plugin_host_xinput_proxy(&bytes, host, &log))
}

fn plan_mods(folders: impl IntoIterator<Item = Vec<PathBuf>>) -> ModPlan {
    let host = configured_plugin_host().unwrap_or_else(|| MODS_PLUGIN_HOST.to_owned());
    plan_mods_with(folders, Some(&host), |p| is_plugin_host_forwarder(p, Some(&host)))
}

fn plan_mods_with(
    folders: impl IntoIterator<Item = Vec<PathBuf>>,
    plugin_host: Option<&str>,
    forwards_host: impl Fn(&Path) -> bool,
) -> ModPlan {
    let mut plan = ModPlan::default();
    let mut seen = HashSet::new();
    for mut files in folders {
        files.sort();
        let unique: Vec<_> = files
            .into_iter()
            .filter_map(|path| {
                let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
                if is_xinput_proxy(&name) && forwards_host(&path) {
                    plan.skipped.push(path);
                    return None;
                }
                seen.insert(name.clone()).then_some((path, name))
            })
            .collect();
        let has_host = plugin_host.is_some_and(|h| unique.iter().any(|(_, name)| name == h));
        let mut plugins: Vec<_> = if has_host {
            unique
                .iter()
                .filter(|(path, _)| has_ext(path, "asi"))
                .map(|(path, _)| path.clone())
                .collect()
        } else {
            Vec::new()
        };
        for (path, name) in unique {
            if plugin_host.is_some_and(|h| name == h) {
                plan.late.0.push(DeferredMod::PluginHost {
                    dll: path,
                    plugins: std::mem::take(&mut plugins),
                });
            } else if has_host && has_ext(&path, "asi") {
                // Delegated to the sibling plugin host DLL.
            } else if is_proxy_dll(&name) {
                plan.early.push(path);
            } else {
                plan.late.0.push(DeferredMod::Library(path));
            }
        }
    }
    plan
}

/// Skip macOS AppleDouble sidecars before looking at the extension.
fn is_mod_file(path: &Path) -> bool {
    path.file_name().is_some_and(|name| !name.as_encoded_bytes().starts_with(b"._")) && path.is_file()
}

/// Only include the native plugins that the mod loader can load.
fn read_dir_mods(dir: PathBuf) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(dir).ok()?;
    Some(
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|p| is_mod_file(p) && (has_ext(p, "dll") || has_ext(p, "asi")))
            .collect(),
    )
}

/// If the exe folder itself holds a configured plugin host, only scan it and adjacent ASIs.
fn bin_plugin_host_files(bin_dir: &Path, host_dll: &str) -> Option<Vec<PathBuf>> {
    let entries: Vec<PathBuf> = std::fs::read_dir(bin_dir)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| is_mod_file(p))
        .collect();
    let has_host = entries
        .iter()
        .any(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(host_dll)));
    if !has_host {
        return None;
    }
    Some(
        entries
            .into_iter()
            .filter(|p| {
                p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(host_dll))
                    || has_ext(p, "asi")
            })
            .collect(),
    )
}

fn load_mod(path: &Path) -> bool {
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    match load_library(path) {
        Ok(()) => {
            tracing::info!(mod_name = %name, path = %path.display(), "mod loaded");
            eprintln!("Mod {name} loaded ({}).", path.display());
            true
        }
        Err(code) => {
            tracing::warn!(mod_name = %name, path = %path.display(), error = code, "mod failed to load");
            eprintln!("Mod {name} did not load (Windows error {code}): running without it.");
            false
        }
    }
}

const EXTERNAL_ACHIEVEMENT_DLLS: &[&str] = &[
    "achievements.dll",
    "achievements-with-graphics.dll",
    "local_achievements.dll",
    "vicetrack.dll",
    "rage9_ach_notifier.dll",
    "meritline.dll",
];

fn is_external_achievement_dll(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        EXTERNAL_ACHIEVEMENT_DLLS
            .iter()
            .any(|known| name.eq_ignore_ascii_case(known))
    })
}

fn detect_external_achievement_mod(plan: &ModPlan) -> Option<String> {
    for path in &plan.early {
        if is_external_achievement_dll(path) {
            return path.file_name().map(|n| n.to_string_lossy().into_owned());
        }
    }
    for module in &plan.late.0 {
        match module {
            DeferredMod::Library(path) => {
                if is_external_achievement_dll(path) {
                    return path.file_name().map(|n| n.to_string_lossy().into_owned());
                }
            }
            DeferredMod::PluginHost { dll, plugins } => {
                for path in std::iter::once(dll).chain(plugins.iter()) {
                    if is_external_achievement_dll(path) {
                        return path.file_name().map(|n| n.to_string_lossy().into_owned());
                    }
                }
            }
        }
    }
    None
}

impl DeferredMods {
    pub(crate) fn contains_library(&self, name: &str) -> bool {
        self.0.iter().any(|module| {
            let path = match module {
                DeferredMod::Library(path) | DeferredMod::PluginHost { dll: path, .. } => path,
            };
            path.file_name().is_some_and(|filename| filename.eq_ignore_ascii_case(name))
        })
    }

    fn load_with(self, mut load: impl FnMut(&Path) -> bool) {
        for module in self.0 {
            match module {
                DeferredMod::Library(path) => {
                    load(&path);
                }
                DeferredMod::PluginHost { dll, plugins } => {
                    let loaded = load(&dll);
                    for plugin in plugins {
                        if loaded {
                            tracing::info!(path = %plugin.display(), host = %dll.display(), "plugin left to delegated host");
                        } else {
                            load(&plugin);
                        }
                    }
                }
            }
        }
    }

    /// Load title patching mods after image writes, while preserving the optional host alias.
    pub(crate) fn load(self) {
        if !self.0.is_empty() {
            let _host = crate::host_name::apply();
            self.load_with(load_mod);
        }
    }
}

fn plan_installed_mods() -> ModPlan {
    if std::env::var("SUSPECT_NO_MODS").is_ok_and(|v| v.trim() == "1") {
        return ModPlan::default();
    }
    let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    plan_mods(mod_folders(
        folder("SUSPECT_MODS_DIR"),
        exe.as_deref().and_then(Path::parent),
        &homes(),
        configured_plugin_host().as_deref(),
    ))
}

/// The mods of each folder, in search order. `host` is the plugin host also looked for beside the
/// program, when the user named one.
fn mod_folders(asked: Option<PathBuf>, bin_dir: Option<&Path>, homes: &[PathBuf], host: Option<&str>) -> Vec<Vec<PathBuf>> {
    let mut folders: Vec<Vec<PathBuf>> = asked.and_then(read_dir_mods).into_iter().collect();
    if let Some(bin_dir) = bin_dir {
        if let Some(root) = bin_dir.parent()
            && let Some(files) = read_dir_mods(root.join("mods"))
        {
            folders.push(files);
        }
        if let Some(files) = read_dir_mods(bin_dir.join("mods")) {
            folders.push(files);
        }
        if let Some(host_dll) = host {
            let already_has_host = folders.iter().flatten().any(|p| {
                p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(host_dll))
            });
            if !already_has_host
                && let Some(beside) = bin_plugin_host_files(bin_dir, host_dll)
            {
                folders.push(beside);
            }
        }
    }
    folders.extend(homes.iter().filter_map(|home| read_dir_mods(home.join("mods"))));
    folders
}

/// Mods that compare the title's critical section with the console's code when they start, and stay off where it is
/// another: Spotify Radio up to 2.0.1 (alexguale0508/LARP-SpotifyRadio, whose pull request 12 is about this).
const LOCK_READER: &str = "spotifyradio";

/// The installed mod that will not start on a replaced critical section, in the folders mods are loaded from or in
/// `plugins` beside the program, where VISE has its own.
pub(crate) fn lock_reader() -> Option<String> {
    let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let exe = std::env::current_exe().ok();
    let bin_dir = exe.as_deref().and_then(Path::parent);
    let mut folders = mod_folders(folder("SUSPECT_MODS_DIR"), bin_dir, &homes(), None);
    folders.extend(bin_dir.and_then(|dir| read_dir_mods(dir.join("plugins"))));
    find_lock_reader(folders.iter().flatten())
}

fn find_lock_reader<'a>(mut files: impl Iterator<Item = &'a PathBuf>) -> Option<String> {
    files.find_map(|path| {
        let name = path.file_name()?.to_string_lossy();
        name.to_ascii_lowercase().contains(LOCK_READER).then(|| name.into_owned())
    })
}

/// Load early proxies and mods under the host alias. Return title patching mods
/// for the post-map phase, then restore the real host name.
pub(crate) fn load_early(host: crate::host_name::Guard) -> DeferredMods {
    let skip_adjacent_winmm = load_mfg();
    load_winmm(host.shown_as(), skip_adjacent_winmm);
    let plan = plan_installed_mods();
    if let Some(mod_dll) = detect_external_achievement_mod(&plan) {
        tracing::info!(
            mod_dll = %mod_dll,
            "external achievement mod detected; built-in toasts and chime yield under toasts=auto while local tracking stays active"
        );
        suspect_hle::achievements::set_external_mod_detected(Some(mod_dll));
    } else {
        suspect_hle::achievements::set_external_mod_detected(None);
    }
    for path in &plan.skipped {
        tracing::info!(path = %path.display(), "skipping the plugin-host XInput forwarder; the native plugin loader starts it");
    }
    for path in &plan.early {
        load_mod(path);
    }
    drop(host);
    plan.late
}

/// Loads (or finds) `winmm.dll` and says which one it is: the proxy beside
/// `victory-suspect.exe`, loaded by its full path, or Windows' own. Skips loading if
/// an external MFG Unlocker already loaded.
#[cfg(windows)]
fn load_winmm(host_name: Option<&str>, skip_adjacent: bool) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleW, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

    if suspect_hle::mfg::external_loaded() {
        let name: Vec<u16> = "winmm.dll\0".encode_utf16().collect();
        // SAFETY: NUL-terminated name.
        let module = unsafe { GetModuleHandleW(name.as_ptr()) };
        if !module.is_null() {
            let mut path = [0u16; 520];
            // SAFETY: our own buffer and its length.
            let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) };
            let path = String::from_utf16_lossy(&path[..n as usize]);
            let host = host_name.map_or("real name".to_owned(), |n| format!("shown as {n}"));
            tracing::info!(path = %path, host = %host, "winmm.dll already loaded by MFG Unlocker");
            println!("mods           winmm.dll: {path} (MFG Unlocker, already loaded); program {host} while it loaded");
        } else {
            tracing::debug!("mods: skipping load_winmm (external MFG Unlocker already active)");
        }
        return;
    }

    fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }
    let beside = winmm_beside_exe().filter(|p| p.is_file());
    let name = wide("winmm.dll".as_ref());
    // SAFETY: NUL-terminated name.
    let mut module = unsafe { GetModuleHandleW(name.as_ptr()) };
    let already = !module.is_null();
    if module.is_null() {
        if skip_adjacent {
            // SAFETY: NUL-terminated name; System32 is the only directory searched.
            module = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        } else {
            let target = beside.as_ref().map_or(name.clone(), |p| wide(p.as_os_str()));
            module = load_library_wide(&target).unwrap_or(std::ptr::null_mut());
        }
    }
    if module.is_null() {
        tracing::warn!("winmm.dll did not load");
        eprintln!("mods: winmm.dll did not load.");
        return;
    }
    let mut path = [0u16; 520];
    // SAFETY: our own buffer and its length.
    let n = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) };
    let path = String::from_utf16_lossy(&path[..n as usize]);
    let mut system = [0u16; 260];
    // SAFETY: our own buffer and its length.
    let n = unsafe { GetSystemDirectoryW(system.as_mut_ptr(), system.len() as u32) };
    let system = String::from_utf16_lossy(&system[..n as usize]).to_ascii_lowercase();
    let is_system = path.to_ascii_lowercase().starts_with(&system);
    if !is_system {
        let _ = WINMM_PROXY.set(PathBuf::from(&path));
    }
    if proxy_stands_down_builtin(is_system, suspect_hle::mfg::external_loaded()) {
        suspect_hle::mfg::set_winmm_proxy_loaded(true);
    }
    let kind = if is_system { "Windows' own" } else { "proxy beside suspect" };
    let when = if already { "already loaded at startup" } else { "loaded now" };
    let host = host_name.map_or("real name".to_owned(), |n| format!("shown as {n}"));
    tracing::info!(path = %path, kind, when, host = %host, "winmm.dll");
    println!("mods           winmm.dll: {path} ({kind}, {when}); program {host} while it loaded");
    if !is_system && !mfg_asked_with(true, suspect_hle::mfg::mode()) {
        tracing::info!(
            "if this winmm.dll is MFG Unlocker, enable F10 -> Start -> MFG Unlocker (or SUSPECT_MFG_UNLOCKER=1) and place Streamline DLLs in bin\\streamline\\; the built-in RTX 40 unlocker stays off beside it"
        );
    }
    if skip_adjacent && is_system {
        tracing::info!("using system winmm.dll after declining the adjacent MFG Unlocker candidate");
    } else if skip_adjacent {
        tracing::warn!("a non-system winmm.dll was already loaded when the adjacent MFG Unlocker candidate was declined");
    } else if is_system && beside.is_some() {
        tracing::warn!("a winmm.dll beside suspect-classic.exe exists, but Windows' own is the one loaded");
        println!("mods           winmm.dll beside suspect-classic.exe NOT in use: Windows' own was loaded first");
    }
}

#[cfg(not(windows))]
fn load_winmm(_host_name: Option<&str>, _skip_adjacent: bool) {}

#[cfg(test)]
mod mod_phase_tests {
    use super::*;

    fn folder(dir: &str, files: &[&str]) -> Vec<PathBuf> {
        files.iter().map(|name| Path::new(dir).join(name)).collect()
    }

    #[test]
    fn only_the_plugin_host_xinput_proxy_is_recognised() {
        let wide = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        assert!(!is_plugin_host_xinput_proxy(&wide("other-proxy"), "PluginHost.dll", "PluginHostLoader.log"));
        assert!(!is_plugin_host_xinput_proxy(&wide("PluginHost.dll"), "PluginHost.dll", "PluginHostLoader.log"));
        assert!(!is_plugin_host_xinput_proxy(&wide("PluginHostLoader.log"), "PluginHost.dll", "PluginHostLoader.log"));
        assert!(is_plugin_host_xinput_proxy(
            &wide("PluginHost.dll\0path\\PluginHostLoader.log\0"),
            "PluginHost.dll",
            "PluginHostLoader.log",
        ));
    }

    #[test]
    fn plugin_host_owns_neighboring_asi_after_the_title_is_ready() {
        let plan = plan_mods_with(
            [folder("mods", &["SampleMenu.asi", "pluginhost.DLL", "SampleMod.asi", "helper.dll"])],
            Some("pluginhost.dll"),
            |_| false,
        );
        assert!(plan.early.is_empty());
        let mut called = Vec::new();
        plan.late.load_with(|path| {
            called.push(path.to_owned());
            true
        });
        assert_eq!(called, folder("mods", &["helper.dll", "pluginhost.DLL"]));
    }

    #[test]
    fn standalone_mods_wait_for_the_title_and_only_proxies_load_early() {
        let plan = plan_mods([folder(
            "mods",
            &["Trainer.asi", "dinput8.dll", "ModMee.dll", "XInput1_3.dll", "nvngx_dlss.dll", "winmm.dll.bak.asi"],
        )]);
        assert_eq!(plan.early, folder("mods", &["XInput1_3.dll", "dinput8.dll", "nvngx_dlss.dll"]));
        let mut called = Vec::new();
        plan.late.load_with(|path| {
            called.push(path.to_owned());
            true
        });
        assert_eq!(called, folder("mods", &["ModMee.dll", "Trainer.asi", "winmm.dll.bak.asi"]));
    }

    #[test]
    fn only_a_mod_that_reads_the_lock_keeps_the_titles() {
        let found = |files: &[&str]| find_lock_reader(folder("plugins", files).iter());
        assert_eq!(found(&["vise-menu.asi", "SpotifyRadioVise.asi"]).as_deref(), Some("SpotifyRadioVise.asi"));
        assert_eq!(found(&["zSpotifyRadioTrial.dll"]).as_deref(), Some("zSpotifyRadioTrial.dll"));
        assert_eq!(found(&["vise-menu.asi", "ViceWaveStandalone.asi", "radio.dll"]), None);
    }

    #[test]
    fn standalone_spawn_spot_is_present_in_deferred_mods() {
        let plan = plan_mods([folder("mods", &["Spawn_Spot.DLL", "winmm.dll"])]);
        assert!(plan.late.contains_library("spawn_spot.dll"));
        assert!(!plan.late.contains_library("winmm.dll"));
    }

    fn late_paths(plan: ModPlan) -> Vec<PathBuf> {
        let mut called = Vec::new();
        plan.late.load_with(|path| {
            called.push(path.to_owned());
            true
        });
        called
    }

    #[test]
    fn only_exact_proxy_names_load_early_and_lookalike_plugins_wait_for_the_title() {
        let plan = plan_mods([folder(
            "mods",
            &[
                "XInputMapper.dll",
                "xinput1_4.dll",
                "XInput9_1_0.dll",
                "xinputplus.dll",
                "nvngx_dlss.dll",
                "nvngx_helper.dll",
                "dxgi.dll",
                "dxgi_wrapper.dll",
            ],
        )]);
        assert_eq!(
            plan.early,
            folder("mods", &["XInput9_1_0.dll", "dxgi.dll", "nvngx_dlss.dll", "xinput1_4.dll"])
        );
        assert!(plan.skipped.is_empty());
        assert_eq!(
            late_paths(plan),
            folder("mods", &["XInputMapper.dll", "dxgi_wrapper.dll", "nvngx_helper.dll", "xinputplus.dll"])
        );
        for name in XINPUT_PROXIES.iter().chain(&OTHER_PROXIES) {
            assert!(is_proxy_dll(name), "{name}");
            assert!(!is_proxy_dll(&name.replace(".dll", "x.dll")), "{name}");
        }
    }

    #[test]
    fn a_plugin_host_xinput_forwarder_in_mods_is_skipped_and_other_proxies_still_load_early() {
        let forwarder = Path::new("mods").join("xinput1_4.dll");
        let plan = plan_mods_with(
            [folder("mods", &["xinput1_4.dll", "dinput8.dll", "PluginHost.dll", "SampleMod.asi"])],
            Some("pluginhost.dll"),
            |path| path == forwarder,
        );
        assert_eq!(plan.skipped, vec![forwarder.clone()]);
        assert_eq!(plan.early, folder("mods", &["dinput8.dll"]));
        assert_eq!(late_paths(plan), folder("mods", &["PluginHost.dll"]));

        let dinput_lookalike = plan_mods_with([folder("mods", &["dinput8.dll"])], Some("pluginhost.dll"), |_| true);
        assert!(dinput_lookalike.skipped.is_empty(), "only an XInput name can be the forwarder");
        assert_eq!(dinput_lookalike.early, folder("mods", &["dinput8.dll"]));
    }

    #[test]
    fn a_skipped_forwarder_leaves_its_name_free_for_a_real_proxy_in_a_later_folder() {
        let forwarder = Path::new("mods").join("xinput1_4.dll");
        let real = Path::new("bin").join("mods").join("XInput1_4.dll");
        let plan = plan_mods_with(
            [folder("mods", &["xinput1_4.dll", "PluginHost.dll"]), vec![real.clone()]],
            Some("pluginhost.dll"),
            |path| path == forwarder,
        );
        assert_eq!(plan.skipped, vec![forwarder]);
        assert_eq!(plan.early, vec![real]);
        assert_eq!(late_paths(plan), folder("mods", &["PluginHost.dll"]));
    }

    #[test]
    fn the_forwarder_check_reads_the_dll_on_disk() {
        let dir = std::env::temp_dir().join(format!("suspect-mods-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wide = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
        let forwarder = dir.join("xinput1_3.dll");
        let plain = dir.join("xinput1_4.dll");
        std::fs::write(&forwarder, [wide("PluginHost.dll"), wide("PluginHostLoader.log")].concat()).unwrap();
        std::fs::write(&plain, wide("XInputGetState")).unwrap();
        let plan = plan_mods_with(
            [vec![forwarder.clone(), plain.clone()]],
            Some("PluginHost.dll"),
            |p| is_plugin_host_forwarder(p, Some("PluginHost.dll")),
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(plan.skipped, vec![forwarder]);
        assert_eq!(plan.early, vec![plain]);
    }

    #[test]
    fn failed_plugin_host_falls_back_to_suspect_for_its_plugins() {
        let plan = plan_mods_with(
            [folder("mods", &["SampleMenu.asi", "PluginHost.dll", "SampleMod.ASI"])],
            Some("pluginhost.dll"),
            |_| false,
        );
        assert!(plan.early.is_empty());
        let mut called = Vec::new();
        plan.late.load_with(|path| {
            called.push(path.to_owned());
            !path.ends_with("PluginHost.dll")
        });
        assert_eq!(called, folder("mods", &["PluginHost.dll", "SampleMenu.asi", "SampleMod.ASI"]));
    }

    #[test]
    fn earliest_folder_wins_and_its_plugin_host_only_owns_that_folders_plugins() {
        let plan = plan_mods_with(
            [
                folder("root", &["PluginHost.dll", "SampleMod.asi", "script_loader.dll"]),
                folder("bin", &["pluginhost.DLL", "SAMPLEMOD.ASI", "script_loader.dll", "Standalone.asi"]),
            ],
            Some("pluginhost.dll"),
            |_| false,
        );
        assert!(plan.early.is_empty());
        let mut called = Vec::new();
        plan.late.load_with(|path| {
            called.push(path.to_owned());
            true
        });
        let mut expected = folder("root", &["PluginHost.dll", "script_loader.dll"]);
        expected.extend(folder("bin", &["Standalone.asi"]));
        assert_eq!(called, expected);
    }
}

#[cfg(test)]
mod mods_folder_tests {
    use super::*;

    /// A program folder with the files VISE puts beside the program, removed when dropped.
    struct Install(PathBuf);

    impl Install {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("suspect-mods-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let install = Self(dir);
            install.put(&[
                "v/suspect-classic.exe",
                "v/xinput1_4.dll",
                "v/vise_core.dll",
                "v/ViceHook.dll",
                "v/plugins/vise-menu.asi",
            ]);
            install
        }

        fn put(&self, files: &[&str]) {
            for file in files {
                let at = self.0.join(file);
                std::fs::create_dir_all(at.parent().unwrap()).unwrap();
                std::fs::write(at, b"x").unwrap();
            }
        }

        /// What would be loaded, in order: early proxies, then the rest.
        fn loaded(&self, asked: Option<&str>, host: Option<&str>) -> Vec<PathBuf> {
            let plan = plan_mods(mod_folders(
                asked.map(|dir| self.0.join(dir)),
                Some(&self.0.join("v")),
                &["Suspect", "VIctorySuspect"].map(|name| self.0.join("local").join(name)),
                host,
            ));
            assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
            let mut loaded = plan.early;
            plan.late.load_with(|path| {
                loaded.push(path.to_owned());
                true
            });
            loaded
        }

        fn at(&self, files: &[&str]) -> Vec<PathBuf> {
            files.iter().map(|file| file.split('/').fold(self.0.clone(), |at, part| at.join(part))).collect()
        }
    }

    impl Drop for Install {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_folder_asked_for_comes_first_and_the_engines_own_follow() {
        let pc = Install::new("order");
        pc.put(&["asked/a.dll", "asked/shared.dll", "mods/b.dll", "mods/SHARED.dll", "v/mods/c.dll", "local/VIctorySuspect/mods/d.dll"]);
        assert_eq!(
            pc.loaded(Some("asked"), None),
            pc.at(&["asked/a.dll", "asked/shared.dll", "mods/b.dll", "v/mods/c.dll", "local/VIctorySuspect/mods/d.dll"])
        );
        assert_eq!(
            pc.loaded(None, None),
            pc.at(&["mods/SHARED.dll", "mods/b.dll", "v/mods/c.dll", "local/VIctorySuspect/mods/d.dll"])
        );
        assert_eq!(pc.loaded(Some("nowhere"), None), pc.loaded(None, None), "a folder that is not there");
        // Suspect's folder under today's name comes before the one it had, which is still read.
        pc.put(&["local/Suspect/mods/D.dll", "local/Suspect/mods/e.dll"]);
        assert_eq!(pc.loaded(None, None)[3..], pc.at(&["local/Suspect/mods/D.dll", "local/Suspect/mods/e.dll"]));
        std::fs::remove_dir_all(pc.0.join("local").join("Suspect")).unwrap();
        // The launcher's folder is the last one too: nothing loads twice.
        assert_eq!(
            pc.loaded(Some("local/VIctorySuspect/mods"), None),
            pc.at(&["local/VIctorySuspect/mods/d.dll", "mods/SHARED.dll", "mods/b.dll", "v/mods/c.dll"])
        );
    }

    #[test]
    fn vises_vicehook_beside_the_program_is_left_to_vise() {
        let pc = Install::new("vise");
        assert_eq!(pc.loaded(None, None), pc.at(&[]), "no mods folder at all");
        pc.put(&["asked/readme.txt", "v/mods/readme.txt"]);
        assert_eq!(pc.loaded(Some("asked"), None), pc.at(&[]), "nothing to load in it");
        pc.put(&["asked/trainer.asi"]);
        assert_eq!(pc.loaded(Some("asked"), None), pc.at(&["asked/trainer.asi"]), "a plugin without a host of its own");
        // Named by the user, it is looked for beside the program as well.
        assert_eq!(pc.loaded(None, Some(MODS_PLUGIN_HOST)), pc.at(&["v/ViceHook.dll"]));
    }

    #[test]
    fn a_plugin_is_left_to_the_vicehook_beside_it() {
        let pc = Install::new("menu");
        pc.put(&["asked/menu.asi", "asked/ViceHook.dll", "asked/trainer.asi"]);
        assert_eq!(pc.loaded(Some("asked"), None), pc.at(&["asked/ViceHook.dll"]));
        let plan = plan_mods(mod_folders(Some(pc.0.join("asked")), Some(&pc.0.join("v")), &[], None));
        let mut tried = Vec::new();
        plan.late.load_with(|path| {
            tried.push(path.to_owned());
            false
        });
        assert_eq!(tried, pc.at(&["asked/ViceHook.dll", "asked/menu.asi", "asked/trainer.asi"]), "the host fails to load");
    }
}

#[cfg(test)]
mod fg_choice_tests {
    use super::*;

    const LEFT: FgChoice = FgChoice { streamline: false, warn: None };

    #[test]
    fn without_the_unlocker_nothing_is_picked_or_warned_of() {
        for backend_named in [false, true] {
            for streamline in [false, true] {
                for proxy in [false, true] {
                    assert_eq!(
                        fg_choice(false, backend_named, streamline, proxy),
                        LEFT,
                        "backend named {backend_named}, Streamline {streamline}, proxy {proxy}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_backend_the_user_named_is_never_replaced() {
        for streamline in [false, true] {
            assert_eq!(fg_choice(true, true, streamline, true), LEFT, "Streamline {streamline}");
            assert_eq!(
                fg_choice(true, true, streamline, false),
                FgChoice { streamline: false, warn: Some(Missing::Proxy) },
                "Streamline {streamline}"
            );
        }
    }

    #[test]
    fn streamline_is_picked_with_the_unlocker_when_both_are_found() {
        assert_eq!(fg_choice(true, false, true, true), FgChoice { streamline: true, warn: None });
    }

    #[test]
    fn what_is_missing_is_warned_of_and_the_backend_left() {
        assert_eq!(fg_choice(true, false, false, true), FgChoice { streamline: false, warn: Some(Missing::Streamline) });
        assert_eq!(fg_choice(true, false, true, false), FgChoice { streamline: false, warn: Some(Missing::Proxy) });
        assert_eq!(fg_choice(true, false, false, false), FgChoice { streamline: false, warn: Some(Missing::Both) });
    }

    #[test]
    fn streamline_is_picked_in_one_combination_of_sixteen() {
        let mut picked = 0;
        for bits in 0..16u32 {
            let on = |bit: u32| bits & (1 << bit) != 0;
            let choice = fg_choice(on(0), on(1), on(2), on(3));
            // Never both a pick and a warning.
            assert!(!(choice.streamline && choice.warn.is_some()), "{bits:04b}");
            picked += u32::from(choice.streamline);
        }
        assert_eq!(picked, 1);
    }

    fn missed(file: &'static str, searched: &[&str]) -> suspect_hle::slfg::MissingFile {
        suspect_hle::slfg::MissingFile { file, searched: searched.iter().map(PathBuf::from).collect() }
    }

    #[test]
    fn the_warning_names_the_missing_streamline_file_and_its_folders() {
        let streamline = missed("sl.interposer.dll", &[r"C:\suspect\bin\streamline", r"C:\suspect\bin\dlss"]);
        let text = fg_warning(Missing::Streamline, Some(&streamline), &[]);
        assert!(text.contains("Streamline's sl.interposer.dll was not found"), "{text}");
        assert!(text.contains(r"C:\suspect\bin\streamline, C:\suspect\bin\dlss"), "{text}");
        assert!(text.contains("SUSPECT_STREAMLINE_DIR"), "{text}");
        assert!(!text.contains("winmm.dll"), "{text}");
        assert_eq!(text.lines().count(), 2, "{text}");
    }

    #[test]
    fn the_warning_names_a_missing_plugin_in_the_folder_found() {
        let streamline = missed("sl.dlss_g.dll", &[r"D:\sl"]);
        let text = fg_warning(Missing::Streamline, Some(&streamline), &[]);
        assert!(text.contains(r"Streamline's sl.dlss_g.dll was not found (looked in: D:\sl)"), "{text}");
    }

    #[test]
    fn the_warning_names_the_missing_proxy_and_where_it_was_looked_for() {
        let proxy = [PathBuf::from(r"C:\suspect\bin\mfg\winmm.dll"), PathBuf::from(r"C:\suspect\mfg\winmm.dll")];
        let text = fg_warning(Missing::Proxy, None, &proxy);
        assert!(text.contains(r"looked for: C:\suspect\bin\mfg\winmm.dll, C:\suspect\mfg\winmm.dll"), "{text}");
        assert!(text.contains("SUSPECT_MFG_UNLOCKER_DLL"), "{text}");
        assert!(!text.contains("Streamline"), "{text}");
        assert_eq!(text.lines().count(), 2, "{text}");
    }

    #[test]
    fn the_warning_of_both_says_each_and_what_to_do_on_indented_lines() {
        let streamline = missed("sl.interposer.dll", &[r"C:\suspect\bin\streamline"]);
        let proxy = [PathBuf::from(r"C:\suspect\bin\mfg\winmm.dll")];
        let text = fg_warning(Missing::Both, Some(&streamline), &proxy);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[0].contains("winmm.dll") && lines[2].contains("Streamline's sl.interposer.dll"), "{text}");
        assert!(!lines[0].starts_with(' ') && lines[1..].iter().all(|l| l.starts_with("  ")), "{text}");
    }

    #[test]
    fn auto_accepts_an_external_proxy_without_probing_dxgi() {
        use suspect_hle::mfg::Mode;
        assert!(mfg_asked_with(true, Mode::Auto));
        assert!(mfg_asked_with(true, Mode::On));
        assert!(!mfg_asked_with(true, Mode::Off));
        assert!(!mfg_asked_with(false, Mode::Auto));
        assert!(mfg_asked_with(false, Mode::On));
        assert!(builtin_mfg_arch(true, false, || panic!("DXGI must wait for the proxy")).is_none());
        assert!(auto_external_mfg_allowed(None, None, None, true));
        assert!(auto_external_mfg_allowed(Some("streamline"), Some("dlss"), Some("2x"), true));
        for backend in ["ngx", "dlss_ngx", " NATIVE ", "mvfg", "fsr", "xess", "off", "0", "false", "no"] {
            assert!(!auto_external_mfg_allowed(Some(backend), None, None, true), "{backend}");
        }
        for generator in ["fsr", "xess", "mvfg"] {
            assert!(!auto_external_mfg_allowed(None, Some(generator), Some("2x"), true), "{generator}");
        }
        for multiplier in ["off", "0", "1x"] {
            assert!(!auto_external_mfg_allowed(None, None, Some(multiplier), true), "{multiplier}");
        }
        assert!(!auto_external_mfg_allowed(None, None, None, false));
        // An explicit path opts in even when discovery finds no file.
        let explicit_dll = true;
        assert!(mfg_asked_with(explicit_dll, Mode::Auto));
        assert!(!mfg_asked_with(explicit_dll, Mode::Off));
    }

    #[test]
    fn a_found_unlocker_yields_to_framewarp_unless_its_dll_is_named() {
        assert!(unlocker_yields_to_framewarp(true, false));
        assert!(!unlocker_yields_to_framewarp(true, true));
        assert!(!unlocker_yields_to_framewarp(false, false));
        assert!(!unlocker_yields_to_framewarp(false, true));
    }

    #[test]
    fn a_proxy_beside_suspect_stands_the_builtin_down_unless_an_external_unlocker_loaded() {
        assert!(proxy_stands_down_builtin(false, false));
        assert!(!proxy_stands_down_builtin(false, true));
        assert!(!proxy_stands_down_builtin(true, false));
        assert!(!proxy_stands_down_builtin(true, true));
    }

    #[test]
    fn builtin_short_circuit_respects_explicit_dll_and_ampere_turing() {
        use suspect_hle::mfg::Arch;
        assert!(should_use_builtin_unlocker(false, false, Arch::Ada));
        assert!(should_use_builtin_unlocker(false, false, Arch::Blackwell));
        assert!(!should_use_builtin_unlocker(false, false, Arch::AmpereTuring));
        assert!(!should_use_builtin_unlocker(false, true, Arch::Ada));
        assert!(!should_use_builtin_unlocker(false, true, Arch::Blackwell));
        assert!(!should_use_builtin_unlocker(true, false, Arch::Ada));
    }

    #[test]
    fn bin_plugin_host_files_picks_only_host_and_asi_plugins() {
        let dir = std::env::temp_dir().join(format!("suspect-bin-ph-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for f in ["SDL3.dll", "PluginHost.dll", "SampleMod.asi", "._foo.dll", "._foo.asi", "suspect-classic.exe"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        let mut got = bin_plugin_host_files(&dir, "pluginhost.dll").expect("should detect beside-exe plugin host");
        got.sort();
        let names: Vec<String> = got.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, vec!["PluginHost.dll", "SampleMod.asi"]);
        let mut all = read_dir_mods(dir.clone()).unwrap();
        all.sort();
        let names: Vec<_> = all.iter().map(|p| p.file_name().unwrap().to_str().unwrap()).collect();
        assert_eq!(names, ["PluginHost.dll", "SDL3.dll", "SampleMod.asi"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn invalid_dll_load_restores_thread_error_mode() {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            GetThreadErrorMode, SEM_FAILCRITICALERRORS, SEM_NOOPENFILEERRORBOX,
        };

        let dir = std::env::temp_dir().join(format!("suspect-invalid-dll-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("invalid.dll");
        std::fs::write(&path, b"not a PE image").unwrap();

        let mode = unsafe { GetThreadErrorMode() };
        let during = without_load_dialogs(|| Ok(unsafe { GetThreadErrorMode() })).unwrap();
        assert_eq!(during, mode | SEM_FAILCRITICALERRORS | SEM_NOOPENFILEERRORBOX);
        assert!(load_library(&path).is_err());
        assert_eq!(unsafe { GetThreadErrorMode() }, mode);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn beside_exe_plugin_host_defers_host_and_delegates_adjacent_asi() {
        let plan = plan_mods_with(
            [
                vec![PathBuf::from(r"bin\mods\script_loader.dll")],
                vec![PathBuf::from(r"bin\PluginHost.dll"), PathBuf::from(r"bin\SampleMod.asi")],
            ],
            Some("pluginhost.dll"),
            |_| false,
        );
        assert!(plan.early.is_empty(), "beside-exe SampleMod.asi must not load early: {:?}", plan.early);
        let mut loaded = Vec::new();
        plan.late.load_with(|p| {
            loaded.push(p.to_path_buf());
            true
        });
        assert_eq!(
            loaded,
            vec![PathBuf::from(r"bin\mods\script_loader.dll"), PathBuf::from(r"bin\PluginHost.dll")]
        );
    }

    #[test]
    fn mfg_candidates_falls_back_to_winmm_beside_exe() {
        if std::env::var_os("SUSPECT_MFG_UNLOCKER_DLL").is_some_and(|v| !v.is_empty()) {
            return;
        }
        let cands = mfg_candidates();
        if let Ok(exe) = std::env::current_exe()
            && let Some(bin_dir) = exe.parent()
        {
            assert_eq!(cands.last(), Some(&bin_dir.join("winmm.dll")));
        }
    }

    #[test]
    fn detects_known_external_achievement_dlls_case_insensitively() {
        for dll in [
            "Achievements.dll",
            "achievements-with-graphics.DLL",
            "LOCAL_ACHIEVEMENTS.dll",
            "ViceTrack.dll",
            "rage9_ach_notifier.dll",
            "Meritline.dll",
        ] {
            let plan = plan_mods_with(
                vec![vec![PathBuf::from(format!(r"mods\{dll}"))]],
                None,
                |_| false,
            );
            assert_eq!(
                detect_external_achievement_mod(&plan).as_deref(),
                Some(dll),
                "expected detection for {dll}"
            );
        }

        let unrelated = plan_mods_with(
            vec![vec![PathBuf::from(r"mods\spawn_spot.dll"), PathBuf::from(r"mods\trainer.asi")]],
            None,
            |_| false,
        );
        assert_eq!(detect_external_achievement_mod(&unrelated), None);
    }
}
