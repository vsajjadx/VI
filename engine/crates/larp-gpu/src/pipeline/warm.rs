//! Engine-owned reuse of a fully verified local startup cache.
use std::ffi::OsString;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread::JoinHandle;

use super::created::PrefetchCatalog;

const FILE: &str = "vi-prepared-v2.txt";
const VERSION: &str = "VI_PREPARED_V2";
const CATALOG: [&str; 3] = ["created-pipelines.bin", "created-shaders.bin", "quad-pipelines.txt"];
// Keep the exact v2 proof (and its legacy hint key) separate from the
// renderer-only proof. Only a completed full startup can issue either.
#[derive(Clone, Copy)]
struct Profile {
    exact: blake3::Hash,
    renderer: blake3::Hash,
}

static PROFILE: OnceLock<Profile> = OnceLock::new();
static HINT_SCOPE: OnceLock<blake3::Hash> = OnceLock::new();
struct Verified {
    local: super::required::Scores,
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

fn peer_scope(title: &blake3::Hash, console: &str) -> Option<blake3::Hash> {
    use crate::console::Console;
    (console == Console::SeriesX.name()).then(|| {
        blake3::Hasher::new().update(title.as_bytes()).update(Console::SeriesS.name().as_bytes()).finalize()
    })
}

fn hint_name(version: u32, scope: &blake3::Hash, driver: &str) -> String {
    let key = blake3::Hasher::new().update(scope.as_bytes()).update(driver.as_bytes()).finalize();
    format!("vi-required-v{version}-{}.txt", &key.to_hex()[..24])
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
    if !reuse_allowed() {
        return;
    }
    let peer = blake3::Hash::from_hex(title_hash).ok().and_then(|title| peer_scope(&title, console));
    let Ok(worker) = std::thread::Builder::new().name("vi-cache-proof".into()).spawn(move || {
        let receipt = verify(profile)?;
        let (local, candidates, room) = prefetch_paths_for_driver(&receipt.driver)
            .map_or_else(Default::default, |(path, previous)| {
                let hints = peer.map(|scope| path.with_file_name(hint_name(2, &scope, &receipt.driver)));
                super::required::warm_scores(&path, previous.as_deref(), hints.as_deref())
            });
        let catalog = super::created::prime_disk(&local, &candidates, room)?;
        Ok(Verified { receipt, catalog, local })
    }) else { return };
    *CHECK.lock().unwrap_or_else(|e| e.into_inner()) = Some(worker);
}

pub(super) fn reuse_allowed() -> bool {
    PROFILE.get().is_some() && !crate::startup::prepare_only()
        && !std::env::var_os("LARP_DISCOVERY_ONLY").is_some_and(|v| v == "1")
        && std::env::var_os("LARP_REUSE_PREPARED").is_some_and(|v| v == "1")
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
        dir.join(hint_name(version, scope, driver))
    };
    // Hints only select exact recipes already in this title's catalog. The
    // separate receipt still binds the full renderer package and settings.
    Some((filename(2, HINT_SCOPE.get()?), PROFILE.get().map(|profile| filename(1, &profile.exact))))
}

pub(super) fn take_prefetch_catalog() -> Option<PrefetchCatalog> {
    PREFETCH_CATALOG.lock().unwrap_or_else(|e| e.into_inner()).take()
}

/// Called once at the first title pipeline creation, when its device exists.
pub(super) fn select(scores: &mut super::required::Scores) -> bool {
    let Some(worker) = CHECK.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
    let result = worker.join().unwrap_or_else(|_| Err("cache validation thread failed".into()));
    match result {
        Ok(Verified { local, .. }) if local != *scores => {
            println!("VI_PRESTART_WARM reused=0 reason=learned-scores-changed");
            tracing::info!("Vi warm startup uses full preparation because learned PSO scores changed during validation");
            false
        }
        Ok(Verified { receipt, catalog, .. }) if driver().as_deref() == Some(receipt.driver.as_str()) => {
            if catalog.exact.len() > scores.len() {
                tracing::info!(local = scores.len(), extra = catalog.exact.len() - scores.len(),
                    "VI extended warm hints with same-title Series S history");
                scores.clone_from(&catalog.exact);
            }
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
            println!("VI_PRESTART_WARM reused=0 reason=validation-failed detail={error:?}");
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
    publish(dir, profile, &driver, snapshot, ready, bounds).map_err(|e| e.to_string())?;
    Ok(true)
}

fn profile_path(dir: &Path, profile: Profile) -> PathBuf {
    dir.join(format!("vi-prepared-v2-{}.txt", profile.renderer))
}

fn publish(dir: &Path, profile: Profile, driver: &str, snapshot: blake3::Hash, ready: usize, bounds: Bounds) -> io::Result<()> {
    let [recipes, shaders, quads] = bounds.prefix;
    let fields = format!("{driver} {snapshot} {ready} {recipes} {shaders} {quads} {}", bounds.created_by);
    // The original file is authoritative for exact matches. A failure to
    // publish the optional profile copy must not undo a successful update.
    write_receipt(&dir.join(FILE), profile.exact, &fields)?;
    if let Err(error) = write_receipt(&profile_path(dir, profile), profile.renderer, &fields) {
        tracing::warn!(%error, "Vi could not retain the per-profile startup receipt");
    }
    Ok(())
}

fn write_receipt(path: &Path, key: blake3::Hash, fields: &str) -> io::Result<()> {
    let nonce = stamp(std::time::SystemTime::now())?;
    let temp = path.with_extension(format!("{}-{nonce}.tmp", std::process::id()));
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
    let result = (|| -> io::Result<()> {
        writeln!(file, "{VERSION} {key} {fields}")?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

fn read_receipt(path: &Path, key: blake3::Hash) -> Result<Receipt, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 384 {
        return Err("invalid prepared cache receipt file".into());
    }
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let receipt = parse(&text).ok_or("invalid prepared cache receipt")?;
    if receipt.profile != key {
        return Err("package, title or renderer settings changed".into());
    }
    Ok(receipt)
}

fn verify(profile: Profile) -> Result<Receipt, String> {
    verify_in(super::blobs::dir().ok_or("no local pipeline store")?, profile)
}

fn verify_in(dir: &Path, profile: Profile) -> Result<Receipt, String> {
    let receipt = read_receipt(&dir.join(FILE), profile.exact).or_else(|original| {
        let path = profile_path(dir, profile);
        if path.try_exists().unwrap_or(true) {
            read_receipt(&path, profile.renderer)
        } else {
            Err(original)
        }
    })?;
    // No second chance after a snapshot mismatch. Adapter/driver and
    // current learned scores are checked at selection time as before.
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

fn profile(title_hash: &str, console: &str, settings: &Path) -> Option<Profile> {
    if crate::host::on_wine() || crate::pix::capturing() {
        return None;
    }
    let package = std::env::var("LARP_PREPARED_PACKAGE").ok()?;
    Some(fingerprint(
        blake3::Hash::from_hex(&package).ok()?,
        blake3::Hash::from_hex(title_hash).ok()?,
        console,
        &std::fs::read_to_string(settings).ok()?,
        std::env::vars_os(),
    ))
}

// Match the title's settings/file.rs syntax. Only remove known presentation
// controls. In particular retain every quality, reconstruction and RT field,
// unknown lines and the exact spelling of all other assignments.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.split([';', '#']).next()?.trim()))
}

fn presentation_only(line: &str, shared_fg: bool) -> bool {
    match assignment(line) {
        Some(("frame_rate", "0" | "20" | "30" | "40" | "60" | "75" | "90" | "120" | "144"
            | "165" | "180" | "240" | "360" | "1000")) => true,
        Some(("sync_interval", "1" | "2" | "3" | "4") | ("reflex", "off" | "on" | "boost")) => true,
        Some(("frame_generator", "fsr" | "lemon") | ("frame_generation", "off" | "2x" | "3x" | "4x" | "6x")) => shared_fg,
        _ => false,
    }
}

fn fingerprint(
    package: blake3::Hash,
    title: blake3::Hash,
    console: &str,
    settings: &str,
    env: impl Iterator<Item = (OsString, OsString)>,
) -> Profile {
    let mut exact = blake3::Hasher::new();
    exact.update(package.as_bytes()).update(title.as_bytes()).update(console.as_bytes());
    let mut renderer = blake3::Hasher::new_derive_key("VI prepared renderer profile v1");
    renderer.update(exact.finalize().as_bytes());
    exact.update(settings.as_bytes());
    let mut keys: Vec<_> = env.filter(|(k, _)| {
        let key = k.to_string_lossy();
        (key.starts_with("LARP_") || key.starts_with("D3D12_"))
            && !matches!(key.as_ref(),
                "LARP_START_ACK" | "LARP_DISCOVERY_ONLY" | "LARP_PREPARE_ONLY" | "LARP_REUSE_PREPARED"
                | "LARP_DATA_DIR" | "LARP_CACHE_DIR" | "LARP_LIVE_FILE" | "LARP_MNK_BINDINGS"
                | "LARP_PIPELINE_WAIT_MS" | "LARP_RESTART_THROUGH_LAUNCHER" | "LARP_RESTART_LAUNCHER_SHA256"
                | "LARP_RESTART_PREVIOUS_RUNNER" | "LARP_LAUNCH_TIMING"
                | "LARP_DS_SPEAKER" | "LARP_DS_SPEAKER_GAIN_DB" | "LARP_DS_SPEAKER_RADIO" | "LARP_TRAINER_TOGGLE")
    }).collect();
    keys.sort_unstable();
    // FSR and Lemon are live presentation paths. Never fold an implicit,
    // overridden or ambiguous generator, or a backend such as XeSS that
    // needs different initialization at process startup.
    let mut generators = settings.lines().filter_map(assignment)
        .filter_map(|(key, value)| (key == "frame_generator").then_some(value));
    let shared_fg = matches!(generators.next(), Some("fsr" | "lemon"))
        && generators.next().is_none()
        && !keys.iter().any(|(key, _)| matches!(key.to_string_lossy().as_ref(),
            "LARP_FRAME_GENERATOR" | "LARP_FRAME_GENERATION" | "LARP_XESS_FG"));
    let mut retained = blake3::Hasher::new();
    for line in settings.lines().filter(|line| !presentation_only(line, shared_fg)) {
        retained.update(line.as_bytes()).update(b"\n");
    }
    // An explicit live generator must not collide with a missing/default one.
    renderer.update(&[u8::from(shared_fg)]).update(retained.finalize().as_bytes());
    for (key, value) in keys {
        let name = key.to_string_lossy();
        let presentation = matches!(name.as_ref(), "LARP_VSYNC" | "LARP_PERF_OVERLAY")
            || shared_fg && matches!(name.as_ref(), "LARP_FG_RESUME_MULTIPLIER" | "LARP_FG_HOTKEY");
        let key = key.as_encoded_bytes();
        let value = value.as_encoded_bytes();
        let feed = |hash: &mut blake3::Hasher| {
            hash.update(&(key.len() as u64).to_le_bytes()).update(key);
            hash.update(&(value.len() as u64).to_le_bytes()).update(value);
        };
        feed(&mut exact);
        if !presentation {
            feed(&mut renderer);
        }
    }
    Profile { exact: exact.finalize(), renderer: renderer.finalize() }
}

pub(super) fn driver() -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hint_scope_only_borrows_on_x_for_same_title_and_driver() {
        use crate::console::Console;
        let title = blake3::hash(b"one");
        let sibling = peer_scope(&title, Console::SeriesX.name()).unwrap();
        assert_eq!(peer_scope(&title, Console::SeriesS.name()), None);
        assert_eq!(peer_scope(&title, "unknown"), None);
        assert_ne!(peer_scope(&blake3::hash(b"two"), Console::SeriesX.name()), Some(sibling));
        assert_ne!(hint_name(2, &sibling, "a"), hint_name(2, &sibling, "b"));
        let expected = blake3::Hasher::new().update(title.as_bytes()).update(b"Xbox Series S").finalize();
        let k = blake3::Hasher::new().update(expected.as_bytes()).update(b"a").finalize();
        assert_eq!(hint_name(2, &sibling, "a"), format!("vi-required-v2-{}.txt", &k.to_hex()[..24]));
    }

    fn test_profile(ini: &str, env: &[(&str, &str)]) -> Profile {
        fingerprint(blake3::hash(b"package"), blake3::hash(b"title"), "series-x", ini,
            env.iter().map(|&(key, value)| (key.into(), value.into())))
    }

    #[test]
    fn speaker_controls_are_independent_of_pipeline_preparation() {
        let ini = "lighting_quality = high\r\n";
        let base = test_profile(ini, &[]);
        for mode in ["1", "0"] {
            let sound = test_profile(ini, &[("LARP_DS_SPEAKER", mode),
                ("LARP_DS_SPEAKER_GAIN_DB", "-6"), ("LARP_DS_SPEAKER_RADIO", mode), ("LARP_TRAINER_TOGGLE", mode)]);
            assert_eq!(base.exact, sound.exact);
            assert_eq!(base.renderer, sound.renderer);
        }
        let other = test_profile(ini, &[("LARP_DS_SPEAKER_UNKNOWN", "1")]);
        assert_ne!(base.renderer, other.renderer);
    }

    #[test]
    fn live_presentation_changes_reuse_only_the_renderer_proof() {
        let ini = "lighting_quality = high\r\nframe_generator = fsr\r\nframe_generation = off\r\nframe_rate = 60\r\n";
        let old = test_profile(ini, &[("LARP_VSYNC", "1")]);
        let mut legacy = blake3::Hasher::new();
        legacy.update(blake3::hash(b"package").as_bytes()).update(blake3::hash(b"title").as_bytes())
            .update(b"series-x").update(ini.as_bytes()).update(&10u64.to_le_bytes()).update(b"LARP_VSYNC")
            .update(&1u64.to_le_bytes()).update(b"1");
        assert_eq!(old.exact, legacy.finalize());
        let new = test_profile(
            "lighting_quality = high\nframe_generator = lemon ; live\nframe_generation=6x\nframe_rate=1000\nreflex=boost\nsync_interval=1\n",
            &[("LARP_FG_RESUME_MULTIPLIER", "6"), ("LARP_PERF_OVERLAY", "mini"), ("LARP_FG_HOTKEY", "1")],
        );
        assert_ne!(old.exact, new.exact);
        assert_eq!(old.renderer, new.renderer);
        assert_ne!(old.renderer, test_profile("lighting_quality = high", &[]).renderer);
    }

    #[test]
    fn graphics_unknown_fields_and_non_live_generators_stay_distinct() {
        let base = test_profile("frame_generator=fsr", &[]).renderer;
        for field in ["upscaler_mode=quality", "rt_directional_shadows=high", "future_key=1",
            "frame_generation=unknown", "frame_generator=xess", "resolution=1920x1080"]
        {
            assert_ne!(base, test_profile(&format!("frame_generator=fsr\n{field}"), &[]).renderer, "{field}");
        }
        for key in ["LARP_NO_MODS", "LARP_SHADER_REPLACE", "LARP_UNRECOGNIZED", "D3D12_EXPERIMENT"] {
            assert_ne!(base, test_profile("frame_generator=fsr", &[(key, "1")]).renderer, "{key}");
        }
        for generator in ["xess", "dlss", "default", "xess\nframe_generator=fsr"] {
            let ini = format!("frame_generator={generator}\nframe_generation=");
            assert_ne!(test_profile(&format!("{ini}off"), &[]).renderer, test_profile(&format!("{ini}2x"), &[]).renderer);
        }
        let env = &[("LARP_FRAME_GENERATOR", "xess")];
        assert_ne!(test_profile("frame_generator=fsr\nframe_generation=off", env).renderer,
            test_profile("frame_generator=fsr\nframe_generation=2x", env).renderer);
    }

    #[test]
    fn switching_profiles_preserves_verified_receipts_and_rejects_stale_data() -> io::Result<()> {
        let nonce = stamp(std::time::SystemTime::now())?;
        let dir = std::env::temp_dir().join(format!("vi-receipt-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let bucket = dir.join("blobs").join("ab");
        std::fs::create_dir_all(&bucket)?;
        let blob = bucket.join("c".repeat(30));
        std::fs::write(&blob, [0; super::super::blobs::HEADER + 1])?;
        for name in &CATALOG[..2] {
            std::fs::write(dir.join(name), b"catalog prefix")?;
        }
        let bounds = bounds(&dir)?;
        let snapshot = snapshot(&dir, bounds)?;
        let driver = "a".repeat(48);
        let a = test_profile("frame_generator=fsr\nframe_generation=off", &[]);
        let enabled = test_profile("frame_generator=fsr\nframe_generation=2x", &[]);
        let b = test_profile("lighting_quality=ultra", &[]);
        publish(&dir, a, &driver, snapshot, 10, bounds)?;
        assert_eq!(verify_in(&dir, enabled).map(|r| r.ready), Ok(10));
        publish(&dir, b, &driver, snapshot, 20, bounds)?;
        std::fs::remove_file(profile_path(&dir, b))?;
        assert_eq!(verify_in(&dir, b).map(|r| r.ready), Ok(20));
        assert_eq!(verify_in(&dir, a).map(|r| r.ready), Ok(10));
        std::fs::remove_file(dir.join(FILE))?;
        assert!(verify_in(&dir, b).is_err());
        assert_eq!(verify_in(&dir, a).map(|r| r.driver), Ok(driver));
        std::fs::copy(profile_path(&dir, a), profile_path(&dir, b))?;
        assert!(verify_in(&dir, b).is_err());
        std::fs::write(dir.join(CATALOG[0]), b"short")?;
        assert!(verify_in(&dir, a).is_err());
        std::fs::write(dir.join(CATALOG[0]), b"catalog prefix")?;
        std::fs::remove_file(&blob)?;
        assert!(verify_in(&dir, a).is_err());
        for file in [profile_path(&dir, a), profile_path(&dir, b), dir.join(CATALOG[0]), dir.join(CATALOG[1])] {
            std::fs::remove_file(file)?;
        }
        std::fs::remove_dir(bucket)?;
        std::fs::remove_dir(dir.join("blobs"))?;
        std::fs::remove_dir(dir)
    }
}
