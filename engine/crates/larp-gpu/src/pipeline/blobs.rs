//! Compiled host pipelines kept on disk, one cached blob each.
//!
//! Each host pipeline's own cache, `GetCachedBlob`, is kept in a file of
//! its own, named by a hash of all that its host description holds
//! ([`name`]: kind, root signature, the translated shaders' code, which
//! changes when a translation does, and the graphics state), and handed
//! back at creation as `D3D12_CACHED_PIPELINE_STATE`. A pipeline is
//! written once, when it is made, and nothing written is written again.
//!
//! The host's pipeline library, which this replaced, is written whole at
//! every save: 5.35 GB with the pipelines of earlier translations in it,
//! over 79 s under Proton, and a run that ended before a save did lost all
//! it had compiled (two runs compiled the same 2,500 one after
//! the other).
//!
//! - An entry is `blobs/<first two hex digits>/<the rest>` beside the
//!   library's file: a header of ours (a tag, the blob's length and a hash
//!   of it), then the host's blob. A file that is short, of another tag or
//!   whose hash does not match is counted as damaged and taken as absent.
//! - Entries are written once, by one writer thread below normal priority
//!   fed by a channel, to a temporary name and renamed when complete: a
//!   file under an entry's name is always whole. The one lock shared with
//!   creation is the map of blobs still queued, held for a lookup, an
//!   insert or a removal and never over a disk call. What the queue holds
//!   when the process is killed is lost and compiled again by the next run.
//! - The host refuses a blob of another adapter, driver or vkd3d-proton
//!   build (`D3D12_ERROR_ADAPTER_NOT_FOUND`, `D3D12_ERROR_DRIVER_VERSION_MISMATCH`,
//!   also for a blob it finds damaged) or of another description
//!   (`E_INVALIDARG`): vkd3d-proton's `d3d12_cached_pipeline_state_validate`.
//!   The pipeline is then created without it, the code counted, and the
//!   entry replaced.
//!   Under vkd3d-proton each such host has a folder of its own
//!   ([`vkd3d_host`]), so only a blob it finds damaged is refused there.
//! - Under vkd3d-proton a pipeline made without a library has a
//!   `VkPipelineCache` of its own, and its blob holds that cache's data and
//!   the pipeline's SPIR-V, while vkd3d-proton keeps no cache of its own
//!   ([`prepare_host`]); with its own cache a blob holds no driver data.
//! - The list of the title's creations (`created`) is appended to by the
//!   writer (at most every 20 s, from the sweep), and at the end.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;

/// The cache's folder for pipelines: the entries in `blobs/` under it, the
/// lists of the title's creations (`super::created`) beside them.
static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Keeps compiled pipelines and the lists of the title's creations in
/// `dir` from now on.
pub fn use_pipeline_cache(dir: PathBuf) {
    let _ = DIR.set(dir);
}

/// The folder they are kept in, if any.
pub(crate) fn dir() -> Option<&'static PathBuf> {
    DIR.get()
}

/// The entries' folder: one of its own with the GPU capture library in
/// the process, which the host takes no other run's pipelines with
/// (`crate::pix`), and under vkd3d-proton one for each host the blobs are
/// made for ([`vkd3d_host`]).
fn entries() -> Option<PathBuf> {
    static ENTRIES: OnceLock<PathBuf> = OnceLock::new();
    let dir = DIR.get()?;
    Some(
        ENTRIES
            .get_or_init(|| {
                if crate::pix::capturing() {
                    dir.join("blobs-pix")
                } else if let Some(host) = vkd3d_host() {
                    dir.join(format!("blobs-{host}"))
                } else {
                    dir.join("blobs")
                }
            })
            .clone(),
    )
}

/// Under vkd3d-proton, what it takes a cached blob by, as 16 hex digits:
/// a hash of the blob header's version, vendor and device, its build, its
/// shader interface key and the driver's cache UUID
/// (`struct vkd3d_pipeline_blob`, `d3d12_cached_pipeline_state_validate`:
/// a blob that differs in one of them is refused), read from the blob of
/// a pipeline of our own (`crate::indirect::own_pipeline`). `None` on
/// Windows, where a blob's layout is the driver's own, and if that
/// pipeline or its blob is not to be had.
///
/// The entries of each such host are in a folder of their own, so a run
/// of one neither is refused the other's nor writes its own over them:
/// the interface key differs by `VKD3D_CONFIG` (`fault`,
/// `descriptor_qa_checks`) and by the extensions left to vkd3d-proton
/// (`VKD3D_DISABLE_EXTENSIONS`), the UUID by driver version. In one folder,
/// 818 compute pipelines of one run were refused the blobs an earlier run
/// of another interface key had written under their names, and compiled
/// for 5 s each at the load.
fn vkd3d_host() -> Option<&'static str> {
    static HOST: OnceLock<Option<String>> = OnceLock::new();
    HOST.get_or_init(|| {
        if !crate::host::on_wine() {
            return None;
        }
        let Some(pso) = crate::indirect::own_pipeline() else {
            tracing::warn!("pipeline blobs: no pipeline of ours to read the host from, the entries are in `blobs`");
            return None;
        };
        // SAFETY: a live pipeline; the header is copied out before the blob is let go.
        let header = unsafe { pso.GetCachedBlob() }.ok().and_then(|blob| {
            // SAFETY: the blob's own bytes, alive until it is released.
            let bytes =
                unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) };
            // Version, vendor, device (12 bytes), a checksum of the
            // contents (4), then build, interface key and UUID (32).
            (bytes.len() >= 48).then(|| [&bytes[..12], &bytes[16..48]].concat())
        });
        let Some(header) = header else {
            tracing::warn!("pipeline blobs: no cached blob of our own pipeline to read the host from, the entries are in `blobs`");
            return None;
        };
        // FNV-1a, 64 bits.
        let hash = header.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        let word = |at: usize| u64::from_le_bytes(header[at..at + 8].try_into().unwrap_or_default());
        let host = format!("{hash:016x}");
        tracing::info!(
            folder = %format!("blobs-{host}"),
            build = %format!("{:x}", word(12)),
            interface_key = %format!("{:x}", word(20)),
            cache_uuid = %header[28..44].iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "pipeline blobs: this host's entries (vkd3d-proton's build, its shader interface key and the driver's cache UUID)"
        );
        Some(host)
    })
    .as_deref()
}

/// Appends the title's creations the list on disk lacks
/// (`super::created::save`), and says so.
pub(crate) fn save_created() {
    match super::created::save() {
        Some(Ok((new, listed))) if new > 0 => {
            tracing::debug!(new, listed, "pipeline creations: listed for the next start")
        }
        Some(Err(e)) => tracing::warn!(error = %e, "pipeline creations: the list for the next start is not saved"),
        _ => {}
    }
}

/// The option of vkd3d-proton's `VKD3D_CONFIG` that has it keep compiled
/// pipelines in the application's library.
const APP_CACHE: &str = "pipeline_library_app_cache";

/// Called before the host device is made: under Wine (vkd3d-proton), with
/// pipelines kept on disk, asks vkd3d-proton to keep no cache of its own,
/// so that a pipeline's cached blob holds what it is made from.
///
/// vkd3d-proton keeps a shader cache of its own (`vkd3d-proton.cache` in
/// the working folder) and then gives the application a library of names
/// only: it enforces `global_pipeline_cache` (`device_workarounds.c`,
/// "shader_cache is used, global_pipeline_cache is enforced"), with which
/// `CreatePipelineLibrary` stores neither the SPIR-V nor the driver's
/// compiled pipeline (`d3d12_device_CreatePipelineLibrary`). Its own cache
/// on an NVIDIA card holds shader module identifiers only (2,407 entries of
/// 200 bytes in one), which answer only while the driver's cache
/// still has the pipeline; else the DXIL is converted and compiled again.
/// Measured offline under Proton on the RTX 5090 with the driver's cache
/// off, 11 compute pipelines, made by one process and loaded by the next:
/// as before, a library of 1,816 bytes and every load as slow as a compile
/// (1.7-2.6 s for the 300 KB programs); with this option, 4.2 MB and each
/// load 1-23 ms. A pipeline made without a library then has a
/// `VkPipelineCache` of its own, and its cached blob holds that cache's
/// data and the pipeline's SPIR-V (`vkd3d_serialize_pipeline_state`).
/// vkd3d-proton reads `VKD3D_CONFIG` once, when the first
/// device is made, from this process's environment.
pub(crate) fn prepare_host() {
    if DIR.get().is_none() || !crate::host::on_wine() {
        return;
    }
    let config = std::env::var("VKD3D_CONFIG").unwrap_or_default();
    if config.split([',', ';']).any(|o| o.trim() == APP_CACHE) {
        return;
    }
    let config = if config.trim().is_empty() { APP_CACHE.to_owned() } else { format!("{config},{APP_CACHE}") };
    // SAFETY: on Windows the standard library sets the variable under its
    // own lock with SetEnvironmentVariableW, which is safe to call while
    // other threads run; nothing holds a pointer into the environment.
    unsafe { std::env::set_var("VKD3D_CONFIG", &config) };
    tracing::info!(
        config,
        "vkd3d-proton: keeps compiled pipelines in their cached blobs, not in a cache of its own"
    );
}

/// Host pipelines made, and created from their blobs, since the start.
pub(crate) static MADE: AtomicU64 = AtomicU64::new(0);
pub(crate) static LOADED: AtomicU64 = AtomicU64::new(0);

/// The pipeline creations running now: thread, what (load, make), the
/// pipeline, and since when (`crate::host::now_us`).
static CALLS: Mutex<Vec<(u32, &'static str, String, u64)>> = Mutex::new(Vec::new());

thread_local! {
    /// The pipeline this thread is making (its shaders), for [`CALLS`].
    static LABEL: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Names the pipeline this thread makes next: its shaders.
pub(crate) fn label(text: String) {
    LABEL.with(|l| *l.borrow_mut() = text);
}

/// The pipeline this thread is making ([`label`]).
fn label_now() -> String {
    LABEL.with(|l| l.borrow().clone())
}

/// A creation of this thread, listed in [`CALLS`] until dropped.
struct Call(u32, u64, #[allow(dead_code)] larp_tracy::Zone);

fn call(what: &'static str, name: &str) -> Call {
    let (thread, since) = (crate::host::thread_id(), crate::host::now_us());
    let label = LABEL.with(|l| l.borrow().clone());
    let zone = larp_tracy::Zone::at(match what {
        "load" => larp_tracy::location!("pipeline: load"),
        _ => larp_tracy::location!("pipeline: create"),
    });
    zone.text(format_args!("{label}"));
    CALLS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push((thread, what, format!("{name} {label}"), since));
    Call(thread, since, zone)
}

impl Drop for Call {
    fn drop(&mut self) {
        CALLS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|c| (c.0, c.3) != (self.0, self.1));
    }
}

/// For the report when the host device is removed: the pipeline creations
/// running at that moment.
pub(crate) fn removal_note() -> String {
    use std::fmt::Write;
    let now = crate::host::now_us();
    let mut text = String::from("pipelines: ");
    let calls = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    if calls.is_empty() {
        text.push_str("no creation running");
    }
    for (i, (thread, what, name, since)) in calls.iter().enumerate() {
        let _ = write!(
            text,
            "{}{what} of {name} running for {:.1} ms on thread {thread}",
            if i == 0 { "" } else { ", " },
            now.saturating_sub(*since) as f64 / 1000.0
        );
    }
    text
}

/// A pipeline's name on disk: the hash of what its host
/// description holds.
pub(crate) fn name(kind: &str, root: &[u8], code: &[&[u8]], state: &str) -> String {
    let mut h = blake3::Hasher::new();
    for part in [kind.as_bytes(), root].into_iter().chain(code.iter().copied()).chain([state.as_bytes()]) {
        h.update(&(part.len() as u64).to_le_bytes());
        h.update(part);
    }
    h.finalize().to_hex()[..32].to_owned()
}

/// The entry's file for the pipeline named `name` ([`name`], 32 hex
/// digits).
fn path_of(dir: &Path, name: &str) -> PathBuf {
    let split = name.len().min(2);
    dir.join(&name[..split]).join(&name[split..])
}

/// An entry's header: [`TAG`], the blob's length (u64, little-endian) and
/// the first 16 bytes of its blake3 hash; the blob follows.
/// Local ready-index. A recipe key maps to the exact host-description blob
/// name and the file identity observed after integrity/driver validation.
/// It is never included in a portable release or shared between GPUs.
#[derive(Clone,Debug,PartialEq,Eq)]
struct ReadyEntry{ name:String, len:u64, changed:u128 }
#[derive(Default)]
struct ReadyIndex{
    records:HashMap<String,ReadyEntry>,
    pending:HashMap<String,String>,
    dirty:bool,
}
static READY_INDEX:OnceLock<Mutex<ReadyIndex>>=OnceLock::new();
static INDEX_WRITE:Mutex<()>=Mutex::new(());
fn hex32(s:&str)->bool{s.len()==32&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn adapter_scope_salt()->Option<&'static str>{
    static SALT:OnceLock<Option<String>>=OnceLock::new();
    SALT.get_or_init(||{
        use windows::Win32::Graphics::Dxgi::*;
        let h=crate::host::host()?;
        let adapter=unsafe{
            CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))
                .and_then(|f|f.EnumAdapterByLuid::<IDXGIAdapter1>(h.device.GetAdapterLuid()))
                .and_then(|a|a.GetDesc1())
        }.ok()?;
        Some(format!("{}:{}:{}:{}:{}",adapter.VendorId,adapter.DeviceId,adapter.SubSysId,adapter.Revision,adapter.DedicatedVideoMemory))
    }).as_deref()
}
fn scope_from_env(var:&str)->Option<String>{
    let provided=std::env::var(var).ok()?;
    if provided.len()!=64||!provided.bytes().all(|b|b.is_ascii_hexdigit()){return None}
    let salt=adapter_scope_salt()?;
    Some(blake3::hash(format!("{provided}:{salt}").as_bytes()).to_hex().to_string())
}
fn scope()->Option<&'static str>{
    static SCOPE:OnceLock<Option<String>>=OnceLock::new();
    SCOPE.get_or_init(||scope_from_env("LARP_VI_CACHE_SCOPE")).as_deref()
}
fn native_scope()->Option<&'static str>{
    static SCOPE:OnceLock<Option<String>>=OnceLock::new();
    SCOPE.get_or_init(||scope_from_env("LARP_VI_NATIVE_SCOPE")).as_deref()
}
fn native_index_path()->Option<PathBuf>{Some(dir()?.join(format!("vi-pso-native-compat-v1-{}.tsv",native_scope()?)))}
fn index_path()->Option<PathBuf>{Some(dir()?.join(format!("vi-pso-ready-v1-{}.tsv",scope()?)))}
fn file_entry(name:&str)->Option<ReadyEntry>{
    if !hex32(name){return None}
    let path=path_of(&entries()?,name);
    let meta=std::fs::metadata(path).ok()?;
    if !meta.is_file()||meta.len()<=HEADER as u64{return None}
    let changed=meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(ReadyEntry{name:name.to_owned(),len:meta.len(),changed})
}
fn parse_index(text:&str,expected:&str)->ReadyIndex{
    let mut index=ReadyIndex::default();
    let mut lines=text.lines();
    if lines.next()!=Some(expected){return index}
    for line in lines{
        let f:Vec<_>=line.split('\t').collect();
        if f.len()!=4||!hex32(f[0])||!hex32(f[1]){continue}
        let (Ok(len),Ok(changed))=(f[2].parse::<u64>(),f[3].parse::<u128>())else{continue};
        if len<=HEADER as u64{continue}
        index.records.insert(f[0].to_owned(),ReadyEntry{name:f[1].to_owned(),len,changed});
    }
    index
}
fn ready_index()->&'static Mutex<ReadyIndex>{
    READY_INDEX.get_or_init(||{
        let index=index_path().and_then(|path|std::fs::read_to_string(path).ok())
            .map(|s|parse_index(&s,&format!("VI_PSO_READY_V1\t{}",scope().unwrap_or_default())))
            .unwrap_or_default();
        tracing::info!(entries=index.records.len(),"VI persistent PSO readiness index loaded");
        Mutex::new(index)
    })
}
/// Reuse receipts keyed by exact native description, never an old recipe key.
fn native_receipts()->&'static HashMap<String,ReadyEntry>{
    static NATIVE:OnceLock<HashMap<String,ReadyEntry>>=OnceLock::new();
    NATIVE.get_or_init(||{
        let mut records=HashMap::new();
        if let (Some(dir),Some(prior))=(dir(),scope_from_env("LARP_VI_PRIOR_SCOPE")){
            if let Ok(text)=std::fs::read_to_string(dir.join(format!("vi-pso-ready-v1-{prior}.tsv"))){
                for (_,e) in parse_index(&text,&format!("VI_PSO_READY_V1\t{prior}")).records{
                    records.insert(e.name.clone(),e);
                }
            }
        }
        if let (Some(path),Some(native))=(native_index_path(),native_scope()){
            if let Ok(text)=std::fs::read_to_string(path){
                for (name,e) in parse_index(&text,&format!("VI_PSO_READY_V1\t{native}")).records{
                    if name==e.name{records.insert(name,e);}
                }
            }
        }
        tracing::info!(entries=records.len(),"VI exact native PSO compatibility receipts loaded");
        records
    })
}
pub(crate) fn native_reuse_available()->bool{
    native_scope().is_some() && !native_receipts().is_empty()
}
fn native_blob_ready(name:&str)->bool{
    native_receipts().get(name).is_some_and(|e|file_entry(name).as_ref()==Some(e))
}
fn write_native_receipts(records:&HashMap<String,ReadyEntry>)->std::io::Result<()>{
    let (Some(path),Some(native))=(native_index_path(),native_scope())else{return Ok(())};
    let mut all=native_receipts().clone();
    for e in records.values(){all.insert(e.name.clone(),e.clone());}
    let tmp=path.with_extension(format!("part-{}",std::process::id()));
    let result=(||{
        use std::io::Write;
        let mut w=std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        writeln!(w,"VI_PSO_READY_V1\t{native}")?;
        for (name,e) in &all{writeln!(w,"{name}\t{}\t{}\t{}",e.name,e.len,e.changed)?;}
        w.flush()?;w.get_ref().sync_data()?;drop(w);
        std::fs::rename(&tmp,&path)
    })();
    if result.is_err(){let _=std::fs::remove_file(tmp);}
    result
}
pub(crate) fn indexed_ready(key:&str)->bool{
    if scope().is_none(){return false}
    let entry=ready_index().lock().unwrap_or_else(|e|e.into_inner()).records.get(key).cloned();
    entry.is_some_and(|e|file_entry(&e.name).as_ref()==Some(&e))
}
/// An existing, fully validated local cache can be adopted once, without
/// re-instantiating all of its objects. The marker is scoped to the exact
/// launcher-provided driver/runtime/config identity and never distributed.
static LEGACY_CONSUMED:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
pub(crate) fn legacy_ready()->bool{
    if LEGACY_CONSUMED.load(Relaxed){return false}
    static YES:OnceLock<bool>=OnceLock::new();
    *YES.get_or_init(||{
        let Some(dir)=dir()else{return false};
        let Some(provided)=std::env::var("LARP_VI_CACHE_SCOPE").ok()else{return false};
        std::fs::read_to_string(dir.join("vi-legacy-validated-scope-v1.txt")).is_ok_and(|s|s.trim()==provided)
    })
}
thread_local!{
    static READY_NAME:std::cell::RefCell<Option<(String,bool)>>=const{std::cell::RefCell::new(None)};
}
fn set_ready_name(name:&str,persisted:bool){
    READY_NAME.with(|n|*n.borrow_mut()=Some((name.to_owned(),persisted)));
}
pub(crate) fn note_ready(key:&str){
    if scope().is_none(){return}
    let Some((name,persisted))=READY_NAME.with(|n|n.borrow_mut().take())else{return};
    let mut i=ready_index().lock().unwrap_or_else(|e|e.into_inner());
    if persisted {
        if let Some(entry)=file_entry(&name){
            if i.records.get(key)!=Some(&entry){i.records.insert(key.to_owned(),entry);i.dirty=true;}
            return
        }
    }
    i.pending.insert(key.to_owned(),name);
}
fn flush_ready_index()->std::io::Result<()>{
    let Some(path)=index_path()else{return Ok(())};
    let _writer=INDEX_WRITE.lock().unwrap_or_else(|e|e.into_inner());
    let pending={
        let mut i=ready_index().lock().unwrap_or_else(|e|e.into_inner());
        std::mem::take(&mut i.pending)
    };
    for (key,name) in pending{
        let queued=QUEUED.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|q|q.contains_key(&name));
        // A newly compiled object is not indexed until its blob is actually
        // on disk and its stored header/content hash have been validated.
        let entry=if !queued&&matches!(read(&name),Found::Blob(_)){file_entry(&name)}else{None};
        let mut i=ready_index().lock().unwrap_or_else(|e|e.into_inner());
        if let Some(entry)=entry{
            if i.records.get(&key)!=Some(&entry){i.records.insert(key,entry);i.dirty=true;}
        }else{i.pending.insert(key,name);}
    }
    let records={
        let mut i=ready_index().lock().unwrap_or_else(|e|e.into_inner());
        if !i.dirty{return Ok(())}
        i.dirty=false;i.records.clone()
    };
    let tmp=path.with_extension(format!("part-{}",std::process::id()));
    let result=(||{
        use std::io::Write;
        let mut w=std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        writeln!(w,"VI_PSO_READY_V1\t{}",scope().unwrap_or_default())?;
        for (key,e) in &records{writeln!(w,"{key}\t{}\t{}\t{}",e.name,e.len,e.changed)?;}
        w.flush()?;w.get_ref().sync_data()?;drop(w);
        std::fs::rename(&tmp,&path)
    })();
    if result.is_err(){
        let _=std::fs::remove_file(tmp);
        ready_index().lock().unwrap_or_else(|e|e.into_inner()).dirty=true;
    }else if let Err(e)=write_native_receipts(&records){
        tracing::warn!(error=%e,"VI optional native compatibility receipts not saved");
    }
    result
}
pub(crate) fn count_index_hit(){PASSED_OVER.fetch_add(1,Relaxed);}
pub(crate) fn consume_legacy(){
    LEGACY_CONSUMED.store(true,Relaxed);
    if let Some(dir)=dir(){let _=std::fs::remove_file(dir.join("vi-legacy-validated-scope-v1.txt"));}
}
#[cfg(test)]
#[test]
fn vi_ready_index_requires_scope_and_whole_rows(){
    let k="a".repeat(32);let name="b".repeat(32);
    let text=format!("VI_PSO_READY_V1\tcorrect\n{k}\t{name}\t100\t1234\nbad\trow\n");
    let i=parse_index(&text,"VI_PSO_READY_V1\tcorrect");
    assert_eq!(i.records.len(),1);assert_eq!(i.records[&k].name,name);
    assert!(parse_index(&text,"VI_PSO_READY_V1\tchanged").records.is_empty());
}
const TAG: &[u8; 8] = b"VICBLOB1";
const HEADER: usize = 8 + 8 + 16;

fn header(blob: &[u8]) -> [u8; HEADER] {
    let mut header = [0u8; HEADER];
    header[..8].copy_from_slice(TAG);
    header[8..16].copy_from_slice(&(blob.len() as u64).to_le_bytes());
    header[16..].copy_from_slice(&blake3::hash(blob).as_bytes()[..16]);
    header
}

thread_local! {
    /// This thread makes a pipeline only for its blob ([`unless_on_disk`]),
    /// and whether [`pipeline`] passed one over because it had one.
    static WARMING: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
    static BLOB_HIT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `make`'s result and whether it was passed over: with `warming`, a
/// graphics or mesh pipeline [`pipeline`] is asked for on this thread
/// meanwhile is not created if its entry is on disk or queued for the
/// writer ([`on_disk`]); `make` then sees the creation fail, and says
/// nothing of it ([`passed_over`]). For a pipeline made at the menu for
/// its blob alone (`super::make`): at a start after the first, every one.
pub(crate) fn unless_on_disk<T>(warming: bool, make: impl FnOnce() -> T) -> (T, bool) {
    BLOB_HIT.set(false); READY_NAME.with(|n|*n.borrow_mut()=None); WARMING.set((warming, false));
    let made = make();
    let (_, passed) = WARMING.replace((false, false));
    (made, passed)
}

/// Whether [`pipeline`] passed over the creation it was last asked for on
/// this thread ([`unless_on_disk`]): not a failure, and not to be tried
/// another way.
pub(crate) fn loaded_from_blob()->bool { BLOB_HIT.get() }
pub(crate) fn passed_over() -> bool {
    WARMING.get().1
}

/// Whether the entry named `name` is queued for the writer or on disk at
/// its full header's length (a damaged one is found when it is read).
fn on_disk(name: &str) -> bool {
    if QUEUED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|q| q.contains_key(name)) {
        return true;
    }
    entries().is_some_and(|dir| std::fs::metadata(path_of(&dir, name)).is_ok_and(|m| m.len() > HEADER as u64))
}

/// What [`read`] found for a pipeline.
enum BlobBytes {
    Shared(Arc<[u8]>),
    Owned(Vec<u8>),
}
impl std::ops::Deref for BlobBytes {
    type Target=[u8];
    fn deref(&self)->&[u8]{match self{Self::Shared(b)=>b,Self::Owned(b)=>&b[HEADER..]}}
}
enum Found {
    /// The host's blob.
    Blob(BlobBytes),
    /// No entry.
    Absent,
    /// An entry that is short, of another tag or whose hash does not match.
    Damaged,
}

/// The entry named `name`: still in the writer's queue, or on disk.
fn read(name: &str) -> Found {
    if let Some(blob) = QUEUED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|q| q.get(name)) {
        return Found::Blob(BlobBytes::Shared(blob.clone()));
    }
    let Some(dir) = entries() else { return Found::Absent };
    let _zone = larp_tracy::zone!("pipeline blob: read");
    let began = Instant::now();
    let bytes = std::fs::read(path_of(&dir, name));
    let found = match bytes {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Found::Absent,
        Err(_) => Found::Damaged,
        Ok(bytes) => {
            let whole = bytes.len() >= HEADER
                && &bytes[..8] == TAG
                && u64::from_le_bytes(bytes[8..16].try_into().unwrap_or_default()) == (bytes.len() - HEADER) as u64
                && bytes[16..HEADER] == blake3::hash(&bytes[HEADER..]).as_bytes()[..16];
            if whole { Found::Blob(BlobBytes::Owned(bytes)) } else { Found::Damaged }
        }
    };
    COUNTS.read.add(began.elapsed());
    found
}

/// A time measured many times: how many, the total and the longest, in
/// microseconds.
struct Timed([AtomicU64; 3]);

impl Timed {
    const fn new() -> Timed {
        Timed([const { AtomicU64::new(0) }; 3])
    }

    fn add(&self, took: Duration) {
        let us = took.as_micros() as u64;
        self.0[0].fetch_add(1, Relaxed);
        self.0[1].fetch_add(us, Relaxed);
        self.0[2].fetch_max(us, Relaxed);
    }

    fn n(&self) -> u64 {
        self.0[0].load(Relaxed)
    }

    /// "<n> in <total> ms, longest <longest> ms".
    fn text(&self) -> String {
        let ms = |i: usize| self.0[i].load(Relaxed) as f64 / 1e3;
        format!("{} in {:.1} ms, longest {:.1} ms", self.n(), ms(1), ms(2))
    }
}

/// The kinds of pipeline [`pipeline`] is given.
const KINDS: [&str; 3] = ["compute", "graphics", "mesh"];

struct Counts {
    /// Pipelines whose entry was not on disk, was damaged, or was refused
    /// by the host (and created without it).
    absent: AtomicU64,
    damaged: AtomicU64,
    /// Entries written, and their bytes (header included); writes that
    /// failed; `GetCachedBlob` calls that failed.
    written: AtomicU64,
    written_bytes: AtomicU64,
    write_failed: AtomicU64,
    blob_failed: AtomicU64,
    /// Entries in the writer's queue now, and the most at once.
    queue: AtomicU64,
    queue_peak: AtomicU64,
    write: Timed,
    get_blob: Timed,
    read: Timed,
    /// Creation by kind ([`KINDS`]): with a blob (accepted), and without.
    with_blob: [Timed; 3],
    without: [Timed; 3],
    /// The bytes of the blobs pipelines were created with, by kind: what a
    /// pipeline kept alive holds on the host's side is about its blob.
    blob_bytes: [AtomicU64; 3],
}

static COUNTS: Counts = Counts {
    absent: AtomicU64::new(0),
    damaged: AtomicU64::new(0),
    written: AtomicU64::new(0),
    written_bytes: AtomicU64::new(0),
    write_failed: AtomicU64::new(0),
    blob_failed: AtomicU64::new(0),
    queue: AtomicU64::new(0),
    queue_peak: AtomicU64::new(0),
    write: Timed::new(),
    get_blob: Timed::new(),
    read: Timed::new(),
    with_blob: [const { Timed::new() }; 3],
    without: [const { Timed::new() }; 3],
    blob_bytes: [const { AtomicU64::new(0) }; 3],
};

/// Blobs the host refused at creation, by result code.
static REFUSED: Mutex<BTreeMap<i32, u64>> = Mutex::new(BTreeMap::new());

/// Pipelines not created because their entry was there ([`unless_on_disk`]).
pub(crate) static PASSED_OVER: AtomicU64 = AtomicU64::new(0);

/// Blobs handed to the writer and not on disk yet, by name: a second
/// pipeline of the same name meanwhile is given this one.
static QUEUED: Mutex<Option<HashMap<String, Arc<[u8]>>>> = Mutex::new(None);

/// The pipeline named `name`, of `kind`: by `create` with its cached blob
/// if there is one, else (or if the host refuses it) by `create(None)`,
/// its blob then queued for the writer. Returned at once in every case.
pub(crate) fn pipeline(
    name: &str,
    kind: &str,
    create: impl Fn(Option<&[u8]>) -> windows::core::Result<ID3D12PipelineState>,
) -> windows::core::Result<ID3D12PipelineState> {
    BLOB_HIT.set(false);
    if WARMING.get().0 && ((native_reuse_available() && native_blob_ready(name)) ||
        (legacy_ready() && matches!(read(name),Found::Blob(_)) && file_entry(name).is_some())) {
        WARMING.set((true, true));set_ready_name(name,true);
        PASSED_OVER.fetch_add(1, Relaxed);
        return Err(windows::core::Error::from(windows::Win32::Foundation::E_ABORT));
    }
    let kind = KINDS.iter().position(|&k| k == kind).unwrap_or(KINDS.len() - 1);
    let began = Instant::now();
    let (found, replace) = match read(name) {
        Found::Blob(blob) => {
            let created = Instant::now();
            let made = {
                let _call = call("load", name);
                create(Some(&blob))
            };
            match made {
                Ok(pso) => {
                    COUNTS.with_blob[kind].add(created.elapsed());
                    COUNTS.blob_bytes[kind].fetch_add(blob.len() as u64, Relaxed);
                    BLOB_HIT.set(true);let persisted=!QUEUED.lock().unwrap_or_else(|e|e.into_inner()).as_ref().is_some_and(|q|q.contains_key(name))&&file_entry(name).is_some();set_ready_name(name,persisted); LOADED.fetch_add(1, Relaxed);
                    crate::host::trail(|| {
                        format!(
                            "pipeline blobs: created {} from its blob in {:.1} ms",
                            label_now(),
                            began.elapsed().as_secs_f64() * 1e3
                        )
                    });
                    return Ok(pso);
                }
                Err(e) => {
                    let first = {
                        let mut refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
                        let first = refused.is_empty();
                        *refused.entry(e.code().0).or_default() += 1;
                        first
                    };
                    if first {
                        tracing::debug!(
                            error = %e,
                            "pipeline blobs: the host refused a cached blob (another driver, adapter or vkd3d-proton \
                             build, or a damaged blob), the pipeline is made without it and its entry replaced; the \
                             counts line has them by code"
                        );
                    }
                    (format!("its blob refused: {e}"), true)
                }
            }
        }
        Found::Absent => {
            COUNTS.absent.fetch_add(1, Relaxed);
            ("no blob".to_owned(), false)
        }
        Found::Damaged => {
            COUNTS.damaged.fetch_add(1, Relaxed);
            ("its blob damaged".to_owned(), true)
        }
    };
    let created = Instant::now();
    let pso = {
        let _call = call("make", name);
        create(None)?
    };
    COUNTS.without[kind].add(created.elapsed());
    MADE.fetch_add(1, Relaxed);
    crate::host::trail(|| {
        format!(
            "pipeline blobs: made {} in {:.1} ms ({found})",
            label_now(),
            began.elapsed().as_secs_f64() * 1e3
        )
    });
    if DIR.get().is_none() {
        return Ok(pso);
    }
    let asked = Instant::now();
    let getting = larp_tracy::zone!("pipeline blob: get from the host");
    // SAFETY: a live pipeline; the blob is copied out before it is let go.
    let blob = unsafe { pso.GetCachedBlob() }.map(|blob| {
        // SAFETY: the blob's own bytes, alive until it is released.
        let bytes = unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize()) };
        Arc::<[u8]>::from(bytes)
    });
    drop(getting);
    COUNTS.get_blob.add(asked.elapsed());
    match blob {
        Ok(blob) if !blob.is_empty() => {queue(name,blob,replace);set_ready_name(name,false);},
        Ok(_) => {
            COUNTS.blob_failed.fetch_add(1, Relaxed);
        }
        Err(e) => {
            if COUNTS.blob_failed.fetch_add(1, Relaxed) == 0 {
                tracing::warn!(error = %e, "pipeline blobs: the host gave none for a pipeline, it is compiled again by the next run");
            }
        }
    }
    Ok(pso)
}

/// What the writer is given.
enum Job {
    /// An entry: written unless one is there already, or over it
    /// (`replace`: the one there was refused or damaged).
    Entry { name: String, blob: Arc<[u8]>, replace: bool },
    /// The list of the title's creations, and the counts' line after it.
    Created,
}

/// Hands `blob` to the writer.
fn queue(name: &str, blob: Arc<[u8]>, replace: bool) {
    QUEUED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(HashMap::new)
        .insert(name.to_owned(), blob.clone());
    COUNTS.queue_peak.fetch_max(COUNTS.queue.fetch_add(1, Relaxed) + 1, Relaxed);
    if !send(Job::Entry { name: name.to_owned(), blob, replace }) {
        COUNTS.write_failed.fetch_add(1, Relaxed);
        forget(name);
    }
}

/// The entry named `name` is no longer in the queue.
fn forget(name: &str) {
    if let Some(queued) = QUEUED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        queued.remove(name);
    }
    COUNTS.queue.fetch_sub(1, Relaxed);
}

/// Sends `job` to the writer, started on first use; whether it went.
fn send(job: Job) -> bool {
    static WRITER: OnceLock<Option<Mutex<Sender<Job>>>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (sender, jobs) = channel::<Job>();
        let spawned = std::thread::Builder::new().name("larp-pipeline-blobs".into()).spawn(move || {
            // Below the title's threads and ours that it waits for.
            // SAFETY: a plain call on our own thread.
            unsafe {
                use windows::Win32::System::Threading::*;
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            for job in jobs {
                match job {
                    Job::Entry { name, blob, replace } => {
                        write(&name, &blob, replace);
                        forget(&name);
                    }
                    Job::Created => {
                        save_created();
                        if let Err(e)=flush_ready_index(){tracing::warn!(error=%e,"VI readiness index not saved");}
                        say("a save of the list");
                    }
                }
            }
        });
        match spawned {
            Ok(_) => Some(Mutex::new(sender)),
            Err(e) => {
                tracing::warn!(error = %e, "pipeline blobs: no thread to write them, pipelines are not kept");
                None
            }
        }
    });
    writer
        .as_ref()
        .is_some_and(|sender| sender.lock().unwrap_or_else(|e| e.into_inner()).send(job).is_ok())
}

/// Writes the entry named `name` (the writer's thread): to a temporary
/// name beside it, renamed over it when whole.
fn write(name: &str, blob: &[u8], replace: bool) {
    let Some(dir) = entries() else { return };
    let _zone = larp_tracy::zone!("pipeline blob: write");
    let path = path_of(&dir, name);
    if !replace && path.is_file() {
        return;
    }
    let began = Instant::now();
    let tmp = path.with_extension("tmp");
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| {
            use std::io::Write;
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(&header(blob))?;
            file.write_all(blob)?;file.sync_data()
        })
        .and_then(|()| std::fs::rename(&tmp, &path));
    COUNTS.write.add(began.elapsed());
    match written {
        Ok(()) => {
            COUNTS.written.fetch_add(1, Relaxed);
            COUNTS.written_bytes.fetch_add((HEADER + blob.len()) as u64, Relaxed);
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            if COUNTS.write_failed.fetch_add(1, Relaxed) == 0 {
                tracing::warn!(error = %e, path = %path.display(), "pipeline blobs: an entry was not written");
            }
        }
    }
}

/// Called once a second by the host's sweep: at most
/// every 20 s, when the title created pipelines the list lacks or
/// entries were written since the last time, the writer appends to the
/// list and says the counts.
pub(crate) fn save_soon() {
    static LAST: AtomicU64 = AtomicU64::new(0);
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    let now = crate::host::now_ms();
    if now < LAST.load(Relaxed) + 2_000 {
        return;
    }
    let written = COUNTS.written.load(Relaxed);
    if !super::created::waiting() && WRITTEN.load(Relaxed) == written {
        return;
    }
    LAST.store(now, Relaxed);
    WRITTEN.store(written, Relaxed);
    send(Job::Created);
}

/// At the end (`end_title`): waits up to 2 s for the
/// writer's queue to be written, then says the counts.
pub(crate) fn end() {
    let began = Instant::now();
    while COUNTS.queue.load(Relaxed) > 0 && began.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(10));
    }
    save_created();if let Err(e)=flush_ready_index(){tracing::warn!(error=%e,"VI readiness index not saved at exit");}say("the end");
}

/// Live cache statistics, with "compiled" distinct from cached object
/// creation. Progress observations do not flush, recompile or modify a blob.
pub(crate) fn vi_startup_counts() -> (u64,u64,u64,u64,u64) {
    (LOADED.load(Relaxed), MADE.load(Relaxed), PASSED_OVER.load(Relaxed),
     COUNTS.absent.load(Relaxed), COUNTS.damaged.load(Relaxed))
}

/// Drain all persisted blobs before declaring a preparation complete.
pub(crate) fn prestart_flush() -> Result<(), String> {
    let began=Instant::now();
    while COUNTS.queue.load(Relaxed)>0 {
        if began.elapsed()>Duration::from_secs(300){return Err("pipeline cache writer did not drain".into())}
        std::thread::sleep(Duration::from_millis(50));
    }
    flush_ready_index().map_err(|e|format!("cannot persist readiness index: {e}"))?;let write_failed=COUNTS.write_failed.load(Relaxed);let blob_failed=COUNTS.blob_failed.load(Relaxed);
    println!("VI_PRESTART_CACHE loaded={} compiled={} written={} pending=0 write_failed={write_failed} no_blob={blob_failed}",LOADED.load(Relaxed),MADE.load(Relaxed),COUNTS.written.load(Relaxed));
    if write_failed!=0||blob_failed!=0{return Err(format!("pipeline cache incomplete: {write_failed} failed writes, {blob_failed} missing blobs"))}
    Ok(())
}

/// The counts' line, said `at` a save of the list, the end, or the
/// diagnostics report.
fn say(at: &str) {
    let refused = {
        let refused = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
        let n: u64 = refused.values().sum();
        let codes: Vec<String> = refused.iter().map(|(code, n)| format!("{n} with {:#x}", *code as u32)).collect();
        if codes.is_empty() { "0".to_owned() } else { format!("{n} ({})", codes.join(", ")) }
    };
    let by_kind = |timed: &[Timed; 3]| {
        KINDS.iter().zip(timed).map(|(kind, t)| format!("{kind} {}", t.text())).collect::<Vec<_>>().join("; ")
    };
    let blob_mb = KINDS
        .iter()
        .zip(&COUNTS.blob_bytes)
        .map(|(kind, b)| format!("{kind} {:.0}", b.load(Relaxed) as f64 / 1e6))
        .collect::<Vec<_>>()
        .join("; ");
    let loaded: u64 = COUNTS.with_blob.iter().map(Timed::n).sum();
    let made: u64 = COUNTS.without.iter().map(Timed::n).sum();
    tracing::debug!(
        at,
        loaded_with_blob = loaded,
        made_without = made,
        no_entry = COUNTS.absent.load(Relaxed),
        damaged = COUNTS.damaged.load(Relaxed),
        refused = %refused,
        written = COUNTS.written.load(Relaxed),
        written_mb = format_args!("{:.1}", COUNTS.written_bytes.load(Relaxed) as f64 / 1e6),
        write_failed = COUNTS.write_failed.load(Relaxed),
        no_blob_from_host = COUNTS.blob_failed.load(Relaxed),
        queue_now = COUNTS.queue.load(Relaxed),
        queue_peak = COUNTS.queue_peak.load(Relaxed),
        writes = %COUNTS.write.text(),
        get_cached_blob = %COUNTS.get_blob.text(),
        reads = %COUNTS.read.text(),
        create_with_blob = %by_kind(&COUNTS.with_blob),
        create_without = %by_kind(&COUNTS.without),
        blob_mb = %blob_mb,
        "pipeline blobs since the start: pipelines created with their blob and made without one (no entry \
         on disk, a damaged entry, or a blob the host refused, by result code), entries written by the writer \
         thread and their MB, its queue now and at most, and the times: writes, GetCachedBlob, reads, creation \
         with a blob and without by kind, and the MB of the blobs created with by kind"
    );
}

/// The diagnostics report's line (`copystat`).
#[cfg(feature = "diagnostics")]
pub(crate) fn report() {
    say("the diagnostics report");
}
