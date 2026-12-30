//! The stream made here, used as the title uses Windows': an output of these tests in place of a real one, and made-up
//! sounds. Nothing is played.

use std::ffi::c_void;
use std::sync::{Arc, Mutex, MutexGuard};

use windows::Win32::Foundation::{E_INVALIDARG, E_NOINTERFACE, E_NOTIMPL, E_POINTER, HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{BLOB, CLSCTX, CLSCTX_ALL, CoTaskMemAlloc, CoTaskMemFree, STGM};
use windows::Win32::System::Variant::VT_BLOB;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, IPropertyStore_Impl};
use windows::core::{Error, GUID, HRESULT, Interface, PWSTR, Result, implement};

use super::mix::object as o;
use super::{probe, stream};

const PERIOD: usize = 480;
const BED_51: u32 = o::FRONT_LEFT | o::FRONT_RIGHT | o::FRONT_CENTER | o::LOW_FREQUENCY | o::SIDE_LEFT | o::SIDE_RIGHT;
const BED_71: u32 = BED_51 | o::BACK_LEFT | o::BACK_RIGHT;
const EVENT: HANDLE = HANDLE(0x5150 as *mut c_void);

/// What an output of the tests is and what it was given.
#[derive(Default)]
struct World {
    channels: u16,
    mask: u32,
    rate: u32,
    /// The stream's flags, channels, mask and rate.
    opened: Option<(u32, u16, u32, u32)>,
    event: isize,
    running: bool,
    gone: bool,
    /// Another program has it for itself.
    busy: bool,
    waiting: usize,
    /// What Windows gave to be written, and all that was.
    lent: Vec<f32>,
    heard: Vec<f32>,
    asked_of_it: Vec<GUID>,
}

type Shared = Arc<Mutex<World>>;

fn look(world: &Shared) -> MutexGuard<'_, World> {
    world.lock().unwrap()
}

/// An output of `channels` with the speakers of `mask`, whose Windows has the spatial client of `spatial` or none.
#[implement(IMMDevice, IMMEndpoint)]
struct Output {
    world: Shared,
    spatial: Option<IMMDevice>,
    id: &'static str,
    /// `EndpointFormFactor`.
    kind: Option<u32>,
}

fn plain(world: &Shared, id: &'static str) -> IMMDevice {
    Output { world: world.clone(), spatial: None, id, kind: None }.into()
}

fn world(channels: u16, mask: u32) -> Shared {
    Arc::new(Mutex::new(World { channels, mask, rate: 48_000, ..World::default() }))
}

/// An output for the tests of the title's setup, of the kind `kind` (`EndpointFormFactor`).
pub(crate) fn output(channels: u16, mask: u32, kind: Option<u32>, spatial: bool, id: &'static str) -> IMMDevice {
    let world = world(channels, mask);
    let spatial = spatial.then(|| stream::output(&plain(&world, id)));
    Output { world, spatial, id, kind }.into()
}

/// As [`output`], while another program has it for itself.
pub(crate) fn busy_output(channels: u16, mask: u32, kind: Option<u32>, id: &'static str) -> IMMDevice {
    let world = world(channels, mask);
    look(&world).busy = true;
    let spatial = Some(stream::output(&plain(&world, id)));
    Output { world, spatial, id, kind }.into()
}

/// Opens a stream for the sounds of `objects` on `device`, as the title's setup does.
pub(crate) fn opens(device: &IMMDevice, objects: u32) -> bool {
    Asking::new(objects).of(&client(device)).is_ok()
}

fn no<T>(code: HRESULT) -> Result<T> {
    Err(Error::from_hresult(code))
}

impl IMMDevice_Impl for Output_Impl {
    fn Activate(&self, iid: *const GUID, context: CLSCTX, params: *const PROPVARIANT, out: *mut *mut c_void) -> Result<()> {
        // SAFETY: the tests' own arguments.
        unsafe {
            look(&self.world).asked_of_it.push(*iid);
            if look(&self.world).gone {
                return no(AUDCLNT_E_DEVICE_INVALIDATED);
            }
            match *iid {
                IAudioClient::IID => {
                    out.write(IAudioClient::from(Client { world: self.world.clone() }).into_raw());
                    Ok(())
                }
                ISpatialAudioClient::IID if let Some(spatial) = &self.spatial => {
                    (spatial.vtable().Activate)(spatial.as_raw(), iid, context, params, out).ok()
                }
                _ => no(E_NOINTERFACE),
            }
        }
    }
    fn OpenPropertyStore(&self, _: STGM) -> Result<IPropertyStore> {
        Ok(Properties { kind: self.kind }.into())
    }
    fn GetId(&self) -> Result<PWSTR> {
        let id: Vec<u16> = self.id.encode_utf16().chain([0]).collect();
        // SAFETY: room for the whole text.
        unsafe {
            let copy = CoTaskMemAlloc(id.len() * 2).cast::<u16>();
            copy.copy_from_nonoverlapping(id.as_ptr(), id.len());
            Ok(PWSTR(copy))
        }
    }
    fn GetState(&self) -> Result<DEVICE_STATE> {
        Ok(DEVICE_STATE_ACTIVE)
    }
}

impl IMMEndpoint_Impl for Output_Impl {
    fn GetDataFlow(&self) -> Result<EDataFlow> {
        Ok(eRender)
    }
}

#[implement(IPropertyStore)]
struct Properties {
    kind: Option<u32>,
}

impl IPropertyStore_Impl for Properties_Impl {
    fn GetCount(&self) -> Result<u32> {
        no(E_NOTIMPL)
    }
    fn GetAt(&self, _: u32, _: *mut PROPERTYKEY) -> Result<()> {
        no(E_NOTIMPL)
    }
    /// Windows gives an empty value for a property that is not there.
    fn GetValue(&self, key: *const PROPERTYKEY) -> Result<PROPVARIANT> {
        // SAFETY: the caller's key.
        let key = unsafe { *key };
        Ok(if key == PKEY_AudioEndpoint_FormFactor {
            self.kind.map(PROPVARIANT::from).unwrap_or_default()
        } else {
            PROPVARIANT::default()
        })
    }
    fn SetValue(&self, _: *const PROPERTYKEY, _: *const PROPVARIANT) -> Result<()> {
        unreachable!("nothing of an output is changed")
    }
    fn Commit(&self) -> Result<()> {
        unreachable!("nothing of an output is changed")
    }
}

#[implement(IAudioClient)]
struct Client {
    world: Shared,
}

const SIZE: usize = 3 * PERIOD;

impl IAudioClient_Impl for Client_Impl {
    fn Initialize(&self, mode: AUDCLNT_SHAREMODE, flags: u32, _: i64, period: i64, format: *const WAVEFORMATEX, _: *const GUID) -> Result<()> {
        assert_eq!((mode, period), (AUDCLNT_SHAREMODE_SHARED, 0));
        // SAFETY: the format under test.
        let (channels, mask, rate) = unsafe { probe::shape(format) }.unwrap();
        if look(&self.world).busy {
            return no(AUDCLNT_E_DEVICE_IN_USE);
        }
        look(&self.world).opened = Some((flags, channels, mask, rate));
        Ok(())
    }
    fn GetBufferSize(&self) -> Result<u32> {
        Ok(SIZE as u32)
    }
    fn GetStreamLatency(&self) -> Result<i64> {
        no(E_NOTIMPL)
    }
    fn GetCurrentPadding(&self) -> Result<u32> {
        let world = look(&self.world);
        if world.gone { no(AUDCLNT_E_DEVICE_INVALIDATED) } else { Ok(world.waiting as u32) }
    }
    fn IsFormatSupported(&self, _: AUDCLNT_SHAREMODE, _: *const WAVEFORMATEX, _: *mut *mut WAVEFORMATEX) -> HRESULT {
        E_NOTIMPL
    }
    fn GetMixFormat(&self) -> Result<*mut WAVEFORMATEX> {
        let world = look(&self.world);
        let format = WAVEFORMATEXTENSIBLE {
            Format: WAVEFORMATEX { wFormatTag: 0xFFFE, nChannels: world.channels, nSamplesPerSec: world.rate, cbSize: 22, ..Default::default() },
            dwChannelMask: world.mask,
            ..Default::default()
        };
        // SAFETY: room for the whole format.
        unsafe {
            let copy = CoTaskMemAlloc(size_of_val(&format)).cast::<WAVEFORMATEXTENSIBLE>();
            copy.write_unaligned(format);
            Ok(copy.cast())
        }
    }
    fn GetDevicePeriod(&self, period: *mut i64, _: *mut i64) -> Result<()> {
        // SAFETY: the caller's value.
        unsafe { period.write(100_000) };
        Ok(())
    }
    fn Start(&self) -> Result<()> {
        look(&self.world).running = true;
        Ok(())
    }
    fn Stop(&self) -> Result<()> {
        look(&self.world).running = false;
        Ok(())
    }
    fn Reset(&self) -> Result<()> {
        look(&self.world).waiting = 0;
        Ok(())
    }
    fn SetEventHandle(&self, event: HANDLE) -> Result<()> {
        look(&self.world).event = event.0 as isize;
        Ok(())
    }
    fn GetService(&self, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        // SAFETY: the caller's arguments.
        unsafe {
            if *iid != IAudioRenderClient::IID {
                return no(E_NOINTERFACE);
            }
            out.write(IAudioRenderClient::from(Render { world: self.world.clone() }).into_raw());
        }
        Ok(())
    }
}

#[implement(IAudioRenderClient)]
struct Render {
    world: Shared,
}

impl IAudioRenderClient_Impl for Render_Impl {
    fn GetBuffer(&self, frames: u32) -> Result<*mut u8> {
        let mut world = look(&self.world);
        if world.waiting + frames as usize > SIZE {
            return no(AUDCLNT_E_BUFFER_TOO_LARGE);
        }
        // What was there before is not silence.
        world.lent = vec![9.0; frames as usize * usize::from(world.channels)];
        Ok(world.lent.as_mut_ptr().cast())
    }
    fn ReleaseBuffer(&self, frames: u32, _: u32) -> Result<()> {
        let mut world = look(&self.world);
        assert_eq!(world.lent.len(), frames as usize * usize::from(world.channels));
        let lent = std::mem::take(&mut world.lent);
        world.heard.extend(lent);
        world.waiting += frames as usize;
        Ok(())
    }
}

/// The parameters the title gives, and what they point to.
struct Asking {
    format: WAVEFORMATEX,
    params: SpatialAudioObjectRenderStreamActivationParams,
}

impl Asking {
    fn new(objects: u32) -> Asking {
        let format = WAVEFORMATEX { wFormatTag: 3, nChannels: 1, nSamplesPerSec: 48_000, nAvgBytesPerSec: 192_000, nBlockAlign: 4, wBitsPerSample: 32, cbSize: 0 };
        let params = SpatialAudioObjectRenderStreamActivationParams {
            StaticObjectTypeMask: AudioObjectType(objects as i32),
            Category: AudioCategory_GameEffects,
            EventHandle: EVENT,
            ..Default::default()
        };
        Asking { format, params }
    }

    fn of(&mut self, client: &ISpatialAudioClient) -> Result<ISpatialAudioObjectRenderStream> {
        self.params.ObjectFormat = &self.format;
        self.sized(client, size_of_val(&self.params))
    }

    fn sized(&mut self, client: &ISpatialAudioClient, size: usize) -> Result<ISpatialAudioObjectRenderStream> {
        let mut asked = PROPVARIANT::default();
        // SAFETY: the blob is this test's own, taken back before the variant would free it.
        unsafe {
            let inner = &mut *asked.Anonymous.Anonymous;
            inner.vt = VT_BLOB;
            inner.Anonymous.blob = BLOB { cbSize: size as u32, pBlobData: (&raw mut self.params).cast() };
            let stream = client.ActivateSpatialAudioStream(&asked);
            std::mem::forget(asked);
            stream
        }
    }
}

fn client(output: &IMMDevice) -> ISpatialAudioClient {
    // SAFETY: an output of these tests.
    unsafe { output.Activate(CLSCTX_ALL, None) }.unwrap()
}

fn begin(stream: &ISpatialAudioObjectRenderStream) -> Result<usize> {
    let (mut moving, mut frames) = (7, 7);
    // SAFETY: a live stream and our own values.
    unsafe { stream.BeginUpdatingAudioObjects(&mut moving, &mut frames)? };
    assert_eq!(moving, 0);
    Ok(frames as usize)
}

/// Writes `value` into every sample of this update.
fn say(sound: &ISpatialAudioObject, frames: usize, value: f32) {
    let (mut samples, mut bytes) = (std::ptr::null_mut(), 0);
    // SAFETY: a live sound within an update; what it lends is filled whole.
    unsafe {
        sound.GetBuffer(&mut samples, &mut bytes).unwrap();
        assert_eq!(bytes as usize, frames * 4);
        std::slice::from_raw_parts_mut(samples.cast::<f32>(), frames).fill(value);
    }
}

/// The tests of the title's setup hook these same classes, for good.
fn alone() -> MutexGuard<'static, ()> {
    let alone = super::ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    crate::modules::audio::forget_outputs();
    alone
}

fn code<T>(result: Result<T>) -> HRESULT {
    result.err().expect("a failure").code()
}

/// The whole way of the title: its output, the client, the formats, the stream, its sounds and two updates.
#[test]
fn every_channel_of_the_title_comes_out_of_its_own_speaker() {
    let _alone = alone();
    // The sounds in the order of the output's channels.
    let surround = [o::FRONT_LEFT, o::FRONT_RIGHT, o::FRONT_CENTER, o::LOW_FREQUENCY];
    let cases: [(u16, u32, u32, Vec<u32>); 4] = [
        (6, 0x3F, BED_51, [&surround[..], &[o::SIDE_LEFT, o::SIDE_RIGHT]].concat()),
        (6, 0x60F, BED_51, [&surround[..], &[o::SIDE_LEFT, o::SIDE_RIGHT]].concat()),
        (8, 0x63F, BED_71, [&surround[..], &[o::BACK_LEFT, o::BACK_RIGHT, o::SIDE_LEFT, o::SIDE_RIGHT]].concat()),
        (2, 0x3, o::FRONT_LEFT | o::FRONT_RIGHT, vec![o::FRONT_LEFT, o::FRONT_RIGHT]),
    ];
    for (channels, mask, bed, order) in cases {
        let world = world(channels, mask);
        let output = stream::output(&plain(&world, "a"));
        let client = client(&output);
        // SAFETY: the calls the title makes, on live interfaces.
        unsafe {
            assert_eq!(client.GetMaxDynamicObjectCount().unwrap(), 0);
            let formats = client.GetSupportedAudioObjectFormatEnumerator().unwrap();
            assert_eq!(formats.GetCount().unwrap(), 1);
            let format = formats.GetFormat(0).unwrap();
            client.IsAudioObjectFormatSupported(format).unwrap();
            assert_eq!(client.GetMaxFrameCount(format).unwrap(), PERIOD as u32);
            CoTaskMemFree(Some(format.cast()));
            client.IsSpatialAudioStreamAvailable(&ISpatialAudioObjectRenderStream::IID, None).unwrap();

            let stream = Asking::new(bed).of(&client).unwrap();
            let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            assert_eq!(look(&world).opened, Some((flags, channels, mask, 48_000)), "the output's own channels");
            assert_eq!(look(&world).event, EVENT.0 as isize);
            let sounds: Vec<ISpatialAudioObject> =
                order.iter().map(|&kind| stream.ActivateSpatialAudioObject(AudioObjectType(kind as i32)).unwrap()).collect();
            stream.Start().unwrap();
            assert!(look(&world).running);
            assert_eq!(std::mem::take(&mut look(&world).heard), vec![0.0; PERIOD * order.len()], "a period of silence first");

            for update in 0..2 {
                look(&world).waiting = 0;
                let frames = begin(&stream).unwrap();
                assert_eq!(frames, PERIOD);
                for (channel, sound) in sounds.iter().enumerate() {
                    assert_eq!(sound.GetAudioObjectType().unwrap().0 as u32, order[channel]);
                    say(sound, frames, (channel + 1) as f32 / 10.0 - update as f32);
                }
                stream.EndUpdatingAudioObjects().unwrap();
                let heard = std::mem::take(&mut look(&world).heard);
                assert_eq!(heard.len(), PERIOD * order.len());
                for frame in heard.chunks_exact(order.len()) {
                    for (channel, value) in frame.iter().enumerate() {
                        assert_eq!(*value, (channel + 1) as f32 / 10.0 - update as f32, "channel {channel} of {mask:#x}");
                    }
                }
            }
            // A sound that is not written this time is silent, not repeated.
            begin(&stream).unwrap();
            stream.EndUpdatingAudioObjects().unwrap();
            assert!(look(&world).heard.iter().all(|value| *value == 0.0));
            drop((sounds, stream));
            assert!(!look(&world).running, "let go, it stops");
        }
    }
}

#[test]
fn what_the_title_does_out_of_turn_is_answered_as_windows_does() {
    let _alone = alone();
    let world = world(6, 0x3F);
    let client = client(&stream::output(&plain(&world, "a")));
    let object = |stream: &ISpatialAudioObjectRenderStream, kind: u32| unsafe { stream.ActivateSpatialAudioObject(AudioObjectType(kind as i32)) };
    // SAFETY: live interfaces and our own values throughout.
    unsafe {
        let stream = Asking::new(BED_51).of(&client).unwrap();
        assert_eq!(stream.GetAvailableDynamicObjectCount().unwrap(), 0);
        assert_eq!(code(object(&stream, o::DYNAMIC)), SPTLAUDCLNT_E_NO_MORE_OBJECTS);
        assert_eq!(code(object(&stream, o::BACK_LEFT)), SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE);
        assert_eq!(code(object(&stream, o::FRONT_LEFT | o::FRONT_RIGHT)), SPTLAUDCLNT_E_STATIC_OBJECT_NOT_AVAILABLE);
        let left = object(&stream, o::FRONT_LEFT).unwrap();
        assert_eq!(code(object(&stream, o::FRONT_LEFT)), SPTLAUDCLNT_E_OBJECT_ALREADY_ACTIVE);

        let (mut samples, mut bytes) = (std::ptr::null_mut(), 0);
        assert_eq!(code(left.GetBuffer(&mut samples, &mut bytes)), SPTLAUDCLNT_E_OUT_OF_ORDER);
        assert_eq!(code(left.SetEndOfStream(0)), SPTLAUDCLNT_E_OUT_OF_ORDER);
        assert_eq!(code(stream.EndUpdatingAudioObjects()), SPTLAUDCLNT_E_OUT_OF_ORDER);
        assert_eq!(code(left.SetPosition(0.0, 0.0, 0.0)), SPTLAUDCLNT_E_PROPERTY_NOT_SUPPORTED);
        begin(&stream).unwrap();
        assert_eq!(code(begin(&stream)), SPTLAUDCLNT_E_OUT_OF_ORDER);

        // Its last update, half of it: then its place is free.
        left.SetVolume(0.5).unwrap();
        say(&left, PERIOD, 1.0);
        left.SetEndOfStream(PERIOD as u32 / 2).unwrap();
        stream.EndUpdatingAudioObjects().unwrap();
        let heard = std::mem::take(&mut look(&world).heard);
        assert_eq!((heard[0], heard[(PERIOD / 2 - 1) * 6], heard[PERIOD / 2 * 6]), (0.5, 0.5, 0.0));
        assert!(!left.IsActive().unwrap().as_bool());
        begin(&stream).unwrap();
        assert_eq!(code(left.GetBuffer(&mut samples, &mut bytes)), SPTLAUDCLNT_E_RESOURCES_INVALIDATED);
        stream.EndUpdatingAudioObjects().unwrap();
        let again = object(&stream, o::FRONT_LEFT).unwrap();
        drop(left);
        assert!(again.IsActive().unwrap().as_bool(), "the one let go was another");
        drop(again);
        assert!(object(&stream, o::FRONT_LEFT).is_ok());

        // Nothing has played since: a full stream takes no more.
        look(&world).waiting = SIZE - PERIOD + 1;
        let before = look(&world).heard.len();
        assert_eq!(begin(&stream).unwrap(), 0);
        stream.EndUpdatingAudioObjects().unwrap();
        assert_eq!(look(&world).heard.len(), before);

        stream.Start().unwrap();
        assert_eq!(code(stream.Start()), SPTLAUDCLNT_E_STREAM_NOT_STOPPED);
        assert_eq!(code(stream.Reset()), SPTLAUDCLNT_E_STREAM_NOT_STOPPED);
        stream.Stop().unwrap();
        stream.Reset().unwrap();

        // The output goes away in mid-game: the title is told, and no update is left open.
        look(&world).gone = true;
        assert_eq!(code(begin(&stream)), AUDCLNT_E_DEVICE_INVALIDATED);
        look(&world).gone = false;
        assert_eq!(begin(&stream).unwrap(), PERIOD);
    }
}

#[test]
fn what_cannot_be_played_is_refused() {
    let _alone = alone();
    let world = world(8, 0x63F);
    let client = client(&stream::output(&plain(&world, "a")));
    let refused = |change: &dyn Fn(&mut Asking)| {
        let mut asking = Asking::new(BED_51);
        change(&mut asking);
        code(asking.of(&client))
    };
    assert_eq!(refused(&|a| a.format.nChannels = 2), AUDCLNT_E_UNSUPPORTED_FORMAT);
    assert_eq!(refused(&|a| a.format.nSamplesPerSec = 44_100), AUDCLNT_E_UNSUPPORTED_FORMAT);
    assert_eq!(refused(&|a| a.params.EventHandle = HANDLE::default()), E_INVALIDARG);
    assert_eq!(refused(&|a| a.params.StaticObjectTypeMask = AudioObjectType(1)), E_INVALIDARG);
    assert_eq!(refused(&|a| a.params.MinDynamicObjectCount = 1), SPTLAUDCLNT_E_NO_MORE_OBJECTS);
    assert_eq!(code(Asking::new(BED_51).sized(&client, 8)), E_INVALIDARG);
    look(&world).gone = true;
    assert_eq!(refused(&|_| ()), AUDCLNT_E_DEVICE_INVALIDATED);
    assert!(look(&world).opened.is_none(), "nothing of the output was opened");
    look(&world).gone = false;
    // SAFETY: our own arguments, one of them none.
    unsafe {
        let null = (client.vtable().ActivateSpatialAudioStream)(client.as_raw(), std::ptr::null(), std::ptr::null(), std::ptr::null_mut());
        assert_eq!(null, E_POINTER);
    }
}

#[test]
fn the_rest_of_the_output_is_the_real_one() {
    let _alone = alone();
    let world = world(6, 0x60F);
    let real = plain(&world, "{an output}");
    let ours = stream::output(&real);
    // SAFETY: live interfaces of these tests.
    unsafe {
        assert_eq!(probe::id(ours.as_raw()).as_deref(), Some("{an output}"));
        assert_eq!(ours.GetState().unwrap(), DEVICE_STATE_ACTIVE);
        assert_eq!(ours.cast::<IMMEndpoint>().unwrap().GetDataFlow().unwrap(), eRender);
        assert!(ours.Activate::<IAudioClient>(CLSCTX_ALL, None).is_ok());
        assert_eq!(code(ours.Activate::<IAudioClient3>(CLSCTX_ALL, None)), E_NOINTERFACE);
        assert_eq!(look(&world).asked_of_it, [IAudioClient::IID, IAudioClient3::IID]);
        // What the decisions are made from.
        let seen = probe::read(real.as_raw()).unwrap();
        assert_eq!((seen.channels, seen.mask, seen.rate, seen.dynamic), (6, 0x60F, 48_000, None));
        assert_eq!(seen.form_factor, None);
        let speakers = probe::read(output(6, 0x3F, Some(1), true, "a").as_raw()).unwrap();
        assert_eq!((speakers.dynamic, speakers.form_factor), (Some(0), Some(1)));
        look(&world).gone = true;
        assert!(probe::read(real.as_raw()).is_none());
        assert!(probe::read(std::ptr::null_mut()).is_none() && probe::id(std::ptr::null_mut()).is_none());
    }
}

/// On this PC's own output: Windows takes the stream as it is asked. It is never started, so nothing sounds.
#[test]
#[ignore = "opens the PC's own output, without playing"]
fn windows_takes_the_stream() {
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    // SAFETY: COM of this thread, and the default output, of which nothing is changed.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
        let real = all.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
        println!("{:?}", probe::read(real.as_raw()).unwrap());
        let event = windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
        for bed in [o::FRONT_LEFT | o::FRONT_RIGHT, BED_51, BED_71] {
            let client = client(&stream::output(&real));
            let mut asking = Asking::new(bed);
            asking.params.EventHandle = HANDLE(event);
            let stream = asking.of(&client).unwrap();
            let sound = stream.ActivateSpatialAudioObject(AudioObjectType(o::FRONT_LEFT as i32)).unwrap();
            let frames = begin(&stream).unwrap();
            assert!(frames > 0);
            say(&sound, frames, 0.0);
            stream.EndUpdatingAudioObjects().unwrap();
            println!("bed {bed:#x}: {frames} frames");
        }
        windows_sys::Win32::Foundation::CloseHandle(event);
    }
}
