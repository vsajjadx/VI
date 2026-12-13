//! Keep file identity separate from table selection. No writes or loading here.
//! The fast path preserves every setting of the two previously supported images.
use larp_pe::ImageInfo;

pub(crate) type Budgets = [(usize, u8, u32); 2];

#[derive(Debug)]
pub(crate) struct Profile {
    pub(crate) label: &'static str,
    pub(crate) tables: &'static str,
    pub(crate) budgets: Budgets,
}

pub(crate) fn resolve(actual: &str, info: &ImageInfo, data: &[u8]) -> Result<Profile, String> {
    let known = larp_game::identify(larp_game::layout_hash(actual));
    let tables = known.map_or(larp_game::STOCK_1_0_2_1, |build| build.blake3);
    let caps = larp_game::hooks::hooks(tables)
        .and_then(|h| h.capacities.as_ref())
        .ok_or("missing VI display layout")?;
    let mut budgets = caps.backbuffer_budget_sites(actual);
    let label = if let Some(build) = known {
        if actual.eq_ignore_ascii_case(tables) {
            build.label
        } else {
            "Xbox Series audited 1.0.2.1"
        }
    } else {
        crate::compatible::check(info, data)?;
        // The two supported distributions have different Series X operands.
        // Match the instructions in the original file, and pass their actual
        // operands to the existing compare-before-write display code.
        for (rva, op, expected) in &mut budgets {
            let at = *rva as u32;
            let file = info
                .rva_to_file_offset(at)
                .ok_or("missing display allocation")?;
            if info.rva_to_file_offset(at + 4) != file.checked_add(4) {
                return Err("display allocation crosses a section boundary".into());
            }
            let start = file as usize;
            let code = data
                .get(start..start + 5)
                .ok_or("truncated display allocation")?;
            let value = u32::from_le_bytes(code[1..].try_into().unwrap());
            if code[0] != *op
                || !(0x0020_0000..=0x2000_0000).contains(&value)
                || value % 0x20_0000 != 0
            {
                return Err(format!("unrecognized display allocation at {at:#x}"));
            }
            *expected = value;
        }
        "Xbox Series compatible 1.0.2.1"
    };
    Ok(Profile {
        label,
        tables,
        budgets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    // Read a user-supplied executable once. Tests change a private in-memory
    // copy only and never load, map, write or execute it.
    #[test]
    #[ignore = "requires VI_COMPAT_TEST_EXE pointing at a compatible game executable"]
    fn real_title_compatible_variants_use_distinct_cache_keys() {
        let path = PathBuf::from(std::env::var_os("VI_COMPAT_TEST_EXE").unwrap());
        let mut data = std::fs::read(path).unwrap();
        let digest = blake3::hash(&data);
        let info = ImageInfo::parse(&data).unwrap();
        let base = resolve(&digest.to_hex(), &info, &data).unwrap();
        let tables = base.tables;
        let hook = larp_game::hooks::hooks(tables).unwrap();
        let verify = |data: &[u8], want: u32| {
            let prepared = larp_loader::prepare(data).unwrap();
            assert_ne!(digest, prepared.original_hash);
            assert!(
                larp_game::identify(larp_game::layout_hash(&prepared.original_hash.to_hex()))
                    .is_none()
            );
            let picked = resolve(&prepared.original_hash.to_hex(), &prepared.info, data).unwrap();
            assert_eq!(picked.tables, tables);
            assert_eq!(picked.budgets[1].2, want);
            assert!(picked.label.contains("compatible"));
            assert!(
                prepared
                    .file_name()
                    .contains(&prepared.original_hash.to_hex()[..16])
            );
            eprintln!(
                "{} / {} MiB / {}",
                picked.label,
                want >> 20,
                prepared.file_name()
            );
            prepared.file_name()
        };
        let fh = larp_pe::layout::file_header_offset(&data).unwrap();
        data[fh + 4] ^= 0x80; // timestamp
        let first = verify(&data, base.budgets[1].2);
        data.extend_from_slice(b"trailing metadata");
        let second = verify(&data, base.budgets[1].2);
        assert_ne!(first, second);
        let at = |rva: usize| info.rva_to_file_offset(rva as u32).unwrap() as usize;
        let budget = at(base.budgets[1].0);
        let alternate = if base.budgets[1].2 == 0x0400_0000 {
            0x0120_0000_u32
        } else {
            0x0400_0000_u32
        };
        data[budget + 1..budget + 5].copy_from_slice(&alternate.to_le_bytes());
        verify(&data, alternate);
        let p = hook.pieces.as_ref().unwrap();
        for rva in [
            base.budgets[1].0,
            p.create.rva,
            p.loads[0].rva,
            hook.stream_pager.as_ref().unwrap().init.rva,
            larp_game::mips::mips(tables).unwrap().residency_update.rva,
            hook.copy_back.as_ref().unwrap().query_read.rva,
        ] {
            data[at(rva)] ^= 1;
            let rejected = resolve(&blake3::hash(&data).to_hex(), &info, &data).unwrap_err();
            eprintln!("Rejected incompatible fixture: {rejected}");
            data[at(rva)] ^= 1;
        }
        let mut reordered = info.clone();
        reordered.imports.reverse();
        assert!(crate::compatible::check(&reordered, &data).is_ok());
        reordered
            .imports
            .retain(|m| !m.dll.eq_ignore_ascii_case("xmem.dll"));
        assert!(crate::compatible::check(&reordered, &data).is_err());
        let mut different_entry = info.clone();
        different_entry.entry_rva += 1;
        assert!(crate::compatible::check(&different_entry, &data).is_err());
        let truncated = &data[..4096];
        assert!(resolve(&blake3::hash(truncated).to_hex(), &info, truncated).is_err());
    }
}
