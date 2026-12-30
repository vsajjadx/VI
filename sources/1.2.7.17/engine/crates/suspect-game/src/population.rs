//! Where the title says how many people and vehicles it wants, for the crowd and traffic
//! densities (`suspect_hle::population`, `apps/suspect` `population.rs`). Build 1.0.2.1 only.

use crate::hooks::Function;

/// Population density getter functions in the title executable (`suspect_hle::population`),
/// scaled on return to adjust ambient pedestrian crowds and road/parked traffic live.
#[derive(Debug, Clone, Copy)]
pub struct Population {
    /// `CPedPopulation` desired active ped count fraction (`0..=1.0` returned in `xmm0`).
    pub ped_desired_scale: Function,
    /// `CPedPopulation` ambient/zone ped density multiplier (leaf returning `f32` in `xmm0`).
    pub ped_density: Function,
    /// `CPedPopulation` scenario cluster ped density multiplier (leaf returning `f32` in `xmm0`).
    pub ped_scenario_density: Function,
    /// `CVehiclePopulation` road vehicle density multiplier (leaf returning `f32` in `xmm0`).
    pub vehicle_density: Function,
    /// `CVehiclePopulation` parked/ambient vehicle density multiplier (leaf returning `f32` in `xmm0`).
    pub vehicle_parked_density: Function,
}

/// By the BLAKE3 of the original executable.
const TABLES: &[(&str, Population)] = &[(
    "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    Population {
        // sub rsp, 48h; vmovaps [rsp+30h], xmm7.
        ped_desired_scale: Function {
            rva: 0x4_0580,
            entry: &[0x48, 0x83, 0xEC, 0x48, 0xC5, 0xF8, 0x29, 0x7C, 0x24, 0x30],
            rip_relative: &[],
        },
        // vmovss xmm0, [rip+disp32] (leaf returning density multiplier in xmm0).
        ped_density: Function {
            rva: 0x4ED_4F00,
            entry: &[0xC5, 0xFA, 0x10, 0x05, 0x78, 0x09, 0xF0, 0x01],
            rip_relative: &[4],
        },
        // vmovss xmm0, [rip+disp32] (leaf returning scenario density multiplier in xmm0).
        ped_scenario_density: Function {
            rva: 0xE_9F40,
            entry: &[0xC5, 0xFA, 0x10, 0x05, 0x3C, 0xB9, 0xCE, 0x06],
            rip_relative: &[4],
        },
        // vmovss xmm0, [rip+disp32] (leaf returning road vehicle density multiplier in xmm0).
        vehicle_density: Function {
            rva: 0x513_F300,
            entry: &[0xC5, 0xFA, 0x10, 0x05, 0x0C, 0x8A, 0x36, 0x05],
            rip_relative: &[4],
        },
        // vmovss xmm0, [rip+disp32] (leaf returning parked vehicle density multiplier in xmm0).
        vehicle_parked_density: Function {
            rva: 0x4F5_66A0,
            entry: &[0xC5, 0xFA, 0x10, 0x05, 0x78, 0x16, 0x55, 0x05],
            rip_relative: &[4],
        },
    },
)];

/// The getters of the build with this BLAKE3 hash, if we have them for it.
pub fn population(blake3_hex: &str) -> Option<&'static Population> {
    TABLES.iter().find(|(hash, _)| hash.eq_ignore_ascii_case(blake3_hex)).map(|(_, table)| table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_hash_of_the_known_build_has_the_getters() {
        let hash = crate::KNOWN_BUILDS[0].blake3;
        assert!(population(hash).is_some() && population(&hash.to_uppercase()).is_some());
        assert!(population(&hash[..63]).is_none());
        assert!(population(&format!("0{}", &hash[1..])).is_none());
    }

    #[test]
    fn every_entry_can_be_displaced_and_every_leaf_moves_its_load() {
        let p = population(crate::KNOWN_BUILDS[0].blake3).unwrap();
        for f in [&p.ped_desired_scale, &p.ped_density, &p.ped_scenario_density, &p.vehicle_density, &p.vehicle_parked_density] {
            assert!((5..=19).contains(&f.entry.len()), "{:#x}", f.rva);
            assert!(f.rip_relative.iter().all(|at| at + 4 <= f.entry.len()), "{:#x}", f.rva);
            assert_eq!(f.entry.starts_with(&[0xC5, 0xFA, 0x10, 0x05]), f.rip_relative == [4], "{:#x}", f.rva);
        }
    }
}
