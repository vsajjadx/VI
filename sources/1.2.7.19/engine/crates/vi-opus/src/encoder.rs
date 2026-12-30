//! Fixed-rate stereo audio for devices with a 10-ms, 200-byte packet slot.

use std::ffi::{c_int, c_uchar, c_void};
use std::ptr::NonNull;

use super::Error;

unsafe extern "C" {
    fn opus_encoder_create(
        fs: i32,
        channels: c_int,
        application: c_int,
        error: *mut c_int,
    ) -> *mut c_void;
    fn opus_encoder_ctl(st: *mut c_void, request: c_int, ...) -> c_int;
    fn opus_encode_float(
        st: *mut c_void,
        pcm: *const f32,
        frames: c_int,
        data: *mut c_uchar,
        max_bytes: i32,
    ) -> i32;
    fn opus_encoder_destroy(st: *mut c_void);
}

// include/opus_defines.h in the bundled reference implementation.
const APPLICATION_AUDIO: c_int = 2049;
const SET_BITRATE: c_int = 4002;
const SET_VBR: c_int = 4006;
const SET_COMPLEXITY: c_int = 4010;
const INTERNAL_ERROR: c_int = -3;

/// A stateful, low-CPU Opus stream. Reuse it across consecutive packets.
pub struct StereoEncoder(NonNull<c_void>);

// SAFETY: libopus keeps its state in the encoder. Encoding requires exclusive access.
unsafe impl Send for StereoEncoder {}

impl StereoEncoder {
    pub const FRAMES: usize = 480;
    pub const BYTES: usize = 200;

    pub fn new() -> Result<Self, Error> {
        let mut status = 0;
        // SAFETY: libopus takes ordinary parameters and a valid pointer to one status code.
        let ptr = unsafe { opus_encoder_create(48_000, 2, APPLICATION_AUDIO, &mut status) };
        let encoder = Self(NonNull::new(ptr).ok_or(Error(if status == 0 {
            INTERNAL_ERROR
        } else {
            status
        }))?);
        if status != 0 {
            return Err(Error(status));
        }
        let bitrate = Self::BYTES as c_int * 8 * 100;
        for (request, value) in [(SET_BITRATE, bitrate), (SET_VBR, 0), (SET_COMPLEXITY, 0)] {
            // SAFETY: each of these encoder requests takes one signed 32-bit integer.
            let status = unsafe { opus_encoder_ctl(encoder.0.as_ptr(), request, value) };
            if status != 0 {
                return Err(Error(status));
            }
        }
        Ok(encoder)
    }

    /// The fixed array sizes guarantee a whole stereo block and room for one packet.
    pub fn encode(
        &mut self,
        pcm: &[[f32; 2]; Self::FRAMES],
        out: &mut [u8; Self::BYTES],
    ) -> Result<(), Error> {
        // SAFETY: Rust's nested arrays are contiguous, giving 480 interleaved stereo frames.
        let n = unsafe {
            opus_encode_float(
                self.0.as_ptr(),
                pcm.as_ptr().cast(),
                Self::FRAMES as c_int,
                out.as_mut_ptr(),
                Self::BYTES as i32,
            )
        };
        match n {
            n if n == Self::BYTES as i32 => Ok(()),
            n if n < 0 => Err(Error(n)),
            _ => Err(Error(INTERNAL_ERROR)),
        }
    }
}

impl Drop for StereoEncoder {
    fn drop(&mut self) {
        // SAFETY: this is the one owning reference, including on configuration failure.
        unsafe { opus_encoder_destroy(self.0.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Decoder;

    #[test]
    fn fixed_size_stereo_packets_decode_as_ten_ms_even_at_silence() {
        let mut encoder = StereoEncoder::new().unwrap();
        let mut decoder = Decoder::new(48_000, 2).unwrap();
        let tone = std::array::from_fn(|i| {
            let phase = i as f32 * std::f32::consts::TAU / 48.0;
            [0.4 * phase.sin(), 0.3 * (phase * 2.0).sin()]
        });
        let mut packet = [0; StereoEncoder::BYTES];
        let mut pcm = [0.0; StereoEncoder::FRAMES * 2];
        for i in 0..5 {
            encoder
                .encode(if i == 0 { &[[0.0; 2]; 480] } else { &tone }, &mut packet)
                .unwrap();
            assert_eq!(decoder.decode(&packet, 480, &mut pcm), Ok(480));
            assert!(pcm.iter().all(|v| v.is_finite()));
            if i == 0 {
                assert!(pcm.iter().all(|v| v.abs() < 0.001));
            }
            if i >= 2 {
                for channel in 0..2 {
                    assert!(pcm[channel..].iter().step_by(2).any(|v| v.abs() > 0.1));
                }
            }
        }
    }
}
