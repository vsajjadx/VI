//! What Windows says of an output, read without changing anything of it.

use std::ffi::c_void;

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{IAudioClient, IMMDevice, ISpatialAudioClient, PKEY_AudioEndpoint_FormFactor, WAVEFORMATEX, WAVEFORMATEXTENSIBLE};
use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Variant::VT_UI4;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::Interface;

use super::Endpoint;

const EXTENSIBLE: u16 = 0xFFFE;
/// `cbSize` of a `WAVEFORMATEXTENSIBLE`.
const EXTENSION: u16 = 22;

/// The channels, the mask and the rate of a wave format; a mask of 0 where it has none.
///
/// # Safety
/// `format` is null or a whole wave format, with what its `cbSize` says.
pub unsafe fn shape(format: *const WAVEFORMATEX) -> Option<(u16, u32, u32)> {
    if format.is_null() {
        return None;
    }
    // SAFETY: per the caller. The fields are read where they are: the struct is packed.
    unsafe {
        let base = format.read_unaligned();
        let mask = if base.wFormatTag == EXTENSIBLE && base.cbSize >= EXTENSION {
            (&raw const (*format.cast::<WAVEFORMATEXTENSIBLE>()).dwChannelMask).read_unaligned()
        } else {
            0
        };
        Some((base.nChannels, mask, base.nSamplesPerSec))
    }
}

/// The output's id.
///
/// # Safety
/// `device` is null or a live `IMMDevice`.
pub unsafe fn id(device: *mut c_void) -> Option<String> {
    // SAFETY: borrowed for this call; the text is ours to free.
    unsafe {
        let text = IMMDevice::from_raw_borrowed(&device)?.GetId().ok()?;
        let id = (!text.is_null()).then(|| text.to_string().ok()).flatten();
        CoTaskMemFree(Some(text.0.cast()));
        id
    }
}

/// What the output is; `None` where Windows does not give the format it mixes in.
///
/// # Safety
/// `device` is null or a live `IMMDevice`.
pub unsafe fn read(device: *mut c_void) -> Option<Endpoint> {
    // SAFETY: borrowed for this call. Nothing of the output is changed, and no stream is opened.
    unsafe {
        let device = IMMDevice::from_raw_borrowed(&device)?;
        let format = device.Activate::<IAudioClient>(CLSCTX_ALL, None).ok()?.GetMixFormat().ok()?;
        let shape = shape(format);
        CoTaskMemFree(Some(format.cast()));
        let (channels, mask, rate) = shape?;
        let mut endpoint = Endpoint { channels, mask, rate, ..Endpoint::default() };
        if let Ok(store) = device.OpenPropertyStore(STGM_READ) {
            endpoint.form_factor = number(&store, &PKEY_AudioEndpoint_FormFactor);
        }
        if let Ok(client) = device.Activate::<ISpatialAudioClient>(CLSCTX_ALL, None) {
            endpoint.dynamic = client.GetMaxDynamicObjectCount().ok();
        }
        Some(endpoint)
    }
}

/// # Safety
/// A live property store.
unsafe fn number(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    // SAFETY: the value's kind is looked at before it is read, and it clears itself.
    unsafe {
        let value = store.GetValue(key).ok()?;
        let inner = &value.Anonymous.Anonymous;
        (inner.vt == VT_UI4).then(|| inner.Anonymous.ulVal)
    }
}
