//! Structural compatibility with the Series X 1.0.2.1 layout.
//! Use the original file and the ImageInfo parsed from it, before loader edits.
//! Matching the layout says nothing about the provenance of the executable.

use larp_game::STOCK_1_0_2_1;
use larp_pe::{ImageInfo, ImportSymbol, MACHINE_AMD64, SectionInfo, layout};
use std::collections::BTreeSet;

const BASE: u64 = 0x1_4000_0000;
const MIN_IMAGE_SIZE: u32 = 0x0af3_f000;
const ENTRY: u32 = 0x056a_1ec8;
const PAGE: u32 = 0x1000;

// RVA, virtual extent, minimum initialized extent, access permissions.
// Raw file offsets and metadata in unrelated sections can vary.
const CORE: &[(&str, u32, u32, u32, u32)] = &[
    (".text", 0x0000_1000, 0x05f3_f966, 0x05f3_f966, 0x6000_0000),
    (".rdata", 0x05f4_1000, 0x008a_0c0c, 0x008a_0c0c, 0x4000_0000),
    (".data", 0x067e_2000, 0x043e_c398, 0x0062_2e00, 0xc000_0000),
    (".pdata", 0x0abc_f000, 0x0036_cbac, 0x0036_cbac, 0x4000_0000),
    (".tls", 0x0af3_d000, 0x0000_1481, 0x0000_1481, 0xc000_0000),
];

// Only the platform imports used to distinguish this layout. A change to
// unrelated SDK imports, the number of DLLs or their order is not a new game.
const REQUIRED: &[&str] = &[
    "xmem.dll",
    "d3d12_xs.dll",
    "xg_xs.dll",
    "XboxBvhBuilder.dll",
    "GameInput.dll",
];

pub(crate) fn check(info: &ImageInfo, original: &[u8]) -> Result<(), String> {
    if info.machine != MACHINE_AMD64
        || info.characteristics & 2 == 0
        || info.is_dll()
        || info.subsystem != layout::subsystem::WINDOWS_GUI
        || info.image_base != BASE
        || info.size_of_image < MIN_IMAGE_SIZE
        || info.size_of_image % PAGE != 0
        || info.entry_rva != ENTRY
        || !info.has_relocations
        || !info.has_exception_table
        || !info.has_load_config
    {
        return Err(
            "expected a Series X 1.0.2.1 AMD64 executable with the original entry point".into(),
        );
    }
    let text = sections(info, original)?;
    let tls = info.tls.as_ref().ok_or("missing TLS directory")?;
    if bytes(text, original, ENTRY as usize, 1).is_none()
        || tls.callback_rvas.len() != 2
        || tls
            .callback_rvas
            .iter()
            .any(|&rva| bytes(text, original, rva as usize, 1).is_none())
    {
        return Err("missing or unmapped title entry point or TLS callbacks".into());
    }
    imports(info, original)?;
    sites(|group, rva, expected| {
        if bytes(text, original, rva, expected.len()) != Some(expected) {
            return Err(format!("incompatible {group} at RVA {rva:#x}"));
        }
        Ok(())
    })
}

// A match must fit wholly inside one file-backed virtual section. Neither raw
// padding nor a zero-initialized tail is available for comparing instructions.
fn bytes<'a>(s: &SectionInfo, original: &'a [u8], rva: usize, len: usize) -> Option<&'a [u8]> {
    let delta = u32::try_from(rva).ok()?.checked_sub(s.rva)?;
    let end = delta.checked_add(u32::try_from(len).ok()?)?;
    if len == 0 || end > s.virtual_size.min(s.file_size) {
        return None;
    }
    let start = s.file_offset.checked_add(delta)? as usize;
    original.get(start..s.file_offset.checked_add(end)? as usize)
}

fn sections<'a>(info: &'a ImageInfo, original: &[u8]) -> Result<&'a SectionInfo, String> {
    let opt = layout::optional_header_offset(original).ok_or("missing PE header")?;
    let header = original.get(opt..).ok_or("truncated PE header")?;
    let alignment = layout::read_u32(header, 36).ok_or("missing file alignment")?;
    let headers = layout::read_u32(header, 60).ok_or("missing header size")?;
    if !original.starts_with(b"MZ")
        || !header.starts_with(&0x020bu16.to_le_bytes())
        || layout::read_u32(header, layout::OPT_ADDRESS_OF_ENTRY_POINT) != Some(ENTRY)
        || layout::read_u32(header, 32) != Some(PAGE)
        || !(0x200..=PAGE).contains(&alignment)
        || !alignment.is_power_of_two()
        || headers > PAGE
        || headers as usize > original.len()
        || (headers as usize) < opt.saturating_add(112 + 40 * info.sections.len())
        || headers % alignment != 0
    {
        return Err("invalid PE32+ header or file alignment".into());
    }
    let mut disk = Vec::new();
    let mut mapped = Vec::new();
    for s in &info.sections {
        let span = s.virtual_size.max(s.file_size);
        let end = s.rva.checked_add(span).ok_or("section RVA overflow")?;
        if span == 0
            || s.rva < PAGE
            || s.rva % PAGE != 0
            || end > info.size_of_image
            || (s.characteristics & 0x2000_0000 != 0 && s.rva != CORE[0].1)
        {
            return Err(format!("invalid mapped section at RVA {:#x}", s.rva));
        }
        mapped.push((s.rva, end));
        if s.file_size != 0 {
            let end = s
                .file_offset
                .checked_add(s.file_size)
                .ok_or("section file range overflow")?;
            if s.file_offset < headers
                || s.file_offset % alignment != 0
                || s.file_size % alignment != 0
                || end as usize > original.len()
            {
                return Err(format!("invalid raw section at RVA {:#x}", s.rva));
            }
            disk.push((s.file_offset, end));
        }
    }
    for ranges in [&mut disk, &mut mapped] {
        ranges.sort_unstable();
        if ranges.windows(2).any(|w| w[0].1 > w[1].0) {
            return Err("overlapping PE sections".into());
        }
    }
    for &(name, rva, size, raw, access) in CORE {
        if !info.sections.iter().any(|s| {
            s.rva == rva
                && s.name == name
                && s.virtual_size >= size
                && s.file_size >= raw
                && s.characteristics & 0xe000_0000 == access
        }) {
            return Err(format!("incompatible {name} layout"));
        }
    }
    info.sections
        .iter()
        .find(|s| s.rva == CORE[0].1)
        .ok_or_else(|| "missing code section".into())
}

fn imports(info: &ImageInfo, original: &[u8]) -> Result<(), String> {
    for &name in REQUIRED {
        if !info
            .imports
            .iter()
            .any(|m| m.dll.eq_ignore_ascii_case(name) && !m.entries.is_empty())
        {
            return Err(format!("missing {name} imports"));
        }
    }
    let mut slots = BTreeSet::new();
    for module in &info.imports {
        let name = &module.dll;
        for entry in &module.entries {
            let rva = entry.iat_slot_rva;
            if matches!(&entry.symbol, ImportSymbol::Name { name, .. } if name.is_empty())
                || rva % 8 != 0
                || !slots.insert(rva)
                || !info.sections.iter().any(|s| {
                    (s.rva == CORE[1].1 || s.rva == CORE[2].1)
                        && bytes(s, original, rva as usize, 8).is_some()
                })
            {
                return Err(format!("invalid {name} import at RVA {rva:#x}"));
            }
        }
    }
    Ok(())
}

fn sites(
    mut verify: impl FnMut(&'static str, usize, &[u8]) -> Result<(), String>,
) -> Result<(), String> {
    // The stock identifier selects the existing tables. The candidate file is
    // judged by its original instructions at each required site.
    let hooks = larp_game::hooks::hooks(STOCK_1_0_2_1).ok_or("missing title layout")?;
    let p = hooks.pieces.as_ref().ok_or("missing pieces layout")?;
    for f in [
        p.create,
        p.lock,
        p.graphics_root_view,
        p.compute_root_view,
        p.bvh_geometry,
        p.uav_alias,
    ] {
        verify("pieces", f.rva, f.entry)?;
    }
    for load in p.loads {
        verify("pieces load", load.rva, load.old)?;
    }
    let pager = hooks
        .stream_pager
        .as_ref()
        .ok_or("missing stream pager layout")?;
    for f in [
        pager.init,
        pager.alloc_map,
        pager.free_map,
        pager.span_encode,
        pager.readback_dest,
    ] {
        verify("stream pager", f.rva, f.entry)?;
    }
    let m = larp_game::mips::mips(STOCK_1_0_2_1).ok_or("missing mips layout")?;
    for f in [
        m.residency_update,
        m.release_levels,
        m.release_ready,
        m.drop_ready,
        m.swap_in,
        m.slot_free_memory,
        m.gpu_address,
        m.write_view,
        m.rewrite_view,
        m.readback_once,
        m.init_loaded,
        m.release,
        m.bc_level0,
        m.wind_levels,
        m.rows_from_memory,
    ] {
        verify("mips", f.rva, f.entry)?;
    }
    for fill in &m.fills {
        verify("mips fill", fill.function.rva, fill.function.entry)?;
    }
    for site in [m.ramp_address, m.ramp_layout] {
        verify("mips ramp", site.rva, &site.bytes)?;
    }
    let c = hooks.copy_back.as_ref().ok_or("missing copy back layout")?;
    for f in [
        c.query_item_create,
        c.view_init,
        c.views_setup,
        c.target_create,
        c.targets_a_clear,
        c.copy_from_texture,
        c.free_copy_dest,
    ] {
        verify("copy back", f.rva, f.entry)?;
    }
    verify("copy back read", c.query_read.rva, &c.query_read.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_only_the_file_backed_part_of_a_section() {
        let mut section = SectionInfo {
            name: ".test".into(),
            rva: PAGE,
            virtual_size: 12,
            file_offset: 16,
            file_size: 8,
            characteristics: 0,
        };
        let raw: Vec<u8> = (0..32).collect();
        let base = PAGE as usize;
        assert_eq!(bytes(&section, &raw, base + 6, 2), Some(&raw[22..24]));
        assert_eq!(bytes(&section, &raw, base + 6, 3), None);
        assert_eq!(bytes(&section, &raw[..23], base + 6, 2), None);
        assert_eq!(bytes(&section, &raw, base - 1, 2), None);
        assert_eq!(bytes(&section, &raw, usize::MAX, 1), None);
        assert_eq!(bytes(&section, &raw, base, usize::MAX), None);
        assert_eq!(bytes(&section, &raw, base, 0), None);
        section.file_offset = 4;
        section.virtual_size = 6;
        assert_eq!(bytes(&section, &raw, base + 4, 2), Some(&raw[8..10]));
        assert_eq!(bytes(&section, &raw, base + 4, 3), None);
        section.file_offset = u32::MAX;
        assert_eq!(bytes(&section, &raw, base, 2), None);
    }

    #[test]
    fn visits_all_required_sites_in_the_code_section() {
        let mut groups = std::collections::BTreeMap::new();
        sites(|group, rva, signature| {
            assert!(!signature.is_empty());
            assert!(rva >= CORE[0].1 as usize);
            assert!(rva + signature.len() <= (CORE[0].1 + CORE[0].2) as usize);
            *groups.entry(group).or_insert(0) += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(
            groups,
            std::collections::BTreeMap::from([
                ("pieces", 6),
                ("pieces load", 13),
                ("stream pager", 5),
                ("mips", 15),
                ("mips fill", 8),
                ("mips ramp", 2),
                ("copy back", 7),
                ("copy back read", 1),
            ])
        );
    }
}
