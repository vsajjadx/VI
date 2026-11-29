//! Forward the title's WASAPI objects without altering the host's object
//! layout. The render client keeps every buffer's timing and marks it silent.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering, fence};
use std::sync::OnceLock;

use vi_pe::ImportSymbol;
use windows_sys::core::{GUID, HRESULT};

use super::E_FAIL;

const ENUMERATOR_CLASS: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const ENUMERATOR_IID: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const COLLECTION_IID: GUID = GUID::from_u128(0x0bd7a1be_7a1a_44db_8397_cc5392387b5e);
const DEVICE_IID: GUID = GUID::from_u128(0xd666063f_1587_4e43_81f1_b948e807363f);
const AUDIO_CLIENT_IID: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const RENDER_CLIENT_IID: GUID = GUID::from_u128(0xf294acfc_3146_4483_a7bf_addca7c260e2);
const IUNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const E_POINTER: HRESULT = 0x8000_4003_u32 as i32;
const E_RENDER: i32 = 0;
const E_ALL: i32 = 2;
const BUFFER_SILENT: u32 = 2;

type Object = *mut c_void;
type Out = *mut Object;
type CoCreate = unsafe extern "system" fn(*const GUID, Object, u32, *const GUID, Out) -> HRESULT;

static FACTORY: OnceLock<usize> = OnceLock::new();

pub(super) fn is_factory(dll: &str, symbol: &ImportSymbol) -> bool {
    matches!(symbol, ImportSymbol::Name { name, .. } if name == "CoCreateInstance")
        && (dll.eq_ignore_ascii_case("ole32.dll")
            || dll.eq_ignore_ascii_case("combase.dll")
            || dll.to_ascii_lowercase().starts_with("api-ms-win-core-com-"))
}

pub(super) fn wrap(address: usize) -> usize {
    FACTORY.get_or_init(|| address);
    co_create as *const () as usize
}

/// An ordinary C COM interface. Only these pointers are handed to the title.
/// Each proxy owns exactly one reference to the unmodified Windows interface.
#[repr(C)]
struct Proxy {
    table: *const *const (),
    native: Object,
    iid: GUID,
    references: AtomicU32,
}

/// Windows SDK C vtables from mmdeviceapi.h and audioclient.h.
struct Methods<const N: usize>([*const (); N]);

// SAFETY: immutable process-lifetime function pointers.
unsafe impl<const N: usize> Sync for Methods<N> {}

macro_rules! vtable {
    ($n:literal; $($method:ident),+ $(,)?) => {
        Methods::<$n>([query_interface as *const (), add_ref as *const (), release as *const (),
            $($method as *const ()),+])
    };
}

static ENUMERATOR: Methods<8> = vtable!(8;
    enum_endpoints, default_endpoint, get_device, register_notification, unregister_notification);
static COLLECTION: Methods<5> = vtable!(5; get_count, device_item);
static DEVICE: Methods<7> = vtable!(7; activate, open_property_store, get_id, get_state);
static AUDIO_CLIENT: Methods<15> = vtable!(15;
    initialize, buffer_size, stream_latency, current_padding, format_supported, mix_format,
    device_period, start, stop, reset, set_event_handle, get_service);
static RENDER_CLIENT: Methods<5> = vtable!(5; get_buffer, release_buffer);

/// Replaces a successful typed out parameter, taking ownership of its ref.
unsafe fn wrap_output<const N: usize>(out: Out, iid: GUID, table: &'static Methods<N>) {
    // SAFETY: the caller checked success on an API that writes this pointer.
    let native = unsafe { out.read() };
    if native.is_null() {
        return;
    }
    let proxy = Box::new(Proxy { table: table.0.as_ptr(), native, iid, references: AtomicU32::new(1) });
    // SAFETY: the caller still owns the out parameter.
    unsafe { out.write(Box::into_raw(proxy).cast()) };
}

unsafe fn matches(arg: *const GUID, wanted: GUID) -> bool {
    // SAFETY: a COM GUID argument points to a GUID when non-null.
    unsafe { arg.as_ref() }.is_some_and(|a| {
        a.data1 == wanted.data1 && a.data2 == wanted.data2 && a.data3 == wanted.data3 && a.data4 == wanted.data4
    })
}

/// The native object's slots are read in their original (unchanged) table.
unsafe fn slot(native: Object, index: usize) -> *const () {
    // SAFETY: native is a live interface and index comes from its SDK vtable.
    unsafe { native.cast::<*const *const ()>().read().add(index).read() }
}

macro_rules! native_call {
    ($native:expr, $index:literal, $result:ty; $($argument:expr => $kind:ty),* $(,)?) => {{
        let native = $native;
        let call = std::mem::transmute::<*const (), unsafe extern "system" fn(Object, $($kind),*) -> $result>(
            slot(native, $index),
        );
        call(native, $($argument),*)
    }};
}

macro_rules! forward {
    ($name:ident, $index:literal; $($argument:ident : $kind:ty),* $(,)?) => {
        unsafe extern "system" fn $name(this: Object, $($argument: $kind),*) -> HRESULT {
            // SAFETY: dispatch through our proxy and the same SDK slot/ABI.
            unsafe { native_call!((*this.cast::<Proxy>()).native, $index, HRESULT; $($argument => $kind),*) }
        }
    };
}

unsafe extern "system" fn query_interface(this: Object, iid: *const GUID, out: Out) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    // SAFETY: this is our live proxy and requested interface pointers.
    unsafe {
        let proxy = &*this.cast::<Proxy>();
        if matches(iid, IUNKNOWN) || matches(iid, proxy.iid) {
            add_ref(this);
            out.write(this);
            0
        } else {
            native_call!(proxy.native, 0, HRESULT; iid => *const GUID, out => Out)
        }
    }
}

unsafe extern "system" fn add_ref(this: Object) -> u32 {
    // SAFETY: this is our live proxy.
    unsafe { (*this.cast::<Proxy>()).references.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: Object) -> u32 {
    // SAFETY: the caller owns a reference; only the last release frees it.
    unsafe {
        let left = (*this.cast::<Proxy>()).references.fetch_sub(1, Ordering::Release) - 1;
        if left == 0 {
            fence(Ordering::Acquire);
            let proxy = Box::from_raw(this.cast::<Proxy>());
            native_call!(proxy.native, 2, u32;);
        }
        left
    }
}

unsafe extern "system" fn co_create(class: *const GUID, outer: Object, context: u32, iid: *const GUID, out: Out) -> HRESULT {
    let Some(address) = FACTORY.get() else { return E_FAIL };
    // SAFETY: the factory is CoCreateInstance. Successful typed outputs are
    // valid; aggregated COM objects keep their native identity.
    unsafe {
        let call = std::mem::transmute::<usize, CoCreate>(*address);
        let result = call(class, outer, context, iid, out);
        if result >= 0 && outer.is_null() && matches(class, ENUMERATOR_CLASS) && matches(iid, ENUMERATOR_IID) {
            wrap_output(out, ENUMERATOR_IID, &ENUMERATOR);
            tracing::info!("the title's WASAPI device enumerator is wrapped (VI_AUDIO_MUTED)");
        }
        result
    }
}

unsafe extern "system" fn enum_endpoints(this: Object, flow: i32, mask: u32, out: Out) -> HRESULT {
    // SAFETY: slot 3 returns a native IMMDeviceCollection.
    unsafe {
        let result = native_call!((*this.cast::<Proxy>()).native, 3, HRESULT; flow => i32, mask => u32, out => Out);
        if result >= 0 && (flow == E_RENDER || flow == E_ALL) {
            wrap_output(out, COLLECTION_IID, &COLLECTION);
        }
        result
    }
}

unsafe extern "system" fn default_endpoint(this: Object, flow: i32, role: i32, out: Out) -> HRESULT {
    // SAFETY: slot 4 returns a native IMMDevice.
    unsafe {
        let result = native_call!((*this.cast::<Proxy>()).native, 4, HRESULT; flow => i32, role => i32, out => Out);
        if result >= 0 && flow == E_RENDER {
            wrap_output(out, DEVICE_IID, &DEVICE);
        }
        result
    }
}

unsafe extern "system" fn get_device(this: Object, id: *const u16, out: Out) -> HRESULT {
    // SAFETY: slot 5 returns a native IMMDevice.
    unsafe {
        let result = native_call!((*this.cast::<Proxy>()).native, 5, HRESULT; id => *const u16, out => Out);
        if result >= 0 {
            wrap_output(out, DEVICE_IID, &DEVICE);
        }
        result
    }
}

forward!(register_notification, 6; callback: Object);
forward!(unregister_notification, 7; callback: Object);
forward!(get_count, 3; count: *mut u32);

unsafe extern "system" fn device_item(this: Object, index: u32, out: Out) -> HRESULT {
    // SAFETY: slot 4 returns a native IMMDevice.
    unsafe {
        let result = native_call!((*this.cast::<Proxy>()).native, 4, HRESULT; index => u32, out => Out);
        if result >= 0 {
            wrap_output(out, DEVICE_IID, &DEVICE);
        }
        result
    }
}

unsafe extern "system" fn activate(this: Object, iid: *const GUID, context: u32, params: Object, out: Out) -> HRESULT {
    // SAFETY: the native method returns IAudioClient for this IID on success.
    unsafe {
        let result = native_call!((*this.cast::<Proxy>()).native, 3, HRESULT;
            iid => *const GUID, context => u32, params => Object, out => Out);
        if result >= 0 && matches(iid, AUDIO_CLIENT_IID) {
            wrap_output(out, AUDIO_CLIENT_IID, &AUDIO_CLIENT);
        }
        result
    }
}

forward!(open_property_store, 4; access: u32, out: Out);
forward!(get_id, 5; id: *mut *mut u16);
forward!(get_state, 6; state: *mut u32);

forward!(initialize, 3; mode: i32, flags: u32, duration: i64, period: i64, format: *const c_void, session: *const GUID);
forward!(buffer_size, 4; frames: *mut u32);
forward!(stream_latency, 5; time: *mut i64);
forward!(current_padding, 6; frames: *mut u32);
forward!(format_supported, 7; mode: i32, format: *const c_void, closest: Out);
forward!(mix_format, 8; format: Out);
forward!(device_period, 9; default: *mut i64, minimum: *mut i64);
forward!(start, 10;);
forward!(stop, 11;);
forward!(reset, 12;);
forward!(set_event_handle, 13; event: Object);

unsafe extern "system" fn get_service(this: Object, iid: *const GUID, out: Out) -> HRESULT {
    // SAFETY: the native method returns IAudioRenderClient for this IID.
    unsafe {
        let result = native_call!((*this.cast::<Proxy>()).native, 14, HRESULT; iid => *const GUID, out => Out);
        if result >= 0 && matches(iid, RENDER_CLIENT_IID) {
            wrap_output(out, RENDER_CLIENT_IID, &RENDER_CLIENT);
        }
        result
    }
}

forward!(get_buffer, 3; frames: u32, out: *mut *mut u8);

unsafe extern "system" fn release_buffer(this: Object, frames: u32, flags: u32) -> HRESULT {
    // SAFETY: the native method owns the buffer. Silence keeps its frame
    // count and timing while causing the endpoint to ignore the samples.
    let result = unsafe {
        native_call!((*this.cast::<Proxy>()).native, 4, HRESULT; frames => u32, flags | BUFFER_SILENT => u32)
    };
    static SAID: AtomicBool = AtomicBool::new(false);
    if result >= 0 && frames != 0 && !SAID.swap(true, Ordering::Relaxed) {
        tracing::info!("the title's WASAPI render buffers are silent (VI_AUDIO_MUTED)");
    }
    result
}
