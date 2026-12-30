//! Where the title sets up its sound output, for the rescue when Windows refuses it
//! (`suspect_hle::spatial_fallback`). Build 1.0.2.1 only.

use crate::hooks::Function;

/// The title's spatial audio endpoint initializer (`title+0x1E7_F580` on
/// 1.0.2.1), called from `aud_engine_init_devices_q` (`title+0x43A_EA20`)
/// with the selected `IMMDevice*`. It runs `IMMDevice::Activate(IID_ISpatialAudioClient)`
/// through `ActivateSpatialAudioStream` and returns 0 when any step fails,
/// which leaves the title silent. When `*force_stereo` (`title+0x9AE_A534`,
/// `u8`) is non-zero the initializer forces stereo format selection.
/// Detoured by `suspect_hle::spatial_fallback` to diagnose COM failures and fall
/// back to a working spatial endpoint (ported from upstream v1.3.0, #3179).
#[derive(Debug, Clone, Copy)]
pub struct SpatialAudioInit {
    /// `aud_spatial_init_q(this, device, headphones, device_changed, config) -> u32`
    /// (`rcx`, `rdx`, `r8d`, `r9d`, `[rsp+0x28]`; returns 1 on success, 0 on failure).
    pub init: Function,
    /// Offset in the image of the title's `u8` force-stereo flag.
    pub force_stereo_rva: usize,
}

/// By the BLAKE3 of the original executable.
const TABLES: &[(&str, SpatialAudioInit)] = &[(
    "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    // Ported from upstream v1.3.0 (#3179), same build.
    SpatialAudioInit {
        // push rbp; push r15; push r14; push r13; push r12; push rsi; push rdi; push rbx.
        init: Function {
            rva: 0x1E7_F580,
            entry: &[0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53],
            rip_relative: &[],
        },
        force_stereo_rva: 0x9AE_A534,
    },
)];

/// The initializer of the build with this BLAKE3 hash, if we have it for it.
pub fn spatial_audio_init(blake3_hex: &str) -> Option<&'static SpatialAudioInit> {
    TABLES.iter().find(|(hash, _)| hash.eq_ignore_ascii_case(blake3_hex)).map(|(_, table)| table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_hash_of_the_known_build_has_the_initializer() {
        let hash = crate::KNOWN_BUILDS[0].blake3;
        assert_eq!(spatial_audio_init(hash).unwrap().init.rva, 0x1E7_F580);
        assert!(spatial_audio_init(&hash[..63]).is_none());
        assert!(spatial_audio_init(&format!("0{}", &hash[1..])).is_none());
    }
}
