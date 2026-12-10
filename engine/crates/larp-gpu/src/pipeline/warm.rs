//! Engine-owned reuse of a fully verified local startup cache.
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;

use super::created::PrefetchCatalog;

const FILE: &str = "vi-prepared-v2.txt";
const VERSION: &str = "VI_PREPARED_V2";
const CATALOG: [&str; 3] = ["created-pipelines.bin", "created-shaders.bin", "quad-pipelines.txt"];
static PROFILE: OnceLock<blake3::Hash> = OnceLock::new();
static HINT_SCOPE: OnceLock<blake3::Hash> = OnceLock::new();
struct Verified {
    receipt: Receipt,
    catalog: PrefetchCatalog,
}

static CHECK: Mutex<Option<JoinHandle<Result<Verified, String>>>> = Mutex::new(None);
static PREFETCH_CATALOG: Mutex<Option<PrefetchCatalog>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

struct Receipt {
    profile: blake3::Hash,
    driver: String,
    snapshot: blake3::Hash,
    bounds: Bounds,
    ready: usize,
}

#[derive(Clone, Copy)]
struct Bounds {
    prefix: [u64; 3],
    created_by: u128,
}

pub(super) fn arm(title_hash: &str, console: &str, settings: &Path) {
    if !crate::host::on_wine() && !crate::pix::capturing()
        && let Ok(title) = blake3::Hash::from_hex(title_hash)
    {
        let scope = blake3::Hasher::new().update(title.as_bytes()).update(console.as_bytes()).finalize();
        let _ = HINT_SCOPE.set(scope);
    }
    let Some(profile) = profile(title_hash, console, settings) else { return };
    let _ = PROFILE.set(profile);
    if crate::startup::prepare_only()
        || std::env::var_os("LARP_DISCOVERY_ONLY").is_some_and(|v| v == "1")
        || !std::env::var_os("LARP_REUSE_PREPARED").is_some_and(|v| v == "1")
    {
        return;
    }
    let Ok(worker) = std::thread::Builder::new().name("vi-cache-proof".into()).spawn(move || {
        let receipt = verify(profile)?;
        let wanted = prefetch_paths_for_driver(&receipt.driver)
            .map_or_else(Default::default, |(path, previous)| super::required::catalog_scores(&path, previous.as_deref()));
        let catalog = super::created::prime_disk(&wanted)?;
        Ok(Verified { receipt, catalog })
    }) else { return };
    *CHECK.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
}

pub(super) fn active() -> bool {
    ACTIVE.load(Ordering::Acquire)
}

pub(super) fn prefetch_paths() -> Option<(PathBuf, Option<PathBuf>)> {
    prefetch_paths_for_driver(&driver()?)
}

fn prefetch_paths_for_driver(driver: &str) -> Option<(PathBuf, Option<PathBuf>)> {
    let dir = super::blobs::dir()?;
    let filename = |version, scope: &blake3::Hash| {
        let key = blake3::Hasher::new().update(scope.as_bytes()).update(driver.as_bytes()).finalize();
        dir.join(format!("vi-required-v{version}-{}.txt", &key.to_hex()[..24]))
    };
    // Hints only select exact recipes already in this title's catalog. The
    // separate receipt still binds the full renderer package and settings.
    Some((filename(2, HINT_SCOPE.get()?), PROFILE.get().map(|profile| filename(1, profile))))
}

pub(super) fn take_prefetch_catalog() -> Option<PrefetchCatalog> {
    PREFETCH_CATALOG.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Called once at the first title pipeline creation, when its device exists.
pub(super) fn select(scores: &super::required::Scores) -> bool {
    let Some(worker) = CHECK.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
    let result = worker.join().unwrap_or_else(|_| Err("cache validation thread failed".into()));
    match result {
        Ok(Verified { catalog, .. }) if &catalog.exact != scores => {
            tracing::info!("Vi warm startup uses full preparation because learned PSO scores changed during validation");
            false
        }
        Ok(Verified { receipt, catalog }) if driver().as_deref() == Some(receipt.driver.as_str()) => {
            *PREFETCH_CATALOG.lock().unwrap_or_else(|e| e.into_inner()) = Some(catalog);
            ACTIVE.store(true, Ordering::Release);
            println!("VI_PRESTART_WARM reused=1 verified={}", receipt.ready);
            true
        }
        Ok(_) => {
            println!("VI_PRESTART_WARM reused=0 reason=adapter-or-driver-changed");
            false
        }
        Err(error) => {
            tracing::info!(%error, "Vi warm startup uses full preparation");
            false
        }
    }
}

pub(super) fn record(ready: usize, stable: impl FnOnce() -> bool) -> Result<bool, String> {
    let Some(&profile) = PROFILE.get() else { return Ok(true) };
    let (Some(driver), Some(dir)) = (driver(), super::blobs::dir()) else { return Ok(true) };
    let bounds = bounds(dir).map_err(|e| e.to_string())?;
    let snapshot = snapshot(dir, bounds).map_err(|e| e.to_string())?;
    if !stable() {
        return Ok(false);
    }
    let temp = dir.join(format!("{FILE}.{}.tmp", std::process::id()));
    let result = (|| -> io::Result<()> {
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        let [recipes, shaders, quads] = bounds.prefix;
        writeln!(file, "{VERSION} {profile} {driver} {snapshot} {ready} {recipes} {shaders} {quads} {}", bounds.created_by)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, dir.join(FILE))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result.map(|()| true).map_err(|e| e.to_string())
}

fn verify(profile: blake3::Hash) -> Result<Receipt, String> {
    let dir = super::blobs::dir().ok_or("no local pipeline store")?;
    let path = dir.join(FILE);
    let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 384 {
        return Err("invalid prepared cache receipt file".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let receipt = parse(&text).ok_or("invalid prepared cache receipt")?;
    if receipt.profile != profile {
        return Err("package, title or renderer settings changed".into());
    }
    if snapshot(dir, receipt.bounds).map_err(|e| e.to_string())? != receipt.snapshot {
        return Err("prepared cache catalog or blob inventory changed".into());
    }
    Ok(receipt)
}

fn parse(text: &str) -> Option<Receipt> {
    let fields = text.split_whitespace().collect::<Vec<_>>();
    let [version, profile, driver, snapshot, ready, recipes, shaders, quads, created_by] = fields.as_slice()
        else { return None };
    let ready = ready.parse().ok()?;
    if *version != VERSION || driver.len() != 48 || !driver.bytes().all(|b| b.is_ascii_hexdigit()) || ready == 0 {
        return None;
    }
    let prefix = [recipes.parse().ok()?, shaders.parse().ok()?, quads.parse().ok()?];
    let created_by = created_by.parse().ok()?;
    if prefix[0] <= 8 || prefix[1] <= 8 || created_by == 0 {
        return None;
    }
    Some(Receipt {
        profile: blake3::Hash::from_hex(profile).ok()?,
        driver: (*driver).to_owned(),
        snapshot: blake3::Hash::from_hex(snapshot).ok()?,
        bounds: Bounds { prefix, created_by },
        ready,
    })
}

fn profile(title_hash: &str, console: &str, settings: &Path) -> Option<blake3::Hash> {
    if crate::host::on_wine() || crate::pix::capturing() {
        return None;
    }
    let package = std::env::var("LARP_PREPARED_PACKAGE").ok()?;
    let mut hash = blake3::Hasher::new();
    hash.update(blake3::Hash::from_hex(&package).ok()?.as_bytes());
    hash.update(blake3::Hash::from_hex(title_hash).ok()?.as_bytes());
    hash.update(console.as_bytes());
    hash.update_reader(std::fs::File::open(settings).ok()?).ok()?;
    let mut keys: Vec<_> = std::env::vars_os().filter(|(k, _)| {
        let key = k.to_string_lossy();
        (key.starts_with("LARP_") || key.starts_with("D3D12_"))
            && !matches!(key.as_ref(),
                "LARP_START_ACK" | "LARP_DISCOVERY_ONLY" | "LARP_PREPARE_ONLY" | "LARP_REUSE_PREPARED"
                | "LARP_DATA_DIR" | "LARP_CACHE_DIR" | "LARP_LIVE_FILE" | "LARP_MNK_BINDINGS"
                | "LARP_PIPELINE_WAIT_MS" | "LARP_RESTART_THROUGH_LAUNCHER" | "LARP_RESTART_LAUNCHER_SHA256"
                | "LARP_RESTART_PREVIOUS_RUNNER" | "LARP_LAUNCH_TIMING")
    }).collect();
    keys.sort_unstable();
    for (key, value) in keys {
        let key = key.as_encoded_bytes();
        let value = value.as_encoded_bytes();
        hash.update(&(key.len() as u64).to_le_bytes()).update(key);
        hash.update(&(value.len() as u64).to_le_bytes()).update(value);
    }
    Some(hash.finalize())
}

fn driver() -> Option<String> {
    use windows::Win32::Graphics::DXCore::{
        DXCoreCreateAdapterFactory, DXCoreHardwareID, DriverVersion, HardwareID, IDXCoreAdapter, IDXCoreAdapterFactory,
    };
    let host = crate::host::host()?;
    let mut version = 0u64;
    let mut hardware = DXCoreHardwareID::default();
    // SAFETY: the live device yields its adapter LUID. Both property buffers have the documented sizes.
    unsafe {
        let luid = host.device.GetAdapterLuid();
        let factory: IDXCoreAdapterFactory = DXCoreCreateAdapterFactory().ok()?;
        let adapter: IDXCoreAdapter = factory.GetAdapterByLuid(&luid).ok()?;
        adapter.GetProperty(DriverVersion, size_of::<u64>(), (&mut version as *mut u64).cast()).ok()?;
        adapter.GetProperty(HardwareID, size_of::<DXCoreHardwareID>(), (&mut hardware as *mut DXCoreHardwareID).cast()).ok()?;
        (version != 0).then(|| format!(
            "{:08x}{:08x}{:08x}{:08x}{version:016x}", hardware.vendorID, hardware.deviceID, hardware.subSysID, hardware.revision
        ))
    }
}

fn bounds(dir: &Path) -> io::Result<Bounds> {
    let mut prefix = [0; 3];
    for (index, name) in CATALOG.iter().enumerate() {
        match std::fs::symlink_metadata(dir.join(name)) {
            Ok(meta) if meta.is_file() => prefix[index] = meta.len(),
            Err(error) if index == 2 && error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
            _ => return Err(io::Error::other("invalid prepared catalog file")),
        }
    }
    Ok(Bounds { prefix, created_by: stamp(std::time::SystemTime::now())? })
}

fn stamp(time: std::time::SystemTime) -> io::Result<u128> {
    Ok(time.duration_since(std::time::UNIX_EPOCH).map_err(io::Error::other)?.as_nanos())
}

/// Check the exact catalog bytes and blob inventory from the full verified
/// startup. New suffix records and new blob files are not part of that proof.
fn snapshot(dir: &Path, bounds: Bounds) -> io::Result<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    for (name, len) in CATALOG.into_iter().zip(bounds.prefix) {
        hash.update(name.as_bytes()).update(&len.to_le_bytes());
        if len == 0 { continue }
        let path = dir.join(name);
        if !std::fs::symlink_metadata(&path)?.is_file() {
            return Err(io::Error::other("invalid prepared catalog file"));
        }
        let mut reader = std::fs::File::open(path)?.take(len);
        let prefix = blake3::Hasher::new().update_reader(&mut reader)?.finalize();
        if reader.limit() != 0 {
            return Err(io::Error::other("prepared catalog has been shortened"));
        }
        hash.update(prefix.as_bytes());
    }
    let mut buckets: Vec<PathBuf> = std::fs::read_dir(dir.join("blobs"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<_>>()?;
    buckets.retain(|p| hex_name(p, 2));
    buckets.sort_unstable();
    if buckets.is_empty() {
        return Err(io::Error::other("empty prepared blobs"));
    }
    let mut files_in_scope = 0;
    std::thread::scope(|scope| {
        let jobs: Vec<_> = buckets.chunks(buckets.len().div_ceil(4)).map(|chunk| {
            scope.spawn(move || {
                let mut digests = Vec::new();
                for bucket in chunk {
                    let mut files = Vec::new();
                    if !std::fs::symlink_metadata(bucket)?.is_dir() {
                        return Err(io::Error::other("invalid prepared blob bucket"));
                    }
                    for entry in std::fs::read_dir(bucket)? {
                        let entry = entry?;
                        if !hex_name(Path::new(&entry.file_name()), 30) {
                            continue;
                        }
                        let meta = entry.metadata()?;
                        let created = stamp(meta.created()?)?;
                        if created > bounds.created_by {
                            continue;
                        }
                        if !meta.is_file() || meta.len() <= super::blobs::HEADER as u64 {
                            return Err(io::Error::other("invalid prepared blob file"));
                        }
                        files.push((entry.file_name(), meta.len(), stamp(meta.modified()?)?, created));
                    }
                    if files.is_empty() { continue }
                    files.sort_unstable();
                    let mut digest = blake3::Hasher::new();
                    digest.update(bucket.file_name().unwrap().as_encoded_bytes());
                    let count = files.len();
                    for (name, len, modified, created) in files {
                        digest.update(name.as_encoded_bytes()).update(&len.to_le_bytes())
                            .update(&modified.to_le_bytes()).update(&created.to_le_bytes());
                    }
                    digests.push((digest.finalize(), count));
                }
                Ok::<_, io::Error>(digests)
            })
        }).collect();
        for job in jobs {
            for (bucket, count) in job.join().map_err(|_| io::Error::other("prepared blob scan failed"))?? {
                hash.update(bucket.as_bytes());
                files_in_scope += count;
            }
        }
        Ok::<_, io::Error>(())
    })?;
    if files_in_scope == 0 {
        return Err(io::Error::other("empty prepared blob inventory"));
    }
    Ok(hash.finalize())
}

fn hex_name(path: &Path, len: usize) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.len() == len && n.bytes().all(|b| b.is_ascii_hexdigit()))
}
