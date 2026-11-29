//! `VI_AUDIO_MUTED=1` silences the title's XAudio2 mastering voices and its
//! WASAPI render buffers. The audio session and other programs keep their
//! volume. Audio clocks and callbacks keep running in both paths.

use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

use vi_pe::ImportSymbol;
use windows_sys::core::HRESULT;

#[path = "wasapi.rs"]
mod wasapi;

// XAudio2 2.9's C interface in the Windows SDK (xaudio2.h). IXAudio2 begins
// with IUnknown's three methods, whereas IXAudio2MasteringVoice does not.
const ENGINE_METHODS: usize = 13;
const MASTER_METHODS: usize = 20;
const CREATE_MASTER: usize = 7;
const SET_VOLUME: usize = 12;
const DESTROY_VOICE: usize = 18;
const E_FAIL: HRESULT = 0x8000_4005_u32 as i32;
const COMMIT_NOW: u32 = 0;

type Factory = unsafe extern "system" fn(*mut *mut c_void, u32, u32) -> HRESULT;
type CreateMaster = unsafe extern "system" fn(
    *mut c_void, *mut *mut c_void, u32, u32, u32, *const u16, *const c_void, i32,
) -> HRESULT;
type SetVolume = unsafe extern "system" fn(*mut c_void, f32, u32) -> HRESULT;
type DestroyVoice = unsafe extern "system" fn(*mut c_void);

static FACTORY: OnceLock<usize> = OnceLock::new();
static ENGINES: Mutex<Vec<Box<PatchedTable<ENGINE_METHODS>>>> = Mutex::new(Vec::new());
static MASTERS: Mutex<Vec<Box<PatchedTable<MASTER_METHODS>>>> = Mutex::new(Vec::new());

pub(crate) fn wrap(dll: &str, symbol: &ImportSymbol, resolve: impl FnOnce() -> Option<usize>) -> Option<usize> {
    let xaudio = dll.eq_ignore_ascii_case("xaudio2_9.dll")
        && match symbol {
            ImportSymbol::Ordinal(1) => true,
            ImportSymbol::Name { name, .. } => name == "XAudio2Create",
            _ => false,
        };
    if !xaudio && !wasapi::is_factory(dll, symbol) {
        return None;
    }
    static ENABLED: OnceLock<bool> = OnceLock::new();
    if !*ENABLED.get_or_init(|| std::env::var_os("VI_AUDIO_MUTED").is_some_and(|v| v == "1")) {
        return None;
    }
    let address = resolve()?;
    if !xaudio {
        return Some(wasapi::wrap(address));
    }
    FACTORY.get_or_init(|| {
        tracing::info!("the title's XAudio2 factory is wrapped (VI_AUDIO_MUTED)");
        address
    });
    Some(create_engine as *const () as usize)
}

/// Keep one immutable replacement per native table, with its original
/// table beside the slots. Native object identity and ownership stay intact.
#[repr(C)]
struct PatchedTable<const N: usize> {
    methods: [usize; N],
    native: usize,
}

/// Installs the private table before the title first sees this object.
unsafe fn patch<const N: usize>(
    object: *mut c_void,
    replacements: &[(usize, usize)],
    tables: &'static Mutex<Vec<Box<PatchedTable<N>>>>,
) {
    if object.is_null() {
        return;
    }
    let field = object.cast::<*const PatchedTable<N>>();
    let mut tables = tables.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: the SDK interface begins with its C vtable. The caller owns a
    // reference and supplies the exact method count, and the lock serializes installs.
    let native = unsafe { field.read() }.cast::<[usize; N]>();
    if tables.iter().any(|table| std::ptr::eq(native, &table.methods)) {
        return;
    }
    let table = tables.iter().find(|table| table.native == native as usize);
    let at = if let Some(table) = table {
        &**table
    } else {
        // SAFETY: the original SDK table holds exactly N function entries.
        let mut methods = unsafe { native.read() };
        for &(slot, replacement) in replacements {
            methods[slot] = replacement;
        }
        tables.push(Box::new(PatchedTable { methods, native: native as usize }));
        &**tables.last().expect("new table")
    };
    // SAFETY: repr(C) keeps methods first in the process-lifetime allocation.
    unsafe { field.write(at) };
}

/// The original function for a call dispatched through a patched table.
unsafe fn original<const N: usize>(object: *mut c_void, slot: usize) -> usize {
    // SAFETY: only methods installed by patch() call this helper.
    unsafe {
        let table = &**object.cast::<*const PatchedTable<N>>();
        (*(table.native as *const [usize; N]))[slot]
    }
}

unsafe extern "system" fn create_engine(out: *mut *mut c_void, flags: u32, processor: u32) -> HRESULT {
    let Some(address) = FACTORY.get() else { return E_FAIL };
    // SAFETY: the bound host export is XAudio2Create with unchanged arguments.
    let call = unsafe { std::mem::transmute::<usize, Factory>(*address) };
    // SAFETY: the caller's arguments are forwarded unchanged.
    let result = unsafe { call(out, flags, processor) };
    if result >= 0 {
        // SAFETY: success returns a fresh native IXAudio2 in the out pointer.
        unsafe { patch(out.read(), &[(CREATE_MASTER, create_master as *const () as usize)], &ENGINES) };
        tracing::info!("the title's XAudio2 engine is wrapped (VI_AUDIO_MUTED)");
    }
    result
}

unsafe extern "system" fn create_master(
    engine: *mut c_void,
    out: *mut *mut c_void,
    channels: u32,
    rate: u32,
    flags: u32,
    device: *const u16,
    effects: *const c_void,
    category: i32,
) -> HRESULT {
    // SAFETY: this is IXAudio2's replaced method, with the SDK signature.
    let call = unsafe { std::mem::transmute::<usize, CreateMaster>(original::<ENGINE_METHODS>(engine, CREATE_MASTER)) };
    // SAFETY: the caller's arguments are forwarded unchanged.
    let result = unsafe { call(engine, out, channels, rate, flags, device, effects, category) };
    if result < 0 {
        return result;
    }
    // SAFETY: on success the out pointer holds a fresh mastering voice.
    let voice = unsafe { out.read() };
    // SAFETY: the voice begins with the native mastering table.
    let methods = unsafe { &**voice.cast::<*const [usize; MASTER_METHODS]>() };
    // SAFETY: slot SET_VOLUME is the native setter.
    let set_volume = unsafe { std::mem::transmute::<usize, SetVolume>(methods[SET_VOLUME]) };
    // SAFETY: the voice is live and the amplitude and operation are valid.
    let muted = unsafe { set_volume(voice, 0.0, COMMIT_NOW) };
    if muted < 0 {
        // SAFETY: no source can have been attached to this unpublished voice.
        unsafe {
            let destroy = std::mem::transmute::<usize, DestroyVoice>(methods[DESTROY_VOICE]);
            destroy(voice);
            out.write(std::ptr::null_mut());
        }
        return muted;
    }
    // SAFETY: the voice is still unpublished. Only its volume setter changes.
    unsafe { patch(voice, &[(SET_VOLUME, set_muted_volume as *const () as usize)], &MASTERS) };
    tracing::info!("the title's XAudio2 mastering voice is muted (VI_AUDIO_MUTED)");
    result
}

unsafe extern "system" fn set_muted_volume(voice: *mut c_void, _: f32, operations: u32) -> HRESULT {
    // SAFETY: use the native setter with its original object and batch, but
    // an amplitude of zero even when the title adjusts volume later.
    unsafe {
        let call = std::mem::transmute::<usize, SetVolume>(original::<MASTER_METHODS>(voice, SET_VOLUME));
        call(voice, 0.0, operations)
    }
}
