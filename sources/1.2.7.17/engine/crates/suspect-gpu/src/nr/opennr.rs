//! DLSS 5 neural rendering on RTX 20, 30 and 40 cards with the openNR build, off unless
//! `[suspect] neural_rendering_route = "opennr"` (`SUSPECT_DLSS_NR_ROUTE`) asks for it. NGX, the engine's own way,
//! takes only the model NVIDIA signed, which is for RTX 50.
//!
//! openNR (https://github.com/clshortfuse/openNR) rebuilds that model for the older cards from the player's own copy.
//! Only one build of it is taken, by its SHA-256 ([`digest`]), from `dlss-nr-compat\nvngx_dlssnr.dll` beside the
//! program: a file of a local disk, reached through no link, held open against a change from the check until the
//! process ends. Its functions are called directly, outside NGX, with parameter maps of NGX's core.
//!
//! What stands between a player and a card that hangs: a driver of 610.88 or newer (older ones have been seen to
//! hang), nothing while NVIDIA's generation past the card's own runs through the MFG Unlocker, no feature made or run
//! while the card is short of memory, and a mark on disk while the model is in use: found at a start, the session
//! before did not end well and the model stays off for that run.
//!
//! From VIctory Suspect 2.0.0 (GPL-3.0-or-later): the direct calls by @Git-Uzair and @morphberry, the session mark
//! after @0xNic11, the unlocker rule by @HombaGay420. There the model ran on the finished picture at the present; here
//! it takes the engine's place for it, over the upscaler's picture, with what the engine gives NVIDIA's.

mod caller;
mod digest;

use std::ffi::{OsString, c_void};
use std::fs::{File, OpenOptions};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::atomic::{AtomicBool, Ordering::{AcqRel, Relaxed, Release}};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::ID3D12Device;
use windows::core::Interface;
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

use crate::dlss::{CreateFeature, EvaluateFeature, Map, NGX_VERSION_API, Ngx, Params, ReleaseFeature, export, succeeded};
use crate::mfg::Arch;

/// The folder beside the program and the file in it.
pub const FOLDER: &str = "dlss-nr-compat";
const FILE: &str = super::DLL_NAME;
const MIN_DRIVER: u32 = 61088;
const OUT_OF_DATE: u32 = 0xBAD0_000C;

const NOT_LOCAL: &str = "openNR needs a local folder without links";
const UNVERIFIED: &str = "the openNR file in dlss-nr-compat cannot be checked";
const MISSING: &str = "no openNR build in dlss-nr-compat beside the program";
const BAD_HASH: &str = "the file in dlss-nr-compat is not the openNR 310.9.16 build";
const SHORT: &str = "paused while the card is short of memory";
const BESIDE: &str = "paused while the MFG Unlocker's frames are generated";
const UPDATE: &str = "openNR needs the NVIDIA driver 610.88 or newer";

/// Whether the player chose this route.
pub(super) fn wanted() -> bool {
    static WANTED: OnceLock<bool> = OnceLock::new();
    *WANTED.get_or_init(|| parse_route(std::env::var("SUSPECT_DLSS_NR_ROUTE").ok().as_deref()))
}

fn parse_route(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim().eq_ignore_ascii_case("opennr"))
}

// ------------------------------------------------------------------ the file

fn drive_letter(path: &Path) -> Option<u8> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => Some(drive),
        _ => None,
    }
}

/// An absolute path on a drive of this PC's: no share, no drive letter that stands for a folder, no stream.
fn local(path: &Path) -> bool {
    let Some(drive) = drive_letter(path) else {
        return false;
    };
    if !path.has_root()
        || !path
            .components()
            .skip(2)
            .all(|c| matches!(c, Component::Normal(name) if !name.as_encoded_bytes().contains(&b':')))
    {
        return false;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryDosDeviceW(name: *const u16, target: *mut u16, len: u32) -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    let name = [u16::from(drive), b':' as u16, 0];
    let mut target = [0u16; 1024];
    // SAFETY: a terminated drive name and a writable buffer of the length given.
    let n = unsafe { QueryDosDeviceW(name.as_ptr(), target.as_mut_ptr(), target.len() as u32) };
    let first = target[..n as usize].split(|&c| c == 0).next().unwrap_or_default();
    if !String::from_utf16_lossy(first).strip_prefix(r"\Device\").is_some_and(|s| !s.is_empty() && !s.contains('\\')) {
        return false;
    }
    let root = [u16::from(drive), b':' as u16, b'\\' as u16, 0];
    // SAFETY: a terminated drive root. Removable, fixed and RAM disks.
    matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6)
}

fn check_component(attributes: u32, is_directory: bool, directory: bool) -> Result<(), &'static str> {
    const REPARSE_POINT: u32 = 0x400;
    if attributes & REPARSE_POINT != 0 || is_directory != directory { Err(NOT_LOCAL) } else { Ok(()) }
}

/// Opens one part of a path without following a link, shared for reading alone, so that it stays what was checked.
fn open_component(path: &Path, directory: bool) -> Result<Option<File>, &'static str> {
    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    let mut options = OpenOptions::new();
    options.read(true).share_mode(1).custom_flags(OPEN_REPARSE_POINT | BACKUP_SEMANTICS);
    if directory {
        options.access_mode(0x81); // FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY
    }
    let file = match options.open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(UNVERIFIED),
    };
    let metadata = file.metadata().map_err(|_| UNVERIFIED)?;
    check_component(metadata.file_attributes(), metadata.is_dir(), directory)?;
    Ok(Some(file))
}

fn resolved_path(file: &File) -> Result<PathBuf, &'static str> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFinalPathNameByHandleW(file: RawHandle, path: *mut u16, len: u32, flags: u32) -> u32;
    }
    let mut path = vec![0u16; 32768];
    // SAFETY: a live handle and a writable buffer of the length given.
    let n = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), path.len() as u32, 0) } as usize;
    if n == 0 || n >= path.len() { Err(UNVERIFIED) } else { Ok(OsString::from_wide(&path[..n]).into()) }
}

/// The volume's serial and the file's 128-bit number.
fn file_id(file: &File) -> Result<[u64; 3], &'static str> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(file: RawHandle, class: i32, data: *mut u8, size: u32) -> i32;
    }
    let mut id = [0u64; 3];
    // SAFETY: `FileIdInfo` (18), a live handle and an aligned output of its size.
    let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), 18, id.as_mut_ptr().cast(), size_of_val(&id) as u32) };
    (ok != 0).then_some(id).ok_or(UNVERIFIED)
}

fn same_location(path: &Path, resolved: &Path) -> bool {
    let name = |c: Component<'_>| c.as_os_str().to_ascii_lowercase();
    local(resolved)
        && drive_letter(resolved) == drive_letter(path)
        && resolved.components().skip(2).map(name).eq(path.components().skip(2).map(name))
}

/// The checked file, and every folder above it, held open.
struct Pinned {
    path: PathBuf,
    _parents: Vec<File>,
    file: File,
}

impl Pinned {
    fn open(folder: &Path) -> Result<Self, &'static str> {
        if !local(folder) {
            return Err(NOT_LOCAL);
        }
        let mut parents = Vec::new();
        for parent in folder.ancestors().collect::<Vec<_>>().into_iter().rev() {
            parents.push(open_component(parent, true)?.ok_or(MISSING)?);
        }
        let path = folder.join(FILE);
        let file = open_component(&path, false)?.ok_or(MISSING)?;
        if !same_location(&path, &resolved_path(&file)?) {
            return Err(NOT_LOCAL);
        }
        // The held file itself is read, never one opened anew by its name.
        let hash = digest::sha256(&file).ok_or(UNVERIFIED)?;
        if !digest::allowed(&hash) {
            return Err(BAD_HASH);
        }
        let pinned = Self { path, _parents: parents, file };
        pinned.recheck(&pinned.path)?;
        Ok(pinned)
    }

    fn recheck(&self, path: &Path) -> Result<(), &'static str> {
        let now = open_component(path, false)?.ok_or(UNVERIFIED)?;
        if file_id(&now)? == file_id(&self.file)? { Ok(()) } else { Err(UNVERIFIED) }
    }
}

// --------------------------------------------------------------- the card

fn card_takes_it(arch: Arch, wine: bool) -> Result<(), &'static str> {
    match arch {
        Arch::Ada | Arch::AmpereTuring if !wine => Ok(()),
        Arch::Blackwell => Err("openNR is for RTX 20, 30 and 40; this card runs NVIDIA's own model"),
        _ => Err("openNR needs an RTX 20, 30 or 40 card on Windows"),
    }
}

/// `NvAPI_SYS_GetDriverAndBranchVersion`: 61088 is 610.88.
fn driver_version() -> Option<u32> {
    let query = crate::nvapi::query_interface(0x2926_AAAD)?;
    let mut version = 0;
    let mut branch = [0u8; 64];
    // SAFETY: the function's two outputs, of the sizes NVAPI declares.
    let status = unsafe {
        let get: unsafe extern "C" fn(*mut u32, *mut u8) -> i32 = std::mem::transmute(query);
        get(&mut version, branch.as_mut_ptr())
    };
    (status == 0 && version != 0).then_some(version)
}

fn driver_is_new_enough(version: Option<u32>) -> Result<(), &'static str> {
    match version {
        Some(version) if version >= MIN_DRIVER => Ok(()),
        Some(_) => Err(UPDATE),
        // Not knowing it does not make it safe.
        None => Err("the NVIDIA driver's version cannot be read, which openNR needs"),
    }
}

/// Whether the model must not run beside the frames generated now: with the MFG Unlocker in, NVIDIA's generation past
/// what the card has of its own (none before RTX 40, one there).
fn conflicts(arch: Arch, unlocker: bool, generated: u32) -> bool {
    unlocker
        && match arch {
            Arch::Ada => generated > 1,
            Arch::AmpereTuring => generated > 0,
            _ => false,
        }
}

fn dlss_frames_now() -> u32 {
    let ngx = if crate::dlssfg::running() == Some(crate::dlssfg::Generator::Dlss) { crate::dlssfg::generated_each() } else { 0 };
    dlss_frames(crate::dlssfg::asked_of_dlss(), ngx, crate::slfg::shown_per_frame())
}

/// The most of the frames asked of DLSS, generated by it through NGX and shown for each of the title's by Streamline:
/// the model runs before the present that takes a switch, so both sides of one count.
fn dlss_frames(asked: u32, ngx: u32, shown: u32) -> u32 {
    asked.max(ngx).max(shown.saturating_sub(1))
}

/// Room for the model's pictures at least, `work` pixels of it, within the card's budget.
pub(super) fn fits(figures: Option<crate::cardmem::Figures>, work: [u32; 2]) -> bool {
    let bytes = u64::from(work[0]) * u64::from(work[1]) * 24;
    figures.is_some_and(|f| f.budget > f.used && f.budget - f.used >= bytes)
}

// -------------------------------------------------------- the mark on disk

/// Where the mark is; given before the title runs.
static MARK: OnceLock<PathBuf> = OnceLock::new();
static MARKED: AtomicBool = AtomicBool::new(false);

/// Before the title runs: where the mark of a session with the model goes. One left there by a session that did not end
/// well is taken away and keeps the model off for this run.
pub fn session_mark(path: PathBuf) {
    // The variable itself: the engine's settings are read once, and not before the card is known.
    if !wanted() || !super::parse_enabled(std::env::var("SUSPECT_DLSS_NR").ok().as_deref()) {
        return;
    }
    if consume(&path) {
        super::give_up("the last session with openNR did not end well, so it stays off for this one".to_owned());
    }
    let _ = MARK.set(path);
}

fn consume(path: &Path) -> bool {
    path.symlink_metadata().is_ok() && std::fs::remove_file(path).is_ok()
}

fn mark(evidence: &str) -> Result<(), String> {
    let Some(path) = MARK.get() else { return Ok(()) };
    let write = || {
        let mut file = OpenOptions::new().write(true).create(true).truncate(true).open(path)?;
        std::io::Write::write_all(&mut file, evidence.as_bytes())?;
        file.sync_all()
    };
    write().map_err(|e| format!("the mark of a session with openNR cannot be written ({e})"))?;
    MARKED.store(true, Relaxed);
    Ok(())
}

/// At the end of the process with exit code `code`. Only 0 is an orderly one: after any other the mark stays, and the
/// next start leaves the model off.
pub fn session_ended(code: u32) {
    if let Some(path) = MARK.get() {
        unmark(code, &MARKED, path);
    }
}

fn unmark(code: u32, marked: &AtomicBool, path: &Path) {
    if code == 0 && marked.swap(false, Relaxed) {
        let _ = std::fs::remove_file(path);
    }
}

// ------------------------------------------------------------- the session

type Init = unsafe extern "C" fn(u64, *const u16, *mut c_void, u32, *mut Params) -> u32;
type Shutdown = unsafe extern "C" fn(*mut c_void) -> u32;
const APP_ID: u64 = 0x2448_0451;

/// The one session of the process. A second beside it would find the module's imports taken already, and the end of the
/// first would shut the module down under it.
struct Alone(());

static TAKEN: AtomicBool = AtomicBool::new(false);

impl Alone {
    fn take() -> Option<Self> {
        (!TAKEN.swap(true, AcqRel)).then(|| Self(()))
    }
}

impl Drop for Alone {
    fn drop(&mut self) {
        TAKEN.store(false, Release);
    }
}

struct Library(usize);

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: our one reference of `LoadLibraryExW`'s.
        unsafe { FreeLibrary(self.0 as _) };
    }
}

/// A capability map of the core's, which gives it back.
struct Capabilities {
    map: Map,
    destroy: crate::dlss::DestroyParams,
}

impl Capabilities {
    fn new(ngx: &Ngx) -> Result<Self, &'static str> {
        let _held = crate::dlss::lock();
        let mut params = std::ptr::null_mut();
        // SAFETY: the core writes a map's pointer.
        let result = unsafe { (ngx.capability)(&mut params) };
        if result == OUT_OF_DATE {
            return Err(UPDATE);
        }
        if !succeeded(result) || params.is_null() {
            return Err("NGX gave no parameters for openNR");
        }
        let caps = Self { map: Map { params, layout: ngx.layout }, destroy: ngx.destroy };
        let old = caps.map.get_i32(c"DLSSNR.NeedsUpdatedDriver").is_some_and(|v| v != 0)
            || caps.map.get_i32(c"DLSSNR.FeatureInitResult").is_some_and(|v| v as u32 == OUT_OF_DATE);
        drop(_held);
        if old { Err(UPDATE) } else { Ok(caps) }
    }
}

impl Drop for Capabilities {
    fn drop(&mut self) {
        let _held = crate::dlss::lock();
        // SAFETY: our map, given back to the core that made it.
        unsafe { (self.destroy)(self.map.params) };
    }
}

/// The loaded build, ready on the device. Every feature made with it holds it; the last to go shuts it down.
pub(super) struct Session {
    create: CreateFeature,
    evaluate: EvaluateFeature,
    release: ReleaseFeature,
    shutdown: Shutdown,
    device: ID3D12Device,
    // Dropped in this order after the shutdown: the module stays until its maps are gone and its imports put back.
    _caps: Capabilities,
    _imports: caller::Imports,
    _library: Library,
    _alone: Alone,
}

// SAFETY: D3D12 objects are free-threaded; the module's functions and maps are used under NGX's lock.
unsafe impl Send for Session {}
// SAFETY: as above.
unsafe impl Sync for Session {}

impl Drop for Session {
    fn drop(&mut self) {
        let _held = crate::dlss::lock();
        // SAFETY: made on this device; no feature of it is left (each holds the session).
        let result = caller::scoped(|| unsafe { (self.shutdown)(self.device.as_raw()) });
        if !succeeded(result) {
            tracing::warn!(result, "DLSS 5 neural rendering: openNR did not shut down well");
        }
    }
}

impl Session {
    /// `alone` outlives all of the session, also of one that does not open.
    fn open(alone: Alone, pinned: &Pinned, device: &ID3D12Device, ngx: &Ngx) -> Result<Self, String> {
        let caps = Capabilities::new(ngx)?;
        let path: Vec<_> = pinned.path.as_os_str().encode_wide().chain(Some(0)).collect();
        pinned.recheck(&pinned.path)?;
        // SAFETY: an absolute path to the checked file, still held. What it needs is looked for in the system folder
        // alone.
        let module = unsafe { LoadLibraryExW(path.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if module.is_null() {
            return Err(format!("openNR does not load ({})", std::io::Error::last_os_error()));
        }
        let library = Library(module as usize);
        let mut loaded = vec![0u16; 32768];
        // SAFETY: the module just loaded and a writable buffer of the length given.
        let n = unsafe { GetModuleFileNameW(module, loaded.as_mut_ptr(), loaded.len() as u32) } as usize;
        if n == 0 || n >= loaded.len() {
            return Err(UNVERIFIED.into());
        }
        let actual = PathBuf::from(OsString::from_wide(&loaded[..n]));
        if !same_location(&pinned.path, &actual) {
            return Err(UNVERIFIED.into());
        }
        pinned.recheck(&actual)?;
        let init = export(library.0, c"NVSDK_NGX_D3D12_Init_Ext")?;
        let create = export(library.0, c"NVSDK_NGX_D3D12_CreateFeature")?;
        let evaluate = export(library.0, c"NVSDK_NGX_D3D12_EvaluateFeature")?;
        let release = export(library.0, c"NVSDK_NGX_D3D12_ReleaseFeature")?;
        let shutdown = export(library.0, c"NVSDK_NGX_D3D12_Shutdown1")?;
        // SAFETY: the D3D12 exports of the one build taken, of these signatures.
        let (init, create, evaluate, release, shutdown) = unsafe {
            (
                std::mem::transmute::<usize, Init>(init),
                std::mem::transmute::<usize, CreateFeature>(create),
                std::mem::transmute::<usize, EvaluateFeature>(evaluate),
                std::mem::transmute::<usize, ReleaseFeature>(release),
                std::mem::transmute::<usize, Shutdown>(shutdown),
            )
        };
        // SAFETY: the module lives until `library` goes, after `imports`.
        let imports = unsafe { caller::Imports::install(module) }?;
        let data: Vec<_> = std::env::temp_dir().as_os_str().encode_wide().chain(Some(0)).collect();
        let result = {
            let _held = crate::dlss::lock();
            // SAFETY: a live device, a terminated folder and a map kept until after the shutdown.
            caller::scoped(|| unsafe { init(APP_ID, data.as_ptr(), device.as_raw(), NGX_VERSION_API, caps.map.params) })
        };
        if result == OUT_OF_DATE {
            return Err(UPDATE.into());
        }
        if !succeeded(result) {
            return Err(format!("openNR refused the device ({result:#x})"));
        }
        Ok(Self {
            create,
            evaluate,
            release,
            shutdown,
            device: device.clone(),
            _caps: caps,
            _imports: imports,
            _library: library,
            _alone: alone,
        })
    }

    /// Makes the feature: as [`CreateFeature`], NGX's lock held by the caller.
    ///
    /// # Safety
    /// As the function's: an open list, a live map and a writable handle.
    pub(super) unsafe fn create(&self, list: *mut c_void, feature: i32, params: *mut Params, handle: *mut *mut c_void) -> u32 {
        // SAFETY: the caller's.
        caller::scoped(|| unsafe { (self.create)(list, feature, params, handle) })
    }

    /// # Safety
    /// As [`EvaluateFeature`], with a handle of this session's and NGX's lock held.
    pub(super) unsafe fn evaluate(&self, list: *mut c_void, handle: *const c_void, params: *const Params) -> u32 {
        // SAFETY: the caller's.
        caller::scoped(|| unsafe { (self.evaluate)(list, handle, params, std::ptr::null()) })
    }

    /// # Safety
    /// As [`ReleaseFeature`], with a handle of this session's and NGX's lock held.
    pub(super) unsafe fn release(&self, handle: *mut c_void) {
        // SAFETY: the caller's.
        let result = caller::scoped(|| unsafe { (self.release)(handle) });
        if !succeeded(result) {
            tracing::warn!(result, "DLSS 5 neural rendering: openNR did not let go of a feature well");
        }
    }
}

/// What the model reads at its making beside the engine's own values: it is on, and there is no interface or mask.
pub(super) fn configure(map: &Map) {
    map.set_u32(c"DLSSNR.Enabled", 1);
    map.set_u32(c"DLSSNR.UICorrection", 1);
    for name in [c"DLSSNR.ControlMask", c"DLSSNR.UI", c"DLSSNR.UIAlpha", c"DLSSNR.Backbuffer"] {
        map.set_resource(name, std::ptr::null_mut());
    }
    for plane in ["UI", "UIAlpha", "Backbuffer"] {
        for part in ["BaseX", "BaseY", "Width", "Height"] {
            let name = std::ffi::CString::new(format!("DLSSNR.{plane}Subrect{part}")).unwrap_or_default();
            map.set_u32(&name, 0);
        }
    }
}

static CHECKED: OnceLock<Result<Pinned, &'static str>> = OnceLock::new();
static OPEN: Mutex<Option<Arc<Session>>> = Mutex::new(None);

/// The session for this frame: `Ok(None)` while the file is being checked (a thread of its own reads its 270 MB once),
/// the card is short of memory, the generated frames rule it out, or lists in flight still hold the session before; an
/// error ends it for the run.
pub(super) fn session(device: &ID3D12Device, ngx: &Ngx, work: [u32; 2]) -> Result<Option<Arc<Session>>, String> {
    let arch = crate::mfg::arch();
    let unlocker = crate::mfg::gate_patched() || crate::mfg::external_loaded();
    if conflicts(arch, unlocker, dlss_frames_now()) {
        said(BESIDE);
        return Ok(None);
    }
    match super::pause::turn(work) {
        super::pause::Turn::Runs => {}
        turn => {
            if turn == super::pause::Turn::LetGo {
                super::let_go();
            }
            said(SHORT);
            return Ok(None);
        }
    }
    if let Some(open) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        runs();
        return Ok(Some(open.clone()));
    }
    let Some(checked) = CHECKED.get() else {
        static STARTED: AtomicBool = AtomicBool::new(false);
        if !STARTED.swap(true, Relaxed) {
            card_takes_it(arch, crate::host::on_wine())?;
            driver_is_new_enough(driver_version())?;
            let check = || {
                let folder = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(FOLDER)));
                let _ = CHECKED.set(folder.ok_or(MISSING).and_then(|folder| Pinned::open(&folder)));
            };
            std::thread::Builder::new().name("suspect-opennr-check".into()).spawn(check).map_err(|e| e.to_string())?;
            said("waits for the check of its file");
        }
        return Ok(None);
    };
    let pinned = checked.as_ref().map_err(|why| (*why).to_owned())?;
    if !fits(crate::cardmem::figures_readonly(false), work) {
        said("waits for room in the card's memory");
        return Ok(None);
    }
    let Some(alone) = Alone::take() else {
        said("waits for the lists that still use its last session");
        return Ok(None);
    };
    mark(&format!("openNR 310.9.16, driver {:?}, {}x{}\n", driver_version(), work[0], work[1]))?;
    let session = Arc::new(Session::open(alone, pinned, device, ngx)?);
    tracing::info!(driver = ?driver_version(), "DLSS 5 neural rendering: runs with openNR (SUSPECT_DLSS_NR_ROUTE)");
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(session.clone());
    runs();
    Ok(Some(session))
}

/// Lets go of the session once nothing of it is in use.
pub(super) fn clear() {
    if let Some(open) = OPEN.lock().unwrap_or_else(|e| e.into_inner()).take() {
        crate::host::retire(open);
    }
}

/// Why the model does not run at the moment, for the menu.
static PAUSED: Mutex<Option<&'static str>> = Mutex::new(None);

pub(super) fn paused() -> Option<&'static str> {
    *PAUSED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The text of the menu for it, where it has one of its own.
pub(super) fn paused_text() -> Option<&'static str> {
    match paused()? {
        SHORT => Some("running.why.nr_paused_memory"),
        BESIDE => Some("running.why.nr_paused_direct"),
        _ => None,
    }
}

fn runs() {
    *PAUSED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Each reason once in the log; the last one stays for the menu.
fn said(what: &'static str) {
    *PAUSED.lock().unwrap_or_else(|e| e.into_inner()) = Some(what);
    static SAID: Mutex<Vec<&str>> = Mutex::new(Vec::new());
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if !said.contains(&what) {
        said.push(what);
        tracing::info!("DLSS 5 neural rendering: openNR {what}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_its_own_word_chooses_the_route() {
        for text in [None, Some(""), Some("nvidia"), Some("1"), Some("on")] {
            assert!(!parse_route(text), "{text:?}");
        }
        assert!(parse_route(Some("opennr")) && parse_route(Some(" OpenNR ")));
    }

    #[test]
    fn it_is_for_the_cards_before_rtx_50_on_windows_with_a_known_new_driver() {
        assert!(card_takes_it(Arch::AmpereTuring, false).is_ok() && card_takes_it(Arch::Ada, false).is_ok());
        for (arch, wine) in [(Arch::Blackwell, false), (Arch::Other, false), (Arch::Ada, true)] {
            assert!(card_takes_it(arch, wine).is_err(), "{arch:?} {wine}");
        }
        assert!(driver_is_new_enough(Some(MIN_DRIVER)).is_ok());
        assert_eq!(driver_is_new_enough(Some(MIN_DRIVER - 1)), Err(UPDATE));
        assert!(driver_is_new_enough(None).is_err());
    }

    #[test]
    fn frames_past_the_cards_own_rule_it_out_only_with_the_unlocker() {
        for generated in 0..=3 {
            assert!(!conflicts(Arch::AmpereTuring, false, generated));
            assert_eq!(conflicts(Arch::AmpereTuring, true, generated), generated > 0);
            assert_eq!(conflicts(Arch::Ada, true, generated), generated > 1);
        }
    }

    #[test]
    fn frames_count_on_both_sides_of_a_switch() {
        for (asked, ngx, shown, most) in [(0, 0, 1, 0), (1, 0, 1, 1), (0, 1, 1, 1), (0, 0, 3, 2), (1, 3, 1, 3), (2, 0, 2, 2)] {
            assert_eq!(dlss_frames(asked, ngx, shown), most, "{asked} {ngx} {shown}");
        }
    }

    #[test]
    fn a_session_waits_until_the_one_before_is_gone() {
        let first = Alone::take().expect("none yet");
        assert!(Alone::take().is_none() && Alone::take().is_none(), "asking takes nothing from the first");
        drop(first);
        assert!(Alone::take().is_some());
    }

    #[test]
    fn a_link_or_a_folder_in_the_files_place_is_refused() {
        assert_eq!(check_component(0x410, true, true), Err(NOT_LOCAL));
        assert_eq!(check_component(0x420, false, false), Err(NOT_LOCAL));
        assert_eq!(check_component(0x10, true, false), Err(NOT_LOCAL));
        assert_eq!(check_component(0x20, false, true), Err(NOT_LOCAL));
        assert_eq!((check_component(0x10, true, true), check_component(0x20, false, false)), (Ok(()), Ok(())));
        for path in [r"\\server\share\x", r"relative\x", r"C:x", r"C:\a\b:stream"] {
            assert!(!local(Path::new(path)), "{path}");
        }
    }

    #[test]
    fn a_missing_or_another_file_is_not_loaded() {
        let folder = std::env::temp_dir().join(format!("suspect-opennr-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        let folder = folder.canonicalize().expect("its real path");
        assert_eq!(Pinned::open(&folder).err(), Some(MISSING));
        std::fs::write(folder.join(FILE), b"MZ, but not openNR").expect("written");
        assert_eq!(Pinned::open(&folder).err(), Some(BAD_HASH));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_menu_hears_why_it_does_not_run_until_it_does() {
        said(SHORT);
        assert_eq!(paused(), Some(SHORT));
        assert!(super::super::status_with(None, 5, paused()).contains("openNR paused"));
        assert_eq!(paused_text(), Some("running.why.nr_paused_memory"));
        said(BESIDE);
        assert_eq!(paused_text(), Some("running.why.nr_paused_direct"));
        for key in ["running.why.nr_paused_memory", "running.why.nr_paused_direct"] {
            assert_ne!(suspect_core::i18n::own::text(key), key, "it has its text");
        }
        said("waits for room in the card's memory");
        assert_eq!(paused_text(), None);
        runs();
        assert_eq!((paused(), paused_text()), (None, None));
        assert_eq!(super::super::status_with(None, 5, paused()), "DLSS 5 neural rendering active.");
    }

    #[test]
    fn a_mark_left_behind_is_taken_away_once() {
        let path = std::env::temp_dir().join(format!("suspect-opennr-mark-{}", std::process::id()));
        std::fs::write(&path, b"").expect("written");
        assert!(consume(&path), "even an empty one");
        assert!(!consume(&path));
    }

    #[test]
    fn only_an_orderly_end_takes_the_mark_away() {
        let path = std::env::temp_dir().join(format!("suspect-opennr-end-{}", std::process::id()));
        std::fs::write(&path, b"in use").expect("written");
        let marked = AtomicBool::new(true);
        for code in [1, 3, 0xC000_0005, u32::MAX] {
            unmark(code, &marked, &path);
            assert!(path.exists(), "{code:#x}");
        }
        unmark(0, &marked, &path);
        assert!(!path.exists());
        std::fs::write(&path, b"of another run").expect("written");
        unmark(0, &marked, &path);
        assert!(path.exists(), "a mark this run did not make stays");
        let _ = std::fs::remove_file(&path);
    }

    /// The build named by `SUSPECT_TEST_OPENNR` (its folder) on this PC's card: loaded, a feature made, run over a
    /// picture in the upscaler's format with the engine's values, and let go. Nothing is shown.
    #[test]
    #[ignore = "needs an RTX 20, 30 or 40 card, a driver of 610.88 or newer and the openNR build"]
    fn the_real_build_runs_on_the_card() {
        let folder = PathBuf::from(std::env::var_os("SUSPECT_TEST_OPENNR").expect("SUSPECT_TEST_OPENNR"));
        suspect_core::logging::init();
        let device = &crate::host::host().expect("a device").device;
        card_takes_it(crate::mfg::arch(), crate::host::on_wine()).expect("the card");
        driver_is_new_enough(driver_version()).expect("the driver");
        let pinned = Pinned::open(&folder).expect("the build");
        let ngx = crate::dlss::core_for_test().expect("NGX's core");
        let session = Arc::new(Session::open(Alone::take().expect("no other"), &pinned, device, &ngx).expect("the session"));
        super::super::tests::runs_over_a_picture(device, &ngx, session);
    }
}