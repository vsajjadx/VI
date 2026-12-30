//! Where the title keeps its cars' wheel and lamp records and takes them out again (`apps/suspect`
//! `addon_records.rs`). Build 1.0.2.1 only.

use crate::hooks::Function;

/// One kind of record: the store it is in, and the function that takes a record out of it.
#[derive(Debug, Clone, Copy)]
pub struct Records {
    pub what: &'static str,
    /// The image offset of the pointer to the store.
    pub store: usize,
    /// `(record)`: finds the store's entry by the record's name (`record + 8`) and takes it out.
    pub remove: Function,
}

#[derive(Debug, Clone, Copy)]
pub struct AddonRecords {
    pub kinds: [Records; 2],
    /// The image offset of the address the stores' 32-bit entries count from.
    pub heap: usize,
}

/// Right after a removal's entry: `mov rsi, [rip+disp32]`, which reads the pointer to the store.
pub const LOAD_STORE: [u8; 3] = [0x48, 0x8B, 0x35];

/// `push r14; push rsi; push rdi; push rbx; sub rsp, 28h`.
const ENTRY: &[u8] = &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xEC, 0x28];

/// By the BLAKE3 of the original executable.
const SERIES_X_RECORDS: AddonRecords = AddonRecords {
        kinds: [
            Records { what: "wheel", store: 0x93F_35D0, remove: Function { rva: 0x32D_3B00, entry: ENTRY, rip_relative: &[] } },
            Records { what: "lamp", store: 0x9A6_31E8, remove: Function { rva: 0x32D_3770, entry: ENTRY, rip_relative: &[] } },
        ],
        heap: 0xAB8_3EC0,
    };

const TABLES: &[(&str, AddonRecords)] = &[(
    "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93",
    SERIES_X_RECORDS,
), (crate::VI_LOCAL_ID, SERIES_X_RECORDS)];

/// Those of the build with this BLAKE3 hash, if we have them for it.
pub fn addon_records(blake3_hex: &str) -> Option<&'static AddonRecords> {
    TABLES.iter().find(|(hash, _)| hash.eq_ignore_ascii_case(blake3_hex)).map(|(_, records)| records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_builds_have_them_and_no_other_does() {
        for build in crate::KNOWN_BUILDS {
            assert!(addon_records(build.blake3).is_some(), "{}", build.label);
        }
        assert!(addon_records(&"0".repeat(64)).is_none());
    }
}
