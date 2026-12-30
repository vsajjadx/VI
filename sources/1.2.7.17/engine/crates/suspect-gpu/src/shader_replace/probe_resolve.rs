//! The engine's own resolve of the screen probes' light over the frames, in place of the title's program [`PROGRAM`]
//! (`CS_ScreenProbes_TemporalResolve_ReflectiveCaustics`). It computes what the title's does, and:
//!
//! - a pixel that has just come into view starts from the settled light of the same surface close by, where what stood
//!   in front of it stands still in the world, and not from its one raw sample. Without it a dark trail with bright
//!   specks follows a character in front of a pale wall while the camera turns;
//! - a pixel whose history is five frames old at most takes this frame's light as a mean over the same surface.
//!
//! The program (`probe_resolve/34fb51b8a0312e82.compute.hlsl`, its head names those it comes from) is adapted from
//! 808squigg's Fidelity 9785735 (GPL-3.0-or-later); that it is part of the engine and chosen before the folder's files is
//! from build 19 of Kelvaroq-Resurrectum (GPL-3.0-or-later).
//!
//! It is compiled into the engine for both sizes of the host's view heap (`build/embedded_shaders.rs`) and is no file of
//! the replacements' folder. The title's program runs instead, translated as it always was, with [`SWITCH`]`=0`, with
//! `SUSPECT_SHADER_REPLACE=0`, where [`PROGRAM`] is in `SUSPECT_SHADER_REPLACE_SKIP`, on a host without waves of 32
//! lanes, and where the translation does not give what the program reads ([`why_not`]).

use std::path::Path;
use std::sync::OnceLock;

use suspect_shader::emit::{HostShader, SLOT_TABLES, StaticSampler, USER_GROUP_BASE};
use suspect_shader::{RootType, ShaderKind};

use super::{File, checked, parse_env_default_on};

/// Whether it is taken, read once at the start (on; `0`, `off`, `false` and `no`: the title's program).
pub(super) const SWITCH: &str = "SUSPECT_GI_PROBE_RESOLVE";

/// The title's program, by the first 16 hex digits of its container's BLAKE3.
const PROGRAM: &str = "34fb51b8a0312e82";
const STAGE: &str = "compute";

/// The descriptors of the host's view heap, and the program compiled for them (`descriptor::host::probe_view_limit`).
const CODE: [(u32, &[u8]); 2] = [
    (1_000_000, include_bytes!(concat!(env!("OUT_DIR"), "/probe_resolve.heap-1000000.dxil"))),
    (2_097_152, include_bytes!(concat!(env!("OUT_DIR"), "/probe_resolve.heap-2097152.dxil"))),
];

/// Where the program reads the title's two descriptor tables: `ud[1].x` and `ud[1].y`, by root parameter.
const TABLES: [(u8, u32); 2] = [(0, 4), (1, 5)];

fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = !super::switched_off() && parse_env_default_on(std::env::var(SWITCH).ok().as_deref());
        tracing::info!(on, "screen probes' light: the engine's own resolve over the frames ({SWITCH}=0: the title's)");
        on
    })
}

/// Whether `hash` is the program this replaces, and it is to be replaced.
pub(super) fn wanted(hash: &str, stage: &str) -> bool {
    hash == PROGRAM && stage == STAGE && on()
}

/// The program that goes in place of the code of `host`, a translation made for a replacement; None, with one line in the
/// log, where the title's has to run.
pub(super) fn select(host: &HostShader) -> Option<&'static File> {
    match choose(host, heap_slots(), crate::host::wave_lanes()) {
        Ok(file) => Some(file),
        Err(why) => {
            tracing::warn!(hash = PROGRAM, "screen probes' light: the engine's own resolve is left out: {why}; the title's program runs");
            None
        }
    }
}

/// The slots of the host's view heap that the programs have as numbers in their code: the null one that ends it, and the
/// one that shows the title's memory.
fn heap_slots() -> (u32, u32) {
    (suspect_shader::emit::view_heap_limit(), suspect_shader::emit::heap_view_slot())
}

/// The same two as `view_heap_layout.hlsli` works them out for a heap of `size` descriptors.
const fn slots_of(size: u32) -> (u32, u32) {
    (size - 1, size - 1 - (1 << 17) - (1 << 18))
}

/// The variant for a host whose view heap has the `slots` ([`heap_slots`]) and whose waves have from `lanes.0` to
/// `lanes.1` lanes (0: not known).
fn choose(host: &HostShader, slots: (u32, u32), lanes: (u32, u32)) -> Result<&'static File, String> {
    if !(1..=32).contains(&lanes.0) || lanes.1 < 32 {
        return Err(format!("it runs in waves of 32 lanes, and the host's have {} to {}", lanes.0, lanes.1));
    }
    let at = CODE
        .iter()
        .position(|&(size, _)| slots_of(size) == slots)
        .ok_or_else(|| format!("it is not made for a view heap with these slots of the engine's: {slots:?}"))?;
    if let Some(why) = why_not(host) {
        return Err(why);
    }
    made()[at].as_ref().map_err(Clone::clone)
}

/// Both variants, checked as a file of the folder is.
fn made() -> &'static [Result<File, String>; 2] {
    static MADE: OnceLock<[Result<File, String>; 2]> = OnceLock::new();
    MADE.get_or_init(|| {
        CODE.map(|(size, code)| {
            let name = format!("built-in/{PROGRAM}.{STAGE}.heap-{size}.dxil");
            checked(Path::new(&name), code.to_vec(), STAGE, ShaderKind::Compute)
        })
    })
}

/// What of the translation `host` is not as the program takes it to be. What it binds at all is checked for it as for
/// every replacement (`super::apply_file`).
fn why_not(host: &HostShader) -> Option<String> {
    for (slot, place) in TABLES {
        let at = host.user_data.iter().find(|u| (u.root, u.slot, u.dword) == (RootType::Table, slot, 0)).map(|u| u.sparse);
        if at != Some(place) {
            return Some(format!("the descriptor table of root parameter {slot} is at user-data dword {at:?}, not {place}"));
        }
    }
    if !host.root_srvs.contains(&SLOT_TABLES) {
        return Some("the translation does not read its descriptor tables through their lists".to_owned());
    }
    if host.user_data.iter().any(|u| u.root == RootType::Other(USER_GROUP_BASE)) {
        return Some("the title's dispatch can run in parts, and the program does not count them".to_owned());
    }
    if host.global_sampler_regs || !matches!(&host.static_samplers[..], [nearest, linear] if samples(nearest, false) && samples(linear, true)) {
        return Some("its two samplers are not the title's nearest and linear ones".to_owned());
    }
    None
}

/// Whether the sampler reads a picture up to its edge, the nearest texel or the four around.
fn samples(s: &StaticSampler, linear: bool) -> bool {
    // D3D12_FILTER: bits 2 and 4 the four around, magnified and minified; 6 anisotropic; from 7 on a comparison or the
    // least or the most of the four. Its bit 0, between mips, is left out: every picture is read at its first.
    const AROUND: u32 = 0x14;
    const CLAMP: u32 = 3;
    s.filter & !1 == if linear { AROUND } else { 0 } && s.address[0] == CLAMP && s.address[1] == CLAMP && s.mip_lod_bias == 0.0
}

#[cfg(test)]
mod tests;