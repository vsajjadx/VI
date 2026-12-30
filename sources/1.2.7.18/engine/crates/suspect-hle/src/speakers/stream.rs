//! A spatial stream made here, for an output whose own Windows refuses or does not have: the title sets it up and
//! feeds it as it does with Windows', and its sounds are mixed ([`super::mix`]) into an ordinary shared stream with
//! every channel of the output. The title gets an output of ours that is the real one in everything but its spatial
//! client. As with Windows' own there are no moving sounds, and a sound is one channel of 48 kHz.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, E_OUTOFMEMORY, E_POINTER, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX, CLSCTX_ALL, CoTaskMemAlloc, CoTaskMemFree, STGM};
use windows::Win32::System::Variant::VT_BLOB;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{BOOL, Error, GUID, HRESULT, Interface, PWSTR, Result, implement};

use super::mix::{Mixer, object, usual_mask};
use super::probe;
use super::status::{self, Sent};

const RATE: u32 = 48_000;
/// `REFERENCE_TIME` of a second.
const SECOND: u64 = 10_000_000;
/// The stream's room, three periods of a usual output: one plays, one is ready, one is being written.
const ROOM: i64 = 300_000;
const FLOAT_TAG: u16 = 3;
/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT`.
const FLOAT: GUID = GUID::from_u128(0x0000_0003_0000_0010_8000_00aa_0038_9b71);

/// The one format of a sound, the same as Windows'.
const SOUND: WAVEFORMATEX =
    WAVEFORMATEX { wFormatTag: FLOAT_TAG, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };

fn failed<T>(code: HRESULT) -> Result<T> {
    Err(Error::from_hresult(code))
}

/// An output that is `real` but for its spatial client, which is the one made here.
pub fn output(real: &IMMDevice) -> IMMDevice {
    Output { real: real.clone() }.into()
}

#[implement(IMMDevice, IMMEndpoint)]
struct Output {
    real: IMMDevice,
}

impl IMMDevice_Impl for Output_Impl {
    fn Activate(&self, iid: *const GUID, context: CLSCTX, params: *const PROPVARIANT, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() {
            return failed(E_POINTER);
        }
        // SAFETY: the caller's arguments; `out` was checked. Every other interface is the real output's to give.
        unsafe {
            if iid.as_ref() == Some(&ISpatialAudioClient::IID) {
                out.write(std::ptr::null_mut());
                let client: ISpatialAudioClient = Client { real: self.real.clone() }.into();
                out.write(client.into_raw());
                return Ok(());
            }
            (self.real.vtable().Activate)(self.real.as_raw(), iid, context, params, out).ok()
        }
    }

    fn OpenPropertyStore(&self, access: STGM) -> Result<IPropertyStore> {
        // SAFETY: a live device.
        unsafe { self.real.OpenPropertyStore(access) }
    }

    fn GetId(&self) -> Result<PWSTR> {
        // SAFETY: a live device; the caller frees the text, as it does the real one's.
        unsafe { self.real.GetId() }
    }

    fn GetState(&self) -> Result<DEVICE_STATE> {
        // SAFETY: a live device.
        unsafe { self.real.GetState() }
    }
}

impl IMMEndpoint_Impl for Output_Impl {
    fn GetDataFlow(&self) -> Result<EDataFlow> {
        // SAFETY: a live device.
        unsafe { self.real.cast::<IMMEndpoint>()?.GetDataFlow() }
    }
}

#[implement(ISpatialAudioClient)]
struct Client {
    real: IMMDevice,
}

impl Client {
    fn audio(&self) -> Result<IAudioClient> {
        // SAFETY: a live device.
        unsafe { self.real.Activate(CLSCTX_ALL, None) }
    }
}

/// The frames of 48 kHz in the output's period, rounded up: a frame too many waits in the stream, one too few would
/// run it dry.
fn period(audio: &IAudioClient) -> Result<u32> {
    let mut period = 0;
    // SAFETY: a live client and our own value.
    unsafe { audio.GetDevicePeriod(Some(&mut period), None)? };
    let frames = (period.max(0) as u64 * u64::from(RATE)).div_ceil(SECOND);
    u32::try_from(frames).ok().filter(|frames| (1..=RATE).contains(frames)).ok_or_else(|| Error::from_hresult(AUDCLNT_E_UNSUPPORTED_FORMAT))
}

/// # Safety
/// `format` is null or a wave format.
unsafe fn is_a_sound(format: *const WAVEFORMATEX) -> bool {
    if format.is_null() {
        return false;
    }
    // SAFETY: per the caller.
    let (format, sound) = (unsafe { format.read_unaligned() }, SOUND);
    let parts = |f: WAVEFORMATEX| (f.wFormatTag, f.nChannels, f.nSamplesPerSec, f.nBlockAlign, f.wBitsPerSample);
    parts(format) == parts(sound)
}

/// What the caller of `ActivateSpatialAudioStream` asks for.
struct Wanted {
    objects: u32,
    category: AUDIO_STREAM_CATEGORY,
    event: HANDLE,
}

/// # Safety
/// `params` is null or a variant with, for a blob, its whole content.
unsafe fn wanted(params: *const PROPVARIANT) -> Result<Wanted> {
    type Params = SpatialAudioObjectRenderStreamActivationParams;
    // SAFETY: per the caller; the size is looked at before the content, and only plain fields are read of it.
    unsafe {
        let Some(params) = params.as_ref() else { return failed(E_POINTER) };
        let inner = &*params.Anonymous.Anonymous;
        if inner.vt != VT_BLOB {
            return failed(E_INVALIDARG);
        }
        let blob = inner.Anonymous.blob;
        if (blob.cbSize as usize) < size_of::<Params>() || blob.pBlobData.is_null() {
            return failed(E_INVALIDARG);
        }
        let asked = blob.pBlobData.cast::<Params>();
        if !is_a_sound((&raw const (*asked).ObjectFormat).read_unaligned()) {
            return failed(AUDCLNT_E_UNSUPPORTED_FORMAT);
        }
        let objects = (&raw const (*asked).StaticObjectTypeMask).read_unaligned().0 as u32;
        let event = (&raw const (*asked).EventHandle).read_unaligned();
        if objects & !object::STATIC != 0 || event.is_invalid() {
            return failed(E_INVALIDARG);
        }
        if (&raw const (*asked).MinDynamicObjectCount).read_unaligned() > 0 {
            return failed(SPTLAUDCLNT_E_NO_MORE_OBJECTS);
        }
        Ok(Wanted { objects, category: (&raw const (*asked).Category).read_unaligned(), event })
    }
}

impl ISpatialAudioClient_Impl for Client_Impl {
    fn GetStaticObjectPosition(&self, _: AudioObjectType, _: *mut f32, _: *mut f32, _: *mut f32) -> Result<()> {
        failed(E_NOTIMPL)
    }

    /// Windows says every place there is, whatever the output has.
    fn GetNativeStaticObjectTypeMask(&self) -> Result<AudioObjectType> {
        Ok(AudioObjectType(object::STATIC as i32))
    }

    fn GetMaxDynamicObjectCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetSupportedAudioObjectFormatEnumerator(&self) -> Result<IAudioFormatEnumerator> {
        Ok(Formats.into())
    }

    fn GetMaxFrameCount(&self, format: *const WAVEFORMATEX) -> Result<u32> {
        // SAFETY: the caller's format.
        if !unsafe { is_a_sound(format) } {
            return failed(AUDCLNT_E_UNSUPPORTED_FORMAT);
        }
        period(&self.audio()?)
    }

    fn IsAudioObjectFormatSupported(&self, format: *const WAVEFORMATEX) -> Result<()> {
        // SAFETY: the caller's format.
        if unsafe { is_a_sound(format) } { Ok(()) } else { failed(AUDCLNT_E_UNSUPPORTED_FORMAT) }
    }

    fn IsSpatialAudioStreamAvailable(&self, stream: *const GUID, _: *const PROPVARIANT) -> Result<()> {
        // SAFETY: the caller's id.
        match unsafe { stream.as_ref() } {
            Some(&ISpatialAudioObjectRenderStream::IID) => Ok(()),
            _ => failed(SPTLAUDCLNT_E_STREAM_NOT_AVAILABLE),
        }
    }

    fn ActivateSpatialAudioStream(&self, params: *const PROPVARIANT, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return failed(E_POINTER);
        }
        // SAFETY: the caller's arguments, checked above.
        unsafe {
            out.write(std::ptr::null_mut());
            let wanted = wanted(params)?;
            let feed = Feed::open(&self.audio()?, &wanted)?;
            let sent = Sent { objects: wanted.objects, dynamic: 0, relabeled: false, own_mix: true };
            let stream: ISpatialAudioObjectRenderStream = Stream { feed: Arc::new(feed) }.into();
            stream.query(iid, out).ok()?;
            status::stream(sent);
            Ok(())
        }
    }
}

#[implement(IAudioFormatEnumerator)]
struct Formats;

impl IAudioFormatEnumerator_Impl for Formats_Impl {
    fn GetCount(&self) -> Result<u32> {
        Ok(1)
    }

    /// A copy the caller may free, as Windows gives.
    fn GetFormat(&self, index: u32) -> Result<*mut WAVEFORMATEX> {
        if index != 0 {
            return failed(E_INVALIDARG);
        }
        // SAFETY: room for one format, written whole.
        unsafe {
            let copy = CoTaskMemAlloc(size_of::<WAVEFORMATEX>()).cast::<WAVEFORMATEX>();
            if copy.is_null() {
                return failed(E_OUTOFMEMORY);
            }
            copy.write_unaligned(SOUND);
            Ok(copy)
        }
    }
}

/// One sound that is active.
struct Voice {
    id: u32,
    kind: u32,
    volume: f32,
    /// A period of samples. The title writes them through the pointer it was given, between the start and the end of
    /// an update, so nothing here holds a reference to them but inside one of those two.
    samples: *mut [f32],
    /// Its last update, and how many samples of it there are.
    last: Option<u32>,
}

// SAFETY: the samples are its own, and only looked at with the stream's lock.
unsafe impl Send for Voice {}

impl Drop for Voice {
    fn drop(&mut self) {
        // SAFETY: made by `Box::into_raw`, and freed here only.
        drop(unsafe { Box::from_raw(self.samples) });
    }
}

#[derive(Default)]
struct State {
    running: bool,
    /// The frames of the update being written.
    updating: Option<u32>,
    voices: Vec<Voice>,
    next: u32,
}

impl State {
    fn voice(&mut self, id: u32) -> Result<&mut Voice> {
        self.voices.iter_mut().find(|voice| voice.id == id).ok_or_else(|| Error::from_hresult(SPTLAUDCLNT_E_RESOURCES_INVALIDATED))
    }
}

/// The ordinary stream and what the title feeds it.
struct Feed {
    audio: IAudioClient,
    render: IAudioRenderClient,
    mixer: Mixer,
    objects: u32,
    period: u32,
    size: u32,
    state: Mutex<State>,
}

impl Feed {
    /// # Safety
    /// `audio` is a client of the output that nobody opened yet.
    unsafe fn open(audio: &IAudioClient, wanted: &Wanted) -> Result<Feed> {
        // SAFETY: per the caller; what Windows allocates is freed here, and the format outlives the call it is for.
        unsafe {
            let own = audio.GetMixFormat()?;
            let shape = probe::shape(own);
            CoTaskMemFree(Some(own.cast()));
            let Some((channels, mask, _)) = shape.filter(|(channels, ..)| *channels > 0) else {
                return failed(AUDCLNT_E_UNSUPPORTED_FORMAT);
            };
            let mask = if mask == 0 { usual_mask(channels) } else { mask };
            if let Ok(audio) = audio.cast::<IAudioClient2>() {
                // What kind of sound it is, as the title says it; the output plays without knowing it too.
                let kind = AudioClientProperties { cbSize: size_of::<AudioClientProperties>() as u32, eCategory: wanted.category, ..Default::default() };
                let _ = audio.SetClientProperties(&kind);
            }
            let align = channels * 4;
            let format = WAVEFORMATEXTENSIBLE {
                Format: WAVEFORMATEX {
                    wFormatTag: 0xFFFE,
                    nChannels: channels,
                    nSamplesPerSec: RATE,
                    nAvgBytesPerSec: RATE * u32::from(align),
                    nBlockAlign: align,
                    wBitsPerSample: 32,
                    cbSize: 22,
                },
                Samples: WAVEFORMATEXTENSIBLE_0 { wValidBitsPerSample: 32 },
                dwChannelMask: mask,
                SubFormat: FLOAT,
            };
            // The output's own channels in its own order, so that Windows only changes the rate where it is another.
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            audio.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, ROOM, 0, (&raw const format).cast(), None)?;
            audio.SetEventHandle(wanted.event)?;
            Ok(Feed {
                render: audio.GetService()?,
                mixer: Mixer::new(wanted.objects, channels, mask),
                objects: wanted.objects,
                period: period(audio)?,
                size: audio.GetBufferSize()?,
                state: Mutex::default(),
                audio: audio.clone(),
            })
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes `frames`, the voices or silence.
    ///
    /// # Safety
    /// The stream has room for `frames`.
    unsafe fn write(&self, frames: u32, voices: &[Voice]) -> Result<()> {
        // SAFETY: Windows gives room for the frames, each with a value for every channel, until `ReleaseBuffer`. The
        // title is done with the samples: an update ended, or there are none.
        unsafe {
            let out = self.render.GetBuffer(frames)?.cast::<f32>();
            let out = std::slice::from_raw_parts_mut(out, frames as usize * self.mixer.channels());
            out.fill(0.0);
            for voice in voices {
                let samples = &*voice.samples;
                let whole = voice.last.unwrap_or(frames).min(frames) as usize;
                self.mixer.add(voice.kind, voice.volume, &samples[..whole.min(samples.len())], out);
            }
            self.render.ReleaseBuffer(frames, 0)
        }
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        // SAFETY: our own client; stopping one that does not run says so and does nothing.
        let _ = unsafe { self.audio.Stop() };
    }
}

#[implement(ISpatialAudioObjectRenderStream)]
struct Stream {
    feed: Arc<Feed>,
}

impl ISpatialAudioObjectRenderStreamBase_Impl for Stream_Impl {
    fn GetAvailableDynamicObjectCount(&self) -> Result<u32> {
        Ok(0)
    }

    fn GetService(&self, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if iid.is_null() || out.is_null() {
            return failed(E_POINTER);
        }
        // SAFETY: the caller's arguments, for the ordinary stream's services (its volume, its clock).
        unsafe { (self.feed.audio.vtable().GetService)(self.feed.audio.as_raw(), iid, out).ok() }
    }

    fn Start(&self) -> Result<()> {
        let mut state = self.feed.state();
        if state.running {
            return failed(SPTLAUDCLNT_E_STREAM_NOT_STOPPED);
        }
        // SAFETY: our own stream. A period of silence first: the first event comes when it has begun to play.
        unsafe {
            if self.feed.audio.GetCurrentPadding()? == 0 && self.feed.size >= 2 * self.feed.period {
                self.feed.write(self.feed.period, &[])?;
            }
            self.feed.audio.Start()?;
        }
        state.running = true;
        Ok(())
    }

    fn Stop(&self) -> Result<()> {
        let mut state = self.feed.state();
        state.running = false;
        // SAFETY: our own stream.
        unsafe { self.feed.audio.Stop() }
    }

    fn Reset(&self) -> Result<()> {
        let mut state = self.feed.state();
        if state.running {
            return failed(SPTLAUDCLNT_E_STREAM_NOT_STOPPED);
        }
        state.updating = None;
        state.voices.clear();
        // SAFETY: our own stream, stopped.
        unsafe { self.feed.audio.Reset() }
    }

    fn BeginUpdatingAudioObjects(&self, available: *mut u32, frames: *mut u32) -> Result<()> {
        if available.is_null() || frames.is_null() {
            return failed(E_POINTER);
        }
        let mut state = self.feed.state();
        if state.updating.is_some() {
            return failed(SPTLAUDCLNT_E_OUT_OF_ORDER);
        }
        // SAFETY: our own stream, whose error (an output that is gone) is the title's to know; the caller's two values.
        unsafe {
            let waiting = self.feed.audio.GetCurrentPadding()?;
            let room = self.feed.size.saturating_sub(waiting);
            // No room: an update without frames, as Windows' when it is called too soon.
            let now = if room >= self.feed.period { self.feed.period } else { 0 };
            for voice in &state.voices {
                (*voice.samples).fill(0.0);
            }
            state.updating = Some(now);
            available.write(0);
            frames.write(now);
            crate::modules::audio::count_spatial_update(now);
        }
        Ok(())
    }

    fn EndUpdatingAudioObjects(&self) -> Result<()> {
        let mut state = self.feed.state();
        let Some(frames) = state.updating.take() else {
            return failed(SPTLAUDCLNT_E_OUT_OF_ORDER);
        };
        // SAFETY: there was room when the update began, and only this stream takes it.
        let written = if frames == 0 { Ok(()) } else { unsafe { self.feed.write(frames, &state.voices) } };
        state.voices.retain(|voice| voice.last.is_none());
        written
    }
}

impl ISpatialAudioObjectRenderStream_Impl for Stream_Impl {
    fn ActivateSpatialAudioObject(&self, kind: AudioObjectType) -> Result<ISpatialAudioObject> {
        let kind = kind.0 as u32;
        if kind == object::DYNAMIC {
            return failed(SPTLAUDCLNT_E_NO_MORE_OBJECTS);
        }
        if !kind.is_power_of_two() || kind & self.feed.objects == 0 {
            return failed(SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE);
        }
        let mut state = self.feed.state();
        if state.voices.iter().any(|voice| voice.kind == kind) {
            return failed(SPTLAUDCLNT_E_OBJECT_ALREADY_ACTIVE);
        }
        state.next = state.next.wrapping_add(1);
        let id = state.next;
        let samples = Box::into_raw(vec![0.0; self.feed.period as usize].into_boxed_slice());
        state.voices.push(Voice { id, kind, volume: 1.0, samples, last: None });
        Ok(Sound { feed: self.feed.clone(), id, kind }.into())
    }
}

/// The title's hold of one [`Voice`]: let go, the sound ends and its place is free.
#[implement(ISpatialAudioObject)]
struct Sound {
    feed: Arc<Feed>,
    id: u32,
    kind: u32,
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.feed.state().voices.retain(|voice| voice.id != self.id);
    }
}

impl ISpatialAudioObjectBase_Impl for Sound_Impl {
    fn GetBuffer(&self, buffer: *mut *mut u8, bytes: *mut u32) -> Result<()> {
        if buffer.is_null() || bytes.is_null() {
            return failed(E_POINTER);
        }
        let mut state = self.feed.state();
        let Some(frames) = state.updating else {
            return failed(SPTLAUDCLNT_E_OUT_OF_ORDER);
        };
        let voice = state.voice(self.id)?;
        // SAFETY: the caller's two values.
        unsafe {
            buffer.write(voice.samples.cast());
            bytes.write(frames * 4);
        }
        Ok(())
    }

    fn SetEndOfStream(&self, frames: u32) -> Result<()> {
        let mut state = self.feed.state();
        if state.updating.is_none() {
            return failed(SPTLAUDCLNT_E_OUT_OF_ORDER);
        }
        state.voice(self.id)?.last = Some(frames);
        Ok(())
    }

    fn IsActive(&self) -> Result<BOOL> {
        Ok(self.feed.state().voice(self.id).is_ok().into())
    }

    fn GetAudioObjectType(&self) -> Result<AudioObjectType> {
        Ok(AudioObjectType(self.kind as i32))
    }
}

impl ISpatialAudioObject_Impl for Sound_Impl {
    /// Only a moving sound has a place of its own.
    fn SetPosition(&self, _: f32, _: f32, _: f32) -> Result<()> {
        failed(SPTLAUDCLNT_E_PROPERTY_NOT_SUPPORTED)
    }

    fn SetVolume(&self, volume: f32) -> Result<()> {
        self.feed.state().voice(self.id)?.volume = volume;
        Ok(())
    }
}
