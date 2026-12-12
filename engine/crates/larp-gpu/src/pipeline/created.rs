//! Every pipeline the title creates, kept on disk as the title described
//! it with the containers of its shaders, so that the next start can make
//! the host pipeline of each before the title creates it (`make::listed`).
//!
//! The title creates its whole set while it loads, the same in every run:
//! some 60,000 in its first seconds, before its menu (54,474 vertex and
//! pixel pipelines, its 2,682 compute, 2,829 with a mesh stage), and some
//! 23,500 after the start is pressed, about 23 s before its world's first
//! frame (21,984 of them with a mesh stage: the world's materials); tens
//! more in minutes of play. It never says which of
//! them a place in the world draws with: its own are precompiled, so it
//! creates every permutation and binds what it needs. Compiled anew the
//! second batch takes minutes (3.5 of them on 32 threads) and
//! the title gives it 23 seconds; with this list they are compiled while
//! the menu shows.
//!
//! A record is one creation: its shaders by stage and container hash, then
//! the subobjects of its stream that the graphics state reads
//! (`GraphicsState::read`), as the title passed them, with an input
//! layout's elements and names written out in place of its pointers. A
//! record replayed goes through the same reading as the title's call, so
//! the list outlives a change to how those subobjects are read, and a
//! change to the translator. A subobject type the reading newly takes is
//! not in the records written before: the runs after such a change list
//! those creations again, and the files are then to be deleted for a run
//! to write anew.
//!
//! Three files beside the pipelines' blobs. [`FILE`]: [`TAG`], then each record
//! behind its length. [`SHADERS_FILE`]: the containers the records name.
//! [`QUADS_FILE`]: the keys of the pipelines a draw asked a quad mask
//! variant of, which the title says only at the draw ([`note_quad`]). A
//! run appends what the files lack; creations are told apart by the key a
//! title pipeline has across runs (`make::key_of`: the title's bytes can
//! differ in their padding). The creating thread only puts its record
//! aside ([`note`]); the files are read and written by whoever saves
//! ([`save`]: the blobs' writer, and the end). A run's first save reads the files whole
//! and works out every record's key, on the saving thread. A file's
//! reading ends at the first record that does not read (one a kill cut
//! short), and the next append writes over it.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::io::{Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::PCSTR;

use super::Shader;
use super::host::{AttachmentProfile, GraphicsState};
use super::required::{self, MeshHints, MeshRecipe, Scores};

const FILE: &str = "created-pipelines.bin";
const TAG: &[u8; 8] = b"VICPSOS1";
/// The containers of the listed creations' shaders, each behind its length.
const SHADERS_FILE: &str = "created-shaders.bin";
const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";
/// The keys of the pipelines a draw asked a quad mask variant of, a line each.
const QUADS_FILE: &str = "quad-pipelines.txt";

/// The stages a record names, by their number in it.
const STAGES: [&str; 8] = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"];

/// The input layout's subobject type: the one whose data is pointers.
const INPUT_LAYOUT: u32 = 12;

/// One creation, taken down while the title's description is read.
pub(crate) struct Record {
    /// Per shader: its stage's number, then its container hash.
    shaders: Vec<u8>,
    count: u8,
    /// The subobjects of a stream, each as its type, its length and its
    /// data; `None` for a description that is no stream.
    state: Option<Vec<u8>>,
}

impl Record {
    pub(crate) fn new(stream: bool) -> Record {
        Record { shaders: Vec::new(), count: 0, state: stream.then(Vec::new) }
    }

    pub(crate) fn shader(&mut self, s: &Shader) {
        let (Some(stage), Ok(hash)) = (STAGES.iter().position(|&n| n == s.stage), u64::from_str_radix(&s.hash, 16))
        else {
            return;
        };
        self.shaders.push(stage as u8);
        self.shaders.extend_from_slice(&hash.to_le_bytes());
        self.count += 1;
    }

    /// Takes down a subobject the graphics state read.
    ///
    /// # Safety
    /// `at` points at a whole subobject of type `kind`, `size` bytes long.
    pub(crate) unsafe fn subobject(&mut self, kind: u32, at: *const u8, size: usize) {
        let Some(state) = &mut self.state else { return };
        let mut data = Vec::new();
        if kind == INPUT_LAYOUT {
            // SAFETY: an input layout's description lies at +8; its
            // elements and their names are the title's, alive for the call.
            unsafe {
                let layout = at.add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().read_unaligned();
                if layout.pInputElementDescs.is_null() {
                    return;
                }
                let elements = std::slice::from_raw_parts(layout.pInputElementDescs, layout.NumElements as usize);
                data.extend_from_slice(&layout.NumElements.to_le_bytes());
                for e in elements {
                    let name = CStr::from_ptr(e.SemanticName.0.cast()).to_bytes();
                    data.extend_from_slice(&(name.len() as u32).to_le_bytes());
                    data.extend_from_slice(name);
                    for field in [
                        e.SemanticIndex,
                        e.Format.0 as u32,
                        e.InputSlot,
                        e.AlignedByteOffset,
                        e.InputSlotClass.0 as u32,
                        e.InstanceDataStepRate,
                    ] {
                        data.extend_from_slice(&field.to_le_bytes());
                    }
                }
            }
        } else {
            // SAFETY: the caller's subobject; its data begins at +4.
            data.extend_from_slice(unsafe { std::slice::from_raw_parts(at.add(4), size.saturating_sub(4)) });
        }
        state.extend_from_slice(&kind.to_le_bytes());
        state.extend_from_slice(&(data.len() as u32).to_le_bytes());
        state.extend_from_slice(&data);
    }

    fn body(&self) -> Vec<u8> {
        let mut body = vec![self.count];
        body.extend_from_slice(&self.shaders);
        body.push(u8::from(self.state.is_some()));
        body.extend_from_slice(self.state.as_deref().unwrap_or_default());
        body
    }
}

/// This run's creations: their keys and their shaders' hashes, and what
/// of them is not looked up in the files yet (records by key, containers
/// by hash); and the pipelines a draw asked a quad mask variant of.
#[derive(Default)]
struct Noted {
    keys: HashSet<String>,
    fresh: Vec<(String, Vec<u8>)>,
    shaders: HashSet<String>,
    fresh_shaders: Vec<(String, Vec<u8>)>,
    quads: HashSet<String>,
    fresh_quads: Vec<String>,
}

static NOTED: Mutex<Option<Noted>> = Mutex::new(None);

/// The title created the pipeline with `key`, described by `record`, of
/// `shaders`: put aside for the next save, with the containers of its
/// shaders, if this run has not seen the key. Nothing is kept without a
/// cache folder.
pub(crate) fn note(key: &str, record: &Record, shaders: &[Arc<Shader>]) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.keys.insert(key.to_owned()) {
        noted.fresh.push((key.to_owned(), record.body()));
        for s in shaders {
            if noted.shaders.insert(s.hash.clone()) {
                noted.fresh_shaders.push((s.hash.clone(), s.container.clone()));
            }
        }
    }
}

/// A draw asked for the quad mask variant of the pipeline with `key`.
pub(crate) fn note_quad(key: &str) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.quads.insert(key.to_owned()) {
        noted.fresh_quads.push(key.to_owned());
    }
}

/// Whether anything waits for a save.
pub(crate) fn waiting() -> bool {
    NOTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|n| !n.fresh.is_empty() || !n.fresh_shaders.is_empty() || !n.fresh_quads.is_empty())
}

/// The files as the saves of this run know them: the keys of the list's
/// records, the hashes of the stored containers, each file's length up to
/// its last whole record, and the pipelines with a quad mask variant.
struct Disk {
    keys: HashSet<String>,
    whole: u64,
    shaders: HashSet<String>,
    shaders_whole: u64,
    quads: HashSet<String>,
}

static DISK: Mutex<Option<Disk>> = Mutex::new(None);

/// Writes `bodies`, each behind its length, at `whole` of the file at
/// `path` (behind `tag` in a new file); the file's length then.
fn append(path: &Path, whole: u64, tag: &[u8; 8], bodies: &[(String, Vec<u8>)]) -> std::io::Result<u64> {
    let mut out = Vec::new();
    if whole == 0 {
        out.extend_from_slice(tag);
    }
    for (_, body) in bodies {
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
    }
    let mut file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    file.set_len(whole)?;
    file.seek(SeekFrom::End(0))?;
    file.write_all(&out)?;
    file.sync_data()?;
    Ok(whole + out.len() as u64)
}

/// Appends what was put aside and the files lack: the containers first,
/// so that the list names no shader the store has not. How many creations
/// it wrote and how many the list holds then; `None` with no cache folder
/// or nothing put aside. What a failed write leaves unwritten is put aside
/// again.
fn read_disk(dir: &std::path::Path) -> Disk {
    let (records, whole) = parse(&std::fs::read(dir.join(FILE)).unwrap_or_default());
    let (stored, shaders_whole) = parse_shaders(&std::fs::read(dir.join(SHADERS_FILE)).unwrap_or_default());
    Disk {
        keys: records.iter().map(Listed::key).collect(),
        whole,
        shaders: stored.into_keys().collect(),
        shaders_whole,
        quads: quads(),
    }
}

// On the measured catalog, 380 recorded pairs occupied about 58 MiB of
// serialized PSO blobs. Driver residency varies. Bound both base and mask
// counts independently of the size of the checked historical catalog.
const MAX_RESIDENT_QUAD_PAIRS: usize = 768;

#[derive(Default)]
pub(super) struct RecordedQuads {
    pub all: HashSet<String>,
    pub retained: BTreeSet<String>,
}

impl RecordedQuads {
    fn parse(text: &str) -> Result<Self, String> {
        let mut quads = Self::default();
        if !text.is_empty() && !text.ends_with('\n') {
            return Err("truncated Vi pipeline variant catalog".into());
        }
        // Appends record first use. Prefer the most recently discovered pairs.
        for key in text.lines().rev() {
            if key.len() != 32 || !key.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err("invalid key in Vi pipeline variant catalog".into());
            }
            if quads.all.insert(key.to_owned()) && quads.retained.len() < MAX_RESIDENT_QUAD_PAIRS {
                quads.retained.insert(key.to_owned());
            }
        }
        Ok(quads)
    }
}

/// Only the exact recorded recipes and shader containers selected to stay resident.
pub(super) struct PrefetchCatalog {
    recipes: HashMap<String, Listed>,
    containers: HashMap<String, Vec<u8>>,
    pub exact: Scores,
    pub mesh: MeshHints,
    pub quad_bases: BTreeSet<String>,
    pub weathering: BTreeSet<String>,
    pub effects: BTreeSet<String>,
    // Exact witnessed transitions, kept out of DISK until the title records them.
    pub optional_skin: Vec<String>,
}

impl PrefetchCatalog {
    /// Compute PSOs stay resident once made. Load them before gameplay so
    /// cached compute creation cannot queue behind an unrelated mesh build
    /// inside the driver. This does not add them to the learned score list.
    pub(super) fn compute_keys(&self) -> Vec<String> {
        let mut keys: Vec<_> = self.recipes.iter().filter(|(_, recipe)| recipe.is_compute())
            .map(|(key, _)| key.clone()).collect();
        keys.sort_unstable();
        keys
    }

    pub(super) fn pending(&mut self, key: &str) -> Option<super::make::Pending> {
        let record = self.recipes.remove(key)?;
        let shaders = record.shaders.iter().map(|(stage, hash)| {
            self.containers.get(hash).map(|bytes| super::shader(stage, bytes))
        }).collect::<Option<Vec<_>>>()?;
        let pipeline = super::make::Pending::new(shaders, record.graphics());
        if pipeline.key() != key {
            tracing::warn!(key, actual = %pipeline.key(), "Vi learned PSO catalog recipe no longer matches");
            return None;
        }
        Some(pipeline)
    }
}

pub(super) fn mesh_hints(records: &[Listed], scores: &Scores) -> MeshHints {
    let mut hints = if required::has_expensive_seed(scores) {
        required::mesh_siblings(scores, records.iter().filter_map(Listed::mesh_recipe))
    } else {
        MeshHints::default()
    };
    const SRGB_D16_LIMIT: usize = 96;
    let mut seen = HashSet::new();
    hints.srgb_d16 = records.iter().rev().filter_map(Listed::srgb_d16_mesh_key)
        .filter(|key| seen.insert(key.clone())).take(SRGB_D16_LIMIT).collect();
    hints
}

// The title can dispatch this entire material family serially in one
// recording. Keep only the actual recipes, never synthesize combinations.
const MAX_TILED_WEATHERING: usize = 128;

pub(super) fn tiled_weathering_keys(
    records: &[Listed],
    containers: &HashMap<String, Vec<u8>>,
) -> BTreeSet<String> {
    let named = |hash: &str, marker: &[u8]| {
        containers.get(hash).is_some_and(|bytes| bytes.windows(marker.len()).any(|s| s == marker))
    };
    let mut keys = BTreeSet::new();
    for record in records {
        let [("vertex", vs), ("pixel", ps)] = record.shaders.as_slice() else { continue };
        // Most vertex streams have inputs. Reject them before allocating
        // layouts or scanning any shader bytes.
        if record.state.as_ref().is_none_or(|state| state.iter().any(|(kind, data)| {
            *kind == INPUT_LAYOUT && data.get(..4).is_some_and(|count| count != [0; 4])
        })) {
            continue;
        }
        let Some(graphics) = record.graphics() else { continue };
        if graphics.is_tiled_weathering_pass()
            && named(vs, b"VS_TiledWeathering_") && named(ps, b"PS_TiledWeathering_")
        {
            keys.insert(record.key_for(Some(&graphics)));
            if keys.len() == MAX_TILED_WEATHERING {
                break;
            }
        }
    }
    keys
}

/// A serialized driver blob is not a live pipeline. Recreating these
/// effects on first use can pin a borrowed frame heap across two flips.
/// Count distinct, complete recorded PSOs, not shader names or sightings.
/// Separate limits keep a large material family from displacing the others.
// Traffic introduces several paint/livery states in the same submission.
// Separate budgets keep those bursts out of the first frame of a new block.
// Entry can also need static depth and UI text before a learned score
// exists. Reserve small independent budgets, using only complete recordings.
const ENTRY_DEPTH: usize = 9;
const ENTRY_TEXT: usize = 10;
const ENTRY_STUDIO: usize = 11;
const TRAFFIC_LIVERY: usize = 12;
const EFFECT_LIMITS: [usize; 13] = [512, 768, 256, 64, 256, 256, 128, 320, 16, 96, 8, 32, 16];

fn entry_id<'a>(name: &'a str, prefix: &str) -> Option<&'a str> {
    name.strip_prefix(prefix).filter(|id| id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn entry_pair(transform: &str, pixel: &str, first: &str, second: &str) -> bool {
    entry_id(transform, first).is_some_and(|id| pixel.strip_prefix(second) == Some(id))
}

// The studio vertex and pixel stages carry independent IDs. Accept the
// lighting variants as a family, but require complete names and the
// recorded pass state. Never substitute one lighting pipeline for another.
fn studio_lighting(transform: &str, pixel: &str) -> bool {
    if entry_id(transform, "vs_classfied_fullScreen_").is_none() {
        return false;
    }
    let Some(material) = pixel.strip_prefix("PS_STUDIOSHOT_PBR_MATERIAL_") else { return false };
    let Some((variant, id)) = material.rsplit_once("_LIGHTING_") else { return false };
    id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit())
        && variant.split('_').all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
}

// Require all eight explicit stream subobjects. Compare the descriptor
// fields, never padding or shader hashes. Each accepted blend variant keeps
// its own original key; the opposite cull direction is a different pass.
fn recorded_studio_or_livery(state: &[(u32, Vec<u8>)], group: usize) -> bool {
    use std::mem::offset_of;
    use windows::Win32::Graphics::Dxgi::Common::*;

    let vehicle = group == TRAFFIC_LIVERY;
    let starts = |bytes: &[u8], expected: &[i32]| bytes.len() >= expected.len() * 4
        && bytes.chunks_exact(4).zip(expected).all(|(part, n)| part == n.to_le_bytes());
    let words = |kind: D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, expected: &[i32]| {
        state.iter().any(|(k, bytes)| *k == kind.0 as u32 && starts(bytes, expected))
    };
    if state.len() != 8
        || !words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, &[1, 0])
        || !words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, &[-1])
        || !words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, &[D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE.0])
    {
        return false;
    }
    let (rt, dsv, cull, func, pass, masks) = if vehicle {
        let rgba = DXGI_FORMAT_R8G8B8A8_UNORM.0;
        ([DXGI_FORMAT_R8G8B8A8_UNORM_SRGB.0, rgba, rgba, rgba, DXGI_FORMAT_R16G16_FLOAT.0, rgba, 0, 0, 6],
            DXGI_FORMAT_D32_FLOAT_S8X24_UINT, D3D12_CULL_MODE_FRONT, D3D12_COMPARISON_FUNC_GREATER_EQUAL,
            D3D12_STENCIL_OP_REPLACE, 0xffffu16)
    } else {
        ([DXGI_FORMAT_R16G16B16A16_FLOAT.0, DXGI_FORMAT_R32_UINT.0, 0, 0, 0, 0, 0, 0, 2],
            DXGI_FORMAT_D16_UNORM, D3D12_CULL_MODE_NONE, D3D12_COMPARISON_FUNC_EQUAL,
            D3D12_STENCIL_OP_KEEP, 0x00ffu16)
    };
    let get = |kind: D3D12_PIPELINE_STATE_SUBOBJECT_TYPE| {
        state.iter().find(|(k, _)| *k == kind.0 as u32).map(|(_, data)| data.as_slice())
    };
    let Some(depth) = get(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1) else { return false };
    let Some(blend) = get(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND) else { return false };
    let flag = i32::from(vehicle);
    let face = offset_of!(D3D12_DEPTH_STENCIL_DESC1, FrontFace);
    let keep = D3D12_STENCIL_OP_KEEP.0;
    let always = D3D12_COMPARISON_FUNC_ALWAYS.0;
    let mask_at = offset_of!(D3D12_DEPTH_STENCIL_DESC1, StencilReadMask);
    let blend_at = offset_of!(D3D12_BLEND_DESC, RenderTarget);
    let mask = offset_of!(D3D12_RENDER_TARGET_BLEND_DESC, RenderTargetWriteMask);
    words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, &rt)
        && words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, &[dsv.0])
        && words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER,
            &[D3D12_FILL_MODE_SOLID.0, cull.0, 1, 0, 0, 0, 1, 0, 0, 0, 0])
        && words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, &[1, flag, func.0, flag])
        && depth.len() >= size_of::<D3D12_DEPTH_STENCIL_DESC1>()
        && depth[mask_at..mask_at + 2] == masks.to_le_bytes()
        && starts(&depth[face..], &[keep, keep, pass.0, always, keep, keep, pass.0, always, 0])
        && words(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, &[0, flag])
        && blend.len() >= size_of::<D3D12_BLEND_DESC>()
        && blend[blend_at..].chunks_exact(size_of::<D3D12_RENDER_TARGET_BLEND_DESC>()).take(8)
            .enumerate().all(|(i, target)| starts(target, &[0, 0, 2, 1, 1, 2, 1, 1, 4]) && match (vehicle, i) {
                (true, 4) => target[mask] == 3,
                (true, 5) => matches!(target[mask], 0 | 15),
                _ => target[mask] == 15,
            })
}

// Recorded subobjects start at the first field of each D3D12 descriptor.
// Require the observed explicit DESC1 layout. Missing or ambiguous fields
// must not select a recipe just because the default state would match.
fn recorded_entry_layout(record: &Listed, group: usize) -> bool {
    use std::mem::offset_of;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_D16_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN};

    let Some(state) = &record.state else { return false };
    if matches!(group, ENTRY_STUDIO | TRAFFIC_LIVERY) {
        return recorded_studio_or_livery(state, group);
    }
    let field = |kind: D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, offset: usize| {
        let mut objects = state.iter().filter(|(k, _)| *k == kind.0 as u32);
        let (_, data) = objects.next()?;
        if objects.next().is_some() { return None; }
        Some(i32::from_le_bytes(data.get(offset..offset + 4)?.try_into().ok()?))
    };
    let depth = D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1;
    let targets = D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS;
    let count = field(targets, offset_of!(D3D12_RT_FORMAT_ARRAY, NumRenderTargets));
    let dsv = field(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, 0);
    let enabled = field(depth, offset_of!(D3D12_DEPTH_STENCIL_DESC1, DepthEnable));
    let writes = field(depth, offset_of!(D3D12_DEPTH_STENCIL_DESC1, DepthWriteMask));
    if state.iter().any(|(kind, _)| *kind == D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL.0 as u32)
        || field(depth, offset_of!(D3D12_DEPTH_STENCIL_DESC1, StencilEnable)) != Some(0)
        || field(depth, offset_of!(D3D12_DEPTH_STENCIL_DESC1, DepthBoundsTestEnable)) != Some(0)
    {
        return false;
    }
    match group {
        ENTRY_DEPTH => count == Some(0) && dsv == Some(DXGI_FORMAT_D16_UNORM.0)
            && enabled == Some(1) && writes == Some(D3D12_DEPTH_WRITE_MASK_ALL.0)
            && field(depth, offset_of!(D3D12_DEPTH_STENCIL_DESC1, DepthFunc)) == Some(D3D12_COMPARISON_FUNC_LESS_EQUAL.0)
            && field(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, offset_of!(D3D12_RASTERIZER_DESC, CullMode))
                == Some(D3D12_CULL_MODE_BACK.0),
        ENTRY_TEXT => count == Some(1) && dsv == Some(DXGI_FORMAT_UNKNOWN.0)
            && enabled == Some(0) && writes == Some(D3D12_DEPTH_WRITE_MASK_ZERO.0)
            && field(targets, offset_of!(D3D12_RT_FORMAT_ARRAY, RTFormats)) == Some(DXGI_FORMAT_R8G8B8A8_UNORM.0),
        _ => false,
    }
}

fn effect_group(stage: &str, transform: &str, pixel: &str) -> Option<usize> {
    match stage {
        "mesh" if transform.contains("_VS_TransformSkinD_NoDeform_")
            && (pixel.starts_with("PS_VehicleLiveryOffOnlyDeferred_NoDeform_")
                || pixel.starts_with("PS_TexturedDeferredNoDeformation_")) => Some(4),
        "mesh" if transform.contains("_VS_TransformSkinD_")
            && pixel.starts_with("PS_VehicleLiveryOffOnlyDeferred_") => Some(5),
        "mesh" if transform.starts_with("MS_VS_TransformLit_")
            && pixel.starts_with("PS_TexturedDeferred_") => Some(6),
        // Crowd depth and hair casts appear together when characters
        // enter the camera. Keep their recorded state, including bias.
        "mesh" if (transform.starts_with("MSNC_VS_LinearDepthSkin_")
            && pixel.starts_with("PS_LinearDepthOpaque_"))
            || (transform.starts_with("MS_VS_LinearDepthPreSkin_")
                && pixel.starts_with("PS_LinearDepth_")) => Some(7),
        "vertex" if transform.starts_with("VS_HairStrandGeometry_")
            && pixel.starts_with("PS_SmhCascadeShadow_") => Some(8),
        "mesh" if entry_pair(transform, pixel, "MS_VS_LinearDepth_", "PS_LinearDepthOpaque_") => Some(ENTRY_DEPTH),
        "vertex" if entry_pair(transform, pixel, "VBatchText_", "FText_") => Some(ENTRY_TEXT),
        "vertex" if studio_lighting(transform, pixel) => Some(ENTRY_STUDIO),
        "mesh" if entry_pair(transform, pixel, "MS_VS_TransformD_DetailMapsOff_",
            "PS_VehicleLiveryOnDetailMapsOffDeferred_") => Some(TRAFFIC_LIVERY),
        "vertex" if transform.starts_with("ptfx_VS_") && pixel.starts_with("ptfx_PS_") => Some(0),
        "mesh" | "vertex" if pixel.starts_with("PS_AlphaPrepass_") => Some(1),
        "vertex" if transform.starts_with("VS_TiledLighting_") && pixel.starts_with("TL_PS_") => Some(2),
        "vertex" if (transform.starts_with("VS_Blit_") && pixel.starts_with("PS_Blit_"))
            || (transform.starts_with("VS_Bink_") && pixel.starts_with("PS_Bink_"))
            || (transform.starts_with("VS_Fullscreen_") && pixel.starts_with("PS_ResolveDepth_")) => Some(3),
        _ => None,
    }
}

pub(super) fn resident_effect_keys(
    records: &[Listed],
    containers: &HashMap<String, Vec<u8>>,
) -> BTreeSet<String> {
    let mut names = HashMap::new();
    let mut program = |hash: &str| {
        let Some((id, bytes)) = containers.get_key_value(hash) else { return "" };
        *names.entry(id).or_insert_with(|| {
            crate::cullfirst::program_name(bytes).and_then(|name| name.rsplit(':').next()).unwrap_or_default()
        })
    };
    let mut remaining = EFFECT_LIMITS;
    let mut keys = BTreeSet::new();
    for record in records {
        let [(stage, first), ("pixel", second)] = record.shaders.as_slice() else { continue };
        if record.state.is_none() {
            continue;
        }
        let transform = program(first);
        if transform.is_empty() { continue; }
        let Some(group) = effect_group(stage, transform, program(second)) else { continue };
        if remaining[group] == 0 { continue; }
        if matches!(group, ENTRY_DEPTH | ENTRY_TEXT | ENTRY_STUDIO | TRAFFIC_LIVERY)
            && !recorded_entry_layout(record, group)
        {
            continue;
        }
        if keys.insert(record.key()) {
            remaining[group] -= 1;
        }
    }
    keys
}

fn select_warm_recipes(
    records: Vec<Listed>,
    wanted: &Scores,
    mesh: &MeshHints,
    retained_graphics: &BTreeSet<String>,
) -> (HashSet<String>, HashMap<String, Listed>) {
    let mesh_keys: HashSet<_> = mesh.all_keys().map(String::as_str).collect();
    let mut keys = HashSet::with_capacity(records.len());
    let mut recipes = HashMap::new();
    for record in records {
        let key = record.key();
        if record.is_compute() || wanted.contains_key(&key) || mesh_keys.contains(key.as_str())
            || retained_graphics.contains(&key)
        {
            recipes.entry(key.clone()).or_insert(record);
        }
        keys.insert(key);
    }
    (keys, recipes)
}

// Apply the budget after validating keys. Only exact, otherwise unselected
// graphics recipes can use the spare slots. Never expand peer mesh families.
fn select_with_peer(
    records: Vec<Listed>,
    local: &Scores,
    peer: &Scores,
    room: usize,
    mesh: &MeshHints,
    retained: &BTreeSet<String>,
) -> (HashSet<String>, HashMap<String, Listed>, Scores) {
    if room == 0 || peer.is_empty() {
        let (keys, recipes) = select_warm_recipes(records, local, mesh, retained);
        return (keys, recipes, local.clone());
    }
    let mut candidates = peer.clone();
    candidates.extend(local.clone());
    let (keys, mut recipes) = select_warm_recipes(records, &candidates, mesh, retained);
    let mesh_keys: HashSet<_> = mesh.all_keys().map(String::as_str).collect();
    candidates.retain(|key, _| !local.contains_key(key)
        && !mesh_keys.contains(key.as_str()) && !retained.contains(key)
        && recipes.get(key).is_some_and(|record| !record.is_compute()));
    let wanted = required::supplement(local, &candidates, room);
    recipes.retain(|key, _| !candidates.contains_key(key) || wanted.contains_key(key));
    (keys, recipes, wanted)
}

pub(super) fn prime_disk(local: &Scores, peer: &Scores, room: usize) -> Result<PrefetchCatalog, String> {
    let dir = super::blobs::dir().ok_or("no local pipeline store")?;
    let lengths = || -> Result<(u64, u64), String> {
        let len = |file| std::fs::metadata(dir.join(file)).map(|m| m.len()).map_err(|e| e.to_string());
        Ok((len(FILE)?, len(SHADERS_FILE)?))
    };
    let (whole, shaders_whole) = lengths()?;
    let (records, shaders, quads) = checked_catalog()?;
    if lengths()? != (whole, shaders_whole) {
        return Err("pipeline catalogs changed while checking the prepared cache".into());
    }
    let mesh = mesh_hints(&records, local);
    let weathering = tiled_weathering_keys(&records, &shaders);
    let effects = resident_effect_keys(&records, &shaders);
    let retained = quads.retained.union(&weathering).chain(&effects).cloned().collect();
    let hints = skin_hints(&records, &shaders);
    let (keys, mut recipes, wanted) = select_with_peer(records, local, peer, room, &mesh, &retained);
    let mut optional_skin = Vec::new();
    for (key, recipe) in hints {
        if !keys.contains(&key) {
            optional_skin.push(key.clone());
            recipes.insert(key, recipe);
        }
    }
    let needed: HashSet<_> = recipes.values()
        .flat_map(|record| record.shaders.iter().map(|(_, hash)| hash.as_str()))
        .collect();
    let mut containers = HashMap::new();
    let mut shader_keys = HashSet::with_capacity(shaders.len());
    for (key, bytes) in shaders {
        if needed.contains(key.as_str()) {
            containers.insert(key.clone(), bytes);
        }
        shader_keys.insert(key);
    }
    let disk = Disk {
        keys,
        whole,
        shaders: shader_keys,
        shaders_whole,
        quads: quads.all,
    };
    DISK.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(disk);
    Ok(PrefetchCatalog { recipes, containers, exact: wanted, mesh, quad_bases: quads.retained, weathering, effects, optional_skin })
}

pub(crate) fn save() -> Option<std::io::Result<(usize, usize)>> {
    let dir = super::blobs::dir()?;
    // Held over the writes: one save at a time.
    let mut disk = DISK.lock().unwrap_or_else(|e| e.into_inner());
    let (fresh, fresh_shaders, fresh_quads) = {
        let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
        let noted = noted.as_mut()?;
        (
            std::mem::take(&mut noted.fresh),
            std::mem::take(&mut noted.fresh_shaders),
            std::mem::take(&mut noted.fresh_quads),
        )
    };
    if fresh.is_empty() && fresh_shaders.is_empty() && fresh_quads.is_empty() {
        return None;
    }
    let disk = disk.get_or_insert_with(|| read_disk(dir));
    let new_shaders: Vec<_> = fresh_shaders.into_iter().filter(|(hash, _)| !disk.shaders.contains(hash)).collect();
    let new: Vec<_> = fresh.into_iter().filter(|(key, _)| !disk.keys.contains(key)).collect();
    let new_quads: Vec<_> = fresh_quads.into_iter().filter(|key| !disk.quads.contains(key)).collect();
    let put_back = |new_shaders, new, new_quads: Vec<String>| {
        if let Some(noted) = NOTED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            noted.fresh_shaders.extend::<Vec<_>>(new_shaders);
            noted.fresh.extend::<Vec<_>>(new);
            noted.fresh_quads.extend(new_quads);
        }
    };
    if !new_shaders.is_empty() {
        match append(&dir.join(SHADERS_FILE), disk.shaders_whole, SHADERS_TAG, &new_shaders) {
            Ok(whole) => {
                disk.shaders_whole = whole;
                disk.shaders.extend(new_shaders.into_iter().map(|(hash, _)| hash));
            }
            Err(e) => {
                put_back(new_shaders, new, new_quads);
                return Some(Err(e));
            }
        }
    }
    if !new.is_empty() {
        match append(&dir.join(FILE), disk.whole, TAG, &new) {
            Ok(whole) => disk.whole = whole,
            Err(e) => {
                put_back(Vec::new(), new, new_quads);
                return Some(Err(e));
            }
        }
    }
    let count = new.len();
    disk.keys.extend(new.into_iter().map(|(key, _)| key));
    if !new_quads.is_empty() {
        let written = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(QUADS_FILE)).and_then(|mut file| {
            file.write_all(new_quads.iter().map(|key| format!("{key}\n")).collect::<String>().as_bytes())?;
            if crate::startup::active() {
                file.sync_data()?;
            }
            Ok(())
        });
        match written {
            Ok(()) => disk.quads.extend(new_quads),
            Err(e) => {
                put_back(Vec::new(), Vec::new(), new_quads);
                return Some(Err(e));
            }
        }
    }
    Some(Ok((count, disk.keys.len())))
}

/// The stored containers of a file's bytes by their hash as logged, and
/// the length up to the last whole one. Parallelizes blake3 hashing across
/// up to 8 threads for large shader stores (`larpcity/larp#4038`).
fn parse_shaders(bytes: &[u8]) -> (HashMap<String, Vec<u8>>, u64) {
    if !bytes.starts_with(SHADERS_TAG) {
        return (HashMap::new(), 0);
    }
    let mut at = Reader(&bytes[SHADERS_TAG.len()..]);
    let mut whole = SHADERS_TAG.len();
    let mut slices: Vec<&[u8]> = Vec::new();
    while let Some(container) = at.u32().and_then(|len| at.bytes(len as usize)) {
        whole += 4 + container.len();
        slices.push(container);
    }
    if slices.is_empty() {
        return (HashMap::new(), whole as u64);
    }
    let max_threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let threads = max_threads.min(slices.len() / 64).max(1);
    let mut stored = HashMap::with_capacity(slices.len());
    if threads <= 1 || bytes.len() < 256 * 1024 {
        for container in slices {
            stored.insert(blake3::hash(container).to_hex()[..16].to_owned(), container.to_vec());
        }
        return (stored, whole as u64);
    }
    let chunk_size = (slices.len() / (threads * 4)).clamp(16, 256);
    let chunks: Vec<&[&[u8]]> = slices.chunks(chunk_size).collect();
    let next_chunk = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<Mutex<Option<Vec<String>>>> = (0..chunks.len()).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let idx = next_chunk.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&chunk) = chunks.get(idx) else { break };
                let mut hashes = Vec::with_capacity(chunk.len());
                for &container in chunk {
                    hashes.push(blake3::hash(container).to_hex()[..16].to_owned());
                }
                *results[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(hashes);
            });
        }
    });
    for (chunk, slot) in chunks.into_iter().zip(results) {
        let hashes = slot.into_inner().unwrap_or_else(|e| e.into_inner()).expect("all chunks hashed");
        for (&container, hash) in chunk.iter().zip(hashes) {
            stored.insert(hash, container.to_vec());
        }
    }
    (stored, whole as u64)
}

/// The container of every shader a listed creation names, by its hash as
/// logged; empty with no cache folder or no file.
pub(crate) fn containers() -> HashMap<String, Vec<u8>> {
    let Some(dir) = super::blobs::dir() else { return HashMap::new() };
    parse_shaders(&std::fs::read(dir.join(SHADERS_FILE)).unwrap_or_default()).0
}

/// The keys of the pipelines a draw of some run asked a quad mask variant
/// of.
pub(crate) fn quads() -> HashSet<String> {
    let Some(dir) = super::blobs::dir() else { return HashSet::new() };
    let listed = std::fs::read_to_string(dir.join(QUADS_FILE)).unwrap_or_default();
    listed.lines().filter(|l| !l.is_empty()).map(str::to_owned).collect()
}

/// One creation read back from the file.
pub(crate) struct Listed {
    /// Stage and container hash, as `Shader` has them.
    pub(crate) shaders: Vec<(&'static str, String)>,
    /// A stream's subobjects, type and data; `None` if it was no stream.
    state: Option<Vec<(u32, Vec<u8>)>>,
}

impl Listed {
    // Match Pending::computes for both a stream and an ordinary descriptor.
    fn is_compute(&self) -> bool {
        matches!(self.shaders.as_slice(), [("compute", _)])
    }

    fn mesh_stages(&self) -> Option<(&str, Option<&str>)> {
        self.state.as_ref()?;
        let mut mesh = None;
        let mut pixel = None;
        for (stage, hash) in &self.shaders {
            match *stage {
                "mesh" if mesh.is_none() => mesh = Some(hash.as_str()),
                "pixel" if pixel.is_none() => pixel = Some(hash.as_str()),
                _ => return None,
            }
        }
        Some((mesh?, pixel))
    }

    fn mesh_recipe(&self) -> Option<MeshRecipe<'_>> {
        let (mesh, pixel) = self.mesh_stages()?;
        Some(MeshRecipe { key: self.key(), mesh, pixel })
    }

    fn srgb_d16_mesh_key(&self) -> Option<String> {
        self.mesh_stages()?.1?;
        let graphics = self.graphics()?;
        graphics.is_srgb_d16_depth_pass().then(|| self.key_for(Some(&graphics)))
    }

    /// The graphics state the title's call made of these subobjects.
    pub(crate) fn graphics(&self) -> Option<Box<GraphicsState>> {
        let mut graphics = Box::new(GraphicsState::default());
        for (kind, data) in self.state.as_ref()? {
            if *kind == INPUT_LAYOUT {
                let Some((names, elements)) = input_layout(data) else { continue };
                let layout =
                    D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: elements.as_ptr(), NumElements: elements.len() as u32 };
                let mut subobject = [0u64; 3];
                subobject[0] = u64::from(*kind);
                // SAFETY: the layout fits at +8 of the 24 bytes; the state
                // copies the elements and their names (`names` and
                // `elements` live until after the call).
                unsafe {
                    subobject.as_mut_ptr().cast::<u8>().add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().write_unaligned(layout);
                    graphics.read(*kind, subobject.as_ptr().cast());
                }
                drop(names);
            } else {
                // The type, then the data as the title had it at +4; the
                // room of the largest subobject, so a short record reads
                // zeros.
                let mut subobject = [0u8; 4 + 336];
                subobject[..4].copy_from_slice(&kind.to_le_bytes());
                let len = data.len().min(336);
                subobject[4..4 + len].copy_from_slice(&data[..len]);
                // SAFETY: a whole subobject of any type the state reads.
                unsafe { graphics.read(*kind, subobject.as_ptr()) };
            }
        }
        Some(graphics)
    }

    /// The key the title pipeline has across runs (`make::key_of`).
    pub(crate) fn key(&self) -> String {
        self.key_for(self.graphics().as_deref())
    }

    fn key_for(&self, graphics: Option<&GraphicsState>) -> String {
        super::make::key_of(self.shaders.iter().map(|(stage, hash)| (*stage, hash.as_str())), graphics)
    }
}

const MAX_SRGB_D16_PREDICTIONS: usize = 4096;
const MIN_ATTACHMENT_WITNESSES: usize = 2;

struct AttachmentRecipe<'a> {
    record: &'a Listed,
    pair: (&'a str, &'a str),
    graphics: Box<GraphicsState>,
    shared_state: String,
    attachments: AttachmentProfile,
}

#[derive(Default)]
struct PairAttachments<'view, 'catalog> {
    six: HashSet<AttachmentProfile>,
    srgb_d16: HashMap<AttachmentProfile, &'view AttachmentRecipe<'catalog>>,
}

struct PredictedPass<'a> {
    source: &'a Listed,
    target: &'a Listed,
    key: String,
}

/// Candidate PSOs for optional full startup preparation. Callers must pass the
/// checked title catalog and must keep these outside the observed recipe list.
// The driver can serialize even a cached PSO behind a cold mask compile.
// Predict only compact families of matching shader programs for which most
// exact base states have actually faded. Never mark a prediction as observed.
fn predict_masks<'a>(
    records: &'a [Listed], containers: &HashMap<String, Vec<u8>>, observed: &HashSet<String>,
) -> Vec<&'a Listed> {
    if observed.len() < 3 {
        return Vec::new();
    }
    let mut names = HashMap::new();
    let mut program = |hash: &str| {
        let (id, bytes) = containers.get_key_value(hash)?;
        *names.entry(id).or_insert_with(|| crate::cullfirst::program_name(bytes)
            .and_then(|s| s.rsplit(':').next()).filter(|s| !s.is_empty()))
    };
    let mut groups = std::collections::BTreeMap::<_, std::collections::BTreeMap<String, &Listed>>::new();
    for record in records {
        let [("mesh", mesh), ("pixel", pixel)] = record.shaders.as_slice() else { continue };
        if record.state.is_none() { continue; }
        let (Some(m), Some(p)) = (program(mesh), program(pixel)) else { continue };
        if !p.starts_with("PS_") { continue; }
        groups.entry((m, p)).or_default().insert(record.key(), record);
    }
    let mut out = Vec::new();
    for group in groups.into_values() {
        let seen = group.keys().filter(|key| observed.contains(*key)).count();
        if group.len() > 16 || seen < 3 || seen * 2 < group.len() {
            continue;
        }
        for (key, recipe) in group {
            if !observed.contains(&key) {
                out.push(recipe);
                if out.len() == 32 { return out; }
            }
        }
    }
    out
}

pub(super) fn predict_fades(
    records: &[Listed], containers: &HashMap<String, Vec<u8>>, observed: &HashSet<String>,
) -> Vec<super::make::Pending> {
    predict_masks(records, containers, observed).into_iter().filter_map(|record| {
        let shaders = record.shaders.iter().map(|(stage, hash)| {
            containers.get(hash).map(|container| super::shader(stage, container))
        }).collect::<Option<Vec<_>>>()?;
        if super::replacement_without_quad(&shaders) { return None; }
        let base = super::make::Pending::new(shaders, Some(record.graphics()?));
        Some(super::make::Pending::quad_of(&std::sync::Arc::new(base)))
    }).collect()
}

// A cache hit for these character variants can serialize behind another
// skin shader inside the driver. Build a small number of native objects
// at startup. Never widen the attachment predictor or promote a prediction
// to the persistent record of observed creations.
const MAX_RESIDENT_SKIN: usize = 48;

fn skin_pair(mesh: &str, pixel: &str) -> bool {
    entry_pair(mesh, pixel, "MSNC_VS_PedTransformSkinD_", "PS_DeferredPedTexturedNC_")
        || entry_pair(mesh, pixel, "MSNC_VS_PedTransformSkinD_Packed_", "PS_DeferredPedTexturedNC_Packed_")
}

fn skin_pass(record: &Listed, containers: &HashMap<String, Vec<u8>>) -> bool {
    let Some((mesh, Some(pixel))) = record.mesh_stages() else { return false };
    let name = |hash: &str| containers.get(hash)
        .and_then(|code| crate::cullfirst::program_name(code)).and_then(|s| s.rsplit(':').next());
    matches!((name(mesh), name(pixel)), (Some(m), Some(p)) if skin_pair(m, p))
}

fn skin_hints(records: &[Listed], containers: &HashMap<String, Vec<u8>>) -> Vec<(String, Listed)> {
    predict_srgb_d16_records(records, MAX_SRGB_D16_PREDICTIONS).into_iter()
        .filter(|candidate| skin_pass(candidate.source, containers))
        .take(MAX_RESIDENT_SKIN)
        .map(|candidate| (candidate.key, Listed {
            shaders: candidate.source.shaders.clone(), state: candidate.target.state.clone(),
        })).collect()
}

pub(super) fn predict_srgb_d16(records: &[Listed], containers: &HashMap<String, Vec<u8>>) -> Vec<(super::make::Pending, bool)> {
    let candidates = predict_srgb_d16_records(records, MAX_SRGB_D16_PREDICTIONS);
    let mut remaining = MAX_RESIDENT_SKIN;
    candidates.into_iter().filter_map(|candidate| {
        let shaders = candidate.source.shaders.iter().map(|(stage, hash)| {
            containers.get(hash).map(|container| super::shader(stage, container))
        }).collect::<Option<Vec<_>>>()?;
        let pipeline = super::make::Pending::new(shaders, Some(candidate.target.graphics()?));
        if pipeline.key() != candidate.key { return None; }
        let keep = remaining > 0 && skin_pass(candidate.source, containers);
        if keep { remaining -= 1; }
        Some((pipeline, keep))
    }).collect()
}

fn predict_srgb_d16_records(records: &[Listed], limit: usize) -> Vec<PredictedPass<'_>> {
    let recipes: Vec<_> = records.iter().filter_map(|record| {
        let (mesh, pixel) = record.mesh_stages()?;
        let pair = (mesh, pixel?);
        let graphics = record.graphics()?;
        if graphics.targets.NumRenderTargets != 6 && !graphics.is_srgb_d16_depth_pass() {
            return None;
        }
        let (shared_state, attachments) = graphics.attachment_profile();
        Some(AttachmentRecipe { record, pair, graphics, shared_state, attachments })
    }).collect();

    // Each distinct mesh/pixel pair is at most one witness per transition.
    let mut by_pair = HashMap::<_, PairAttachments<'_, '_>>::new();
    let mut existing = HashSet::new();
    for recipe in &recipes {
        let group = by_pair.entry((recipe.shared_state.as_str(), recipe.pair)).or_default();
        if recipe.attachments.colors == 6 {
            group.six.insert(recipe.attachments);
        } else {
            existing.insert(recipe.record.key_for(Some(&recipe.graphics)));
            group.srgb_d16.insert(recipe.attachments, recipe);
        }
    }
    let mut witnesses = HashMap::<_, (usize, _)>::new();
    for ((state, _), group) in by_pair {
        for from in group.six {
            for (&to, &record) in &group.srgb_d16 {
                witnesses.entry((state, from, to)).or_insert((0, record)).0 += 1;
            }
        }
    }
    let mut transitions = HashMap::<_, Vec<_>>::new();
    for ((state, from, to), (count, record)) in witnesses {
        if count >= MIN_ATTACHMENT_WITNESSES {
            transitions.entry((state, from)).or_default().push((count, to, record));
        }
    }
    for targets in transitions.values_mut() {
        targets.sort_unstable_by_key(|&(count, to, _)| (Reverse(count), to));
    }

    // Recent recorded source recipes take priority. For a known transition,
    // copy its entire recorded target state and keep the source's stage order.
    let mut predictions = Vec::new();
    for recipe in recipes.iter().rev().filter(|recipe| recipe.attachments.colors == 6) {
        let Some(targets) = transitions.get(&(recipe.shared_state.as_str(), recipe.attachments)) else { continue };
        for &(_, _, target) in targets {
            if predictions.len() == limit {
                return predictions;
            }
            let key = recipe.record.key_for(Some(&target.graphics));
            if existing.insert(key.clone()) {
                predictions.push(PredictedPass { source: recipe.record, target: target.record, key });
            }
        }
    }
    predictions
}

/// An input layout's names and elements from a record's data.
fn input_layout(data: &[u8]) -> Option<(Vec<CString>, Vec<D3D12_INPUT_ELEMENT_DESC>)> {
    let mut at = Reader(data);
    let count = at.u32()?;
    let mut names = Vec::new();
    let mut fields = Vec::new();
    for _ in 0..count {
        let len = at.u32()? as usize;
        names.push(CString::new(at.bytes(len)?).ok()?);
        fields.push([at.u32()?, at.u32()?, at.u32()?, at.u32()?, at.u32()?, at.u32()?]);
    }
    let elements = names
        .iter()
        .zip(fields)
        .map(|(name, f)| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(name.as_ptr().cast()),
            SemanticIndex: f[0],
            Format: DXGI_FORMAT(f[1] as i32),
            InputSlot: f[2],
            AlignedByteOffset: f[3],
            InputSlotClass: D3D12_INPUT_CLASSIFICATION(f[4] as i32),
            InstanceDataStepRate: f[5],
        })
        .collect();
    Some((names, elements))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.bytes(4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.bytes(8).and_then(|b| b.try_into().ok()).map(u64::from_le_bytes)
    }
}

/// One record's body.
fn listed(body: &[u8]) -> Option<Listed> {
    let mut at = Reader(body);
    let mut shaders = Vec::new();
    for _ in 0..at.u8()? {
        let stage = *STAGES.get(usize::from(at.u8()?))?;
        shaders.push((stage, format!("{:016x}", at.u64()?)));
    }
    let state = match at.u8()? {
        0 => None,
        _ => {
            let mut state = Vec::new();
            while !at.0.is_empty() {
                let kind = at.u32()?;
                let len = at.u32()? as usize;
                state.push((kind, at.bytes(len)?.to_vec()));
            }
            Some(state)
        }
    };
    Some(Listed { shaders, state })
}

/// The records of a file's bytes, and the length up to the last whole one
/// (0 for a file of another tag, or none).
fn parse(bytes: &[u8]) -> (Vec<Listed>, u64) {
    let mut records = Vec::new();
    if !bytes.starts_with(TAG) {
        return (records, 0);
    }
    let mut at = Reader(&bytes[TAG.len()..]);
    let mut whole = TAG.len();
    while let Some(record) = at.u32().and_then(|len| Some((len, at.bytes(len as usize)?))).and_then(|(len, body)| {
        listed(body).map(|l| (len, l))
    }) {
        whole += 4 + record.0 as usize;
        records.push(record.1);
    }
    (records, whole as u64)
}

/// Every creation the file holds; empty with no cache
/// folder or no file.
pub(super) fn checked_catalog() -> Result<(Vec<Listed>, HashMap<String, Vec<u8>>, RecordedQuads), String> {
    let dir = super::blobs::dir().ok_or("no Vi pipeline cache directory")?;
    let read = |file| match std::fs::read(dir.join(file)) {
        Ok(data) => Ok(Some(data)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("{file}: {error}")),
    };
    let recorded = read(FILE)?;
    let shaders = read(SHADERS_FILE)?;
    let variant_bytes = read(QUADS_FILE)?;
    match (recorded, shaders, variant_bytes) {
        (None, None, None) => Ok((Vec::new(), HashMap::new(), RecordedQuads::default())),
        (Some(recorded), Some(shaders), variants) => {
            let (records, records_end) = parse(&recorded);
            let (containers, containers_end) = parse_shaders(&shaders);
            if records.is_empty() || containers.is_empty()
                || records_end != recorded.len() as u64 || containers_end != shaders.len() as u64
            {
                return Err("truncated, empty or incompatible Vi pipeline catalog".into());
            }
            if records.iter().any(|record| record.shaders.is_empty()
                || record.shaders.iter().any(|(_, hash)| !containers.contains_key(hash)))
            {
                return Err("recorded Vi PSO has missing shader containers".into());
            }
            let variants = variants.as_deref().unwrap_or_default();
            let quads = RecordedQuads::parse(std::str::from_utf8(variants).map_err(|error| error.to_string())?)?;
            Ok((records, containers, quads))
        }
        _ => Err("incomplete Vi pipeline catalog".into()),
    }
}

pub(crate) fn list() -> Vec<Listed> {
    let Some(dir) = super::blobs::dir() else { return Vec::new() };
    parse(&std::fs::read(dir.join(FILE)).unwrap_or_default()).0
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_D16_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB};

    #[test]
    fn only_a_single_compute_stage_is_a_resident_compute_recipe() {
        let stage = |name: &'static str| (name, "0000000000000001".to_owned());
        let mut record = Listed { shaders: vec![stage("compute")], state: None };
        assert!(record.is_compute());
        record.state = Some(Vec::new());
        assert!(record.is_compute());
        record.shaders.push(stage("pixel"));
        assert!(!record.is_compute());
        record.shaders.remove(0);
        assert!(!record.is_compute());
        record.shaders.clear();
        assert!(!record.is_compute());
    }

    #[test]
    fn only_a_valid_nonresident_peer_recipe_may_consume_the_last_hint_slot() {
        let compute = Listed { shaders: vec![("compute", format!("{:016x}", 4))], state: None };
        let key = |n| mesh_pass(n, false).key();
        let scores = Scores::from([(key(1), 8)]);
        let peer = Scores::from([(key(1), 999), (key(2), 801), (key(3), 702), (compute.key(), 603),
            (key(5), 504), (key(6), 405), (key(7), 306)]);
        let mesh = MeshHints { srgb_d16: vec![key(2)], ..Default::default() };
        let retained = BTreeSet::from([key(3)]);
        let mut records: Vec<_> = [1, 2, 3, 6, 7].into_iter().map(|n| mesh_pass(n, false)).collect();
        records.push(compute);
        let (all, selected, exact) = select_with_peer(records, &scores, &peer, 1, &mesh, &retained);
        assert_eq!(exact, Scores::from([(key(1), 8), (key(6), 405)]));
        assert_eq!(selected.len(), 5);
        assert_eq!(all.len(), 6);
        assert!(!selected.contains_key(&key(7)) && !all.contains(&key(5)));
    }

    #[test]
    fn no_room_preserves_local_selection_and_never_promotes_peer_families() {
        let own = mesh_pass(1, false).key();
        let sibling = mesh_pass(2, false).key();
        let scores = Scores::from([(own.clone(), 42)]);
        let peer = Scores::from([(sibling.clone(), 24_000)]);
        let records = vec![mesh_pass(1, false), mesh_pass(2, false)];
        let (_, selected, exact) = select_with_peer(records, &scores, &peer, 0,
            &MeshHints::default(), &BTreeSet::new());
        assert_eq!(exact, scores);
        assert!(selected.contains_key(&own) && !selected.contains_key(&sibling));
    }

    #[test]
    fn warm_selection_keeps_unseen_compute_once_without_expanding_graphics() {
        let compute = |id: u64| Listed { shaders: vec![("compute", format!("{id:016x}"))], state: None };
        let learned = mesh_pass(1, false).key();
        let hinted = mesh_pass(2, false).key();
        let other = mesh_pass(3, false).key();
        let scores = Scores::from([(learned.clone(), 42), (compute(4).key(), 9)]);
        let mesh = MeshHints { keys: vec![hinted.clone()], ..Default::default() };
        let records = vec![compute(4), compute(5), compute(5), mesh_pass(1, false),
            mesh_pass(2, false), mesh_pass(3, false)];
        let quad_bases = BTreeSet::new();
        let (keys, recipes) = select_warm_recipes(records, &scores, &mesh, &quad_bases);
        assert_eq!(keys.len(), 5);
        assert!(keys.contains(&other) && !recipes.contains_key(&other));
        assert_eq!(recipes.len(), 4);
        assert!(recipes.contains_key(&learned) && recipes.contains_key(&hinted));
        let catalog = PrefetchCatalog {
            recipes, containers: HashMap::new(), exact: scores, mesh, quad_bases, weathering: BTreeSet::new(), effects: BTreeSet::new(), optional_skin: Vec::new(),
        };
        let mut expected = [compute(4).key(), compute(5).key()];
        expected.sort_unstable();
        assert_eq!(catalog.compute_keys(), expected);
    }

    #[test]
    fn retained_masks_use_only_recent_distinct_records_and_keep_validation_strict() {
        let mut text: String = (0..=MAX_RESIDENT_QUAD_PAIRS).map(|i| format!("{i:032x}\n")).collect();
        text.push_str(&format!("{:032x}\n", 1));
        let quads = RecordedQuads::parse(&text).unwrap();
        assert_eq!(quads.all.len(), MAX_RESIDENT_QUAD_PAIRS + 1);
        assert_eq!(quads.retained.len(), MAX_RESIDENT_QUAD_PAIRS);
        assert!(!quads.retained.contains(&format!("{:032x}", 0)));
        assert!(quads.retained.contains(&format!("{:032x}", 1)));
        assert!(RecordedQuads::parse(&format!("bad\n{text}")).is_err());
        assert!(RecordedQuads::parse(text.trim_end()).is_err());
    }

    #[test]
    fn warm_masks_select_only_the_recorded_base_even_when_another_hint_matches() {
        let key = mesh_pass(1, false).key();
        let other = mesh_pass(2, false).key();
        let records = || vec![mesh_pass(1, false), mesh_pass(2, false)];
        let bases = BTreeSet::from([key.clone()]);
        for scores in [Scores::new(), Scores::from([(key.clone(), 42)])] {
            let (all, selected) = select_warm_recipes(records(), &scores, &MeshHints::default(), &bases);
            assert_eq!(all.len(), 2);
            assert_eq!(selected.len(), 1);
            assert!(selected.contains_key(&key) && !selected.contains_key(&other));
        }
    }

    #[test]
    fn first_use_effects_keep_exact_states_without_learned_scores_or_quad_hints() {
        let shaders = HashMap::from([
            ("0000000000000001".into(), b"fx:ptfx_VS_12_Wrapped".to_vec()),
            ("ffffffffffffffff".into(), b"fx:ptfx_PS_nolocallights_12_Wrapped".to_vec()),
            ("0000000000000002".into(), b"fx:VS_Unrelated_12_Wrapped".to_vec()),
        ]);
        let a = weathering_pass(1, false);
        let b = weathering_pass(1, true);
        let expected = BTreeSet::from([a.key(), b.key()]);
        let mut wrong = weathering_pass(1, false);
        wrong.shaders[0].0 = "mesh";
        let records = vec![a, b, wrong, weathering_pass(2, false), weathering_pass(3, false)];
        let retained = resident_effect_keys(&records, &shaders);
        assert_eq!(retained, expected);
        let (_, recipes) = select_warm_recipes(records, &Scores::new(), &MeshHints::default(), &retained);
        assert_eq!(recipes.into_keys().collect::<BTreeSet<_>>(), expected);
    }

    #[test]
    fn traffic_variants_cover_mesh_permutations_without_mixing_other_passes() {
        for transform in ["MS_VS_TransformSkinD_NoDeform_A", "MSR_VS_TransformSkinD_NoDeform_B"] {
            for pixel in ["PS_VehicleLiveryOffOnlyDeferred_NoDeform_A", "PS_TexturedDeferredNoDeformation_B"] {
                assert_eq!(effect_group("mesh", transform, pixel), Some(4));
                assert_eq!(effect_group("vertex", transform, pixel), None);
            }
            assert_eq!(effect_group("mesh", transform, "PS_DeferredTextured_D"), None);
        }
        assert_eq!(effect_group("mesh", "MS_VS_TransformSkinD_A", "PS_VehicleLiveryOffOnlyDeferred_A"), Some(5));
    }

    #[test]
    fn effect_limits_are_independent_and_only_count_unique_keys() {
        let mut records = vec![weathering_pass(0, false)];
        let mut shaders = HashMap::from([("ffffffffffffffff".into(), b"PS_Blit_1_Wrapped".to_vec())]);
        for id in 0..=EFFECT_LIMITS[3] as u64 {
            shaders.insert(format!("{id:016x}"), b"VS_Blit_1_Wrapped".to_vec());
            records.push(weathering_pass(id, false));
        }
        let mut alpha = mesh_pass(1234, false);
        alpha.shaders[1].1 = "abcd123400000001".into();
        shaders.insert(alpha.shaders[0].1.clone(), b"MS_VS_TransformSkin_A_Wrapped".to_vec());
        shaders.insert(alpha.shaders[1].1.clone(), b"PS_AlphaPrepass_A_Wrapped".to_vec());
        let alpha_key = alpha.key();
        records.push(alpha);
        let keys = resident_effect_keys(&records, &shaders);
        assert_eq!(keys.len(), EFFECT_LIMITS[3] + 1);
        assert!(keys.contains(&alpha_key));
        assert!(keys.contains(&records[EFFECT_LIMITS[3]].key()));
        assert!(!keys.contains(&records[EFFECT_LIMITS[3] + 1].key()));
        assert_eq!(effect_group("vertex", "VS_TiledLighting_A", "TL_PS_PBR_A"), Some(2));
        assert_eq!(effect_group("vertex", "VS_TiledLighting_A", "other"), None);
    }

    fn entry_pass(id: u64, text: bool) -> Listed {
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_UNKNOWN};
        let mut depth = vec![0; size_of::<D3D12_DEPTH_STENCIL_DESC1>()];
        let mut raster = vec![0; size_of::<D3D12_RASTERIZER_DESC>()];
        let mut targets = vec![0; size_of::<D3D12_RT_FORMAT_ARRAY>()];
        let (stage, pixel, format) = if text {
            targets[..4].copy_from_slice(&DXGI_FORMAT_R8G8B8A8_UNORM.0.to_le_bytes());
            targets[32..36].copy_from_slice(&1u32.to_le_bytes());
            ("vertex", "ffffffffffffffff", DXGI_FORMAT_UNKNOWN)
        } else {
            raster[4..8].copy_from_slice(&D3D12_CULL_MODE_BACK.0.to_le_bytes());
            depth[..4].copy_from_slice(&1u32.to_le_bytes());
            depth[4..8].copy_from_slice(&D3D12_DEPTH_WRITE_MASK_ALL.0.to_le_bytes());
            depth[8..12].copy_from_slice(&D3D12_COMPARISON_FUNC_LESS_EQUAL.0.to_le_bytes());
            ("mesh", "eeeeeeeeeeeeeeee", DXGI_FORMAT_D16_UNORM)
        };
        Listed {
            shaders: vec![(stage, format!("{id:016x}")), ("pixel", pixel.into())],
            state: Some(vec![(10, raster), (21, depth), (15, targets), (16, format.0.to_le_bytes().to_vec())]),
        }
    }

    #[test]
    fn entry_effects_require_the_recorded_pair_and_explicit_attachment_state() {
        let shaders = HashMap::from([
            ("0000000000000001".into(), b"scene:MS_VS_LinearDepth_1234abcd_Wrapped".to_vec()),
            ("0000000000000002".into(), b"ui:VBatchText_01020304_Wrapped".to_vec()),
            ("0000000000000003".into(), b"scene:MS_VS_LinearDepth_1234abce_Wrapped".to_vec()),
            ("eeeeeeeeeeeeeeee".into(), b"scene:PS_LinearDepthOpaque_1234abcd_Wrapped".to_vec()),
            ("ffffffffffffffff".into(), b"ui:FText_01020304_Wrapped".to_vec()),
        ]);
        let mut wrong = entry_pass(1, false);
        wrong.shaders[0].0 = "vertex";
        let mut invalid = vec![entry_pass(3, false), wrong];
        for (text, kind, offset, value) in [
            (false, 16, 0, windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_D32_FLOAT.0),
            (false, 15, 32, 1),
            (false, 21, 4, 0), // read-only
            (false, 21, 8, D3D12_COMPARISON_FUNC_LESS.0),
            (false, 10, 4, D3D12_CULL_MODE_NONE.0),
            (true, 15, 0, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB.0),
            (true, 16, 0, DXGI_FORMAT_D16_UNORM.0),
            (true, 21, 12, 1), // stencil
        ] {
            let mut record = entry_pass(if text { 2 } else { 1 }, text);
            let (_, bytes) = record.state.as_mut().unwrap().iter_mut().find(|(k, _)| *k == kind).unwrap();
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            invalid.push(record);
        }
        let mut missing = entry_pass(2, true);
        missing.state.as_mut().unwrap().pop();
        invalid.push(missing);
        let mut truncated = entry_pass(1, false);
        truncated.state.as_mut().unwrap()[1].1.truncate(16);
        invalid.push(truncated);
        assert!(resident_effect_keys(&invalid, &shaders).is_empty());
        let valid = [entry_pass(1, false), entry_pass(2, true)];
        assert_eq!(resident_effect_keys(&valid, &shaders), BTreeSet::from([valid[0].key(), valid[1].key()]));
    }

    #[test]
    fn entry_effects_cap_unique_recorded_keys_without_spending_peer_slots() {
        let mut shaders = HashMap::from([
            ("eeeeeeeeeeeeeeee".into(), b"PS_LinearDepthOpaque_000000aa_Wrapped".to_vec()),
            ("ffffffffffffffff".into(), b"FText_000000bb_Wrapped".to_vec()),
        ]);
        let mut records = Vec::new();
        let mut expected = BTreeSet::new();
        for (text, group, base, name) in [
            (false, ENTRY_DEPTH, 0, "MS_VS_LinearDepth_000000aa_Wrapped"),
            (true, ENTRY_TEXT, 1000, "VBatchText_000000bb_Wrapped"),
        ] {
            records.push(entry_pass(base, text)); // duplicate must consume one slot
            for i in 0..=EFFECT_LIMITS[group] {
                let id = base + i as u64;
                shaders.insert(format!("{id:016x}"), name.as_bytes().to_vec());
                let record = entry_pass(id, text);
                if i < EFFECT_LIMITS[group] { expected.insert(record.key()); }
                records.push(record);
            }
        }
        let retained = resident_effect_keys(&records, &shaders);
        assert_eq!(retained, expected);
        let extra = mesh_pass(2000, true);
        let peer_key = extra.key();
        records.push(extra);
        let peer = Scores::from([(records[0].key(), 90), (peer_key.clone(), 42)]);
        let (_, selected, exact) = select_with_peer(records, &Scores::new(), &peer, 1, &MeshHints::default(), &retained);
        assert_eq!(exact, Scores::from([(peer_key.clone(), 42)]));
        expected.insert(peer_key);
        assert_eq!(selected.into_keys().collect::<BTreeSet<_>>(), expected);
    }

    fn studio_or_livery_pass(id: u64, vehicle: bool) -> Listed {
        let bytes = |words: &[i32]| words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>();
        let mut blend = bytes(&[0, i32::from(vehicle)]);
        for i in 0..8 {
            let mask = if vehicle && i == 4 { 3 } else { 15 };
            blend.extend(bytes(&[0, 0, 2, 1, 1, 2, 1, 1, 4, mask]));
        }
        let (stage, ps, cull, depth, rt, dsv) = if vehicle {
            ("mesh", "cccccccccccccccc", 2, [1, 1, 7, 1, 65535, 1, 1, 3, 8, 1, 1, 3, 8, 0],
                [29, 28, 28, 28, 34, 28, 0, 0, 6], 20)
        } else {
            ("vertex", "dddddddddddddddd", 1, [1, 0, 3, 0, 255, 1, 1, 1, 8, 1, 1, 1, 8, 0],
                [10, 42, 0, 0, 0, 0, 0, 0, 2], 55)
        };
        Listed {
            shaders: vec![(stage, format!("{id:016x}")), ("pixel", ps.into())],
            state: Some(vec![(8, blend), (9, bytes(&[-1])), (10, bytes(&[3, cull, 1, 0, 0, 0, 1, 0, 0, 0, 0])),
                (21, bytes(&depth)), (17, bytes(&[1, 0])), (14, bytes(&[3])), (15, bytes(&rt)), (16, bytes(&[dsv]))]),
        }
    }

    #[test]
    fn studio_and_livery_keep_separate_caps_and_reject_other_passes() {
        let mut shaders = HashMap::from([
            ("dddddddddddddddd".into(), b"PS_STUDIOSHOT_PBR_MATERIAL_EMISSIVE_LIGHTING_00000011_Wrapped".to_vec()),
            ("cccccccccccccccc".into(), b"PS_VehicleLiveryOnDetailMapsOffDeferred_00000022_Wrapped".to_vec()),
        ]);
        let mut records = Vec::new();
        let mut expected = BTreeSet::new();
        for (vehicle, group, id, vs) in [
            (false, ENTRY_STUDIO, 1, "vs_classfied_fullScreen_000000aa_Wrapped"),
            (true, TRAFFIC_LIVERY, 100, "MS_VS_TransformD_DetailMapsOff_00000022_Wrapped"),
        ] {
            for i in 0..=EFFECT_LIMITS[group] {
                let key = id + i as u64;
                let record = studio_or_livery_pass(key, vehicle);
                shaders.insert(format!("{key:016x}"), vs.as_bytes().to_vec());
                if i < EFFECT_LIMITS[group] { expected.insert(record.key()); }
                records.push(record);
            }
        }
        assert_eq!(resident_effect_keys(&records, &shaders), expected);
        let mut invalid = Vec::new();
        for (vehicle, kind, offset, change) in [
            (true, 10, 4, 3), (true, 21, 12, 0), (true, 15, 16, 28), (true, 16, 0, 55),
            (false, 15, 4, 28), (false, 21, 4, 1), (false, 17, 0, 2), (false, 8, 4, 1),
        ] {
            let mut record = studio_or_livery_pass(if vehicle { 100 } else { 1 }, vehicle);
            let (_, data) = record.state.as_mut().unwrap().iter_mut().find(|(k, _)| *k == kind).unwrap();
            data[offset] = change;
            invalid.push(record);
        }
        let mut partial = studio_or_livery_pass(1, false);
        partial.state.as_mut().unwrap()[3].1.truncate(16);
        invalid.push(partial);
        assert!(resident_effect_keys(&invalid, &shaders).is_empty());
        shaders.insert(format!("{:016x}", 100), b"MS_VS_TransformD_DetailMapsOff_00000033_Wrapped".to_vec());
        assert!(resident_effect_keys(&[studio_or_livery_pass(100, true)], &shaders).is_empty());
        let vs = "vs_classfied_fullScreen_000000aa";
        for variant in ["RETROREFLECTION_LIGHTING", "DIFFRACTION_LIGHTING"] {
            let ps = format!("PS_STUDIOSHOT_PBR_MATERIAL_EMISSIVE_{variant}_00000011");
            assert_eq!(effect_group("vertex", vs, &ps), Some(ENTRY_STUDIO));
            assert_eq!(effect_group("mesh", vs, &ps), None);
        }
        assert_eq!(effect_group("vertex", vs, "PS_STUDIOSHOT_PBR_MATERIAL_EMISSIVE_LIGHTING_123"), None);
        assert_eq!(effect_group("vertex", vs, "PS_STUDIOSHOT_PBR_MATERIAL_LIGHTING_00000011"), None);
        let haze = "PS_STUDIOSHOT_PBR_MATERIAL_HAZE_LIGHTING_72c2682d";
        assert_eq!(effect_group("vertex", vs, haze), Some(ENTRY_STUDIO));
        assert_eq!(effect_group("vertex", "vs_classfied_fullScreen_00000xyz", haze), None);
        for bad in ["_LIGHTING_00000011", "A__B_LIGHTING_00000011", "HAZE_FOG_00000011", "HAZE_LIGHTING_0000abcdX"] {
            assert_eq!(effect_group("vertex", vs, &format!("PS_STUDIOSHOT_PBR_MATERIAL_{bad}")), None);
        }
    }

    #[test]
    fn warm_actor_depth_only_pairs_compatible_stages() {
        assert_eq!(effect_group("mesh", "MSNC_VS_LinearDepthSkin_A", "PS_LinearDepthOpaque_A"), Some(7));
        assert_eq!(effect_group("mesh", "MS_VS_LinearDepthPreSkin_A", "PS_LinearDepth_A"), Some(7));
        assert_eq!(effect_group("vertex", "VS_HairStrandGeometry_A", "PS_SmhCascadeShadow_A"), Some(8));
        assert_eq!(effect_group("mesh", "VS_HairStrandGeometry_A", "PS_SmhCascadeShadow_A"), None);
        assert_eq!(effect_group("mesh", "MSNC_VS_LinearDepthSkin_A", "PS_LinearDepth_A"), None);
    }

    #[test]
    fn resident_skin_pairs_require_matching_ids_and_packing() {
        assert!(skin_pair("MSNC_VS_PedTransformSkinD_12345678", "PS_DeferredPedTexturedNC_12345678"));
        assert!(skin_pair("MSNC_VS_PedTransformSkinD_Packed_12345678", "PS_DeferredPedTexturedNC_Packed_12345678"));
        assert!(!skin_pair("MSNC_VS_PedTransformSkinD_Packed_12345678", "PS_DeferredPedTexturedNC_12345678"));
        assert!(!skin_pair("MSNC_VS_PedTransformSkinD_12345678", "PS_DeferredPedTexturedNC_12345679"));
        assert!(!skin_pair("MSNC_VS_PedTransformSkinD_missing", "PS_DeferredPedTexturedNC_missing"));
    }

    #[test]
    #[ignore = "offline replay of a catalog prefix with VI_TEST_PSO_CATALOG"]
    fn verify_skin_passes_before_their_first_creation() {
        let dir = std::path::PathBuf::from(std::env::var_os("VI_TEST_PSO_CATALOG").unwrap());
        let bytes = std::fs::read(dir.join(FILE)).unwrap();
        let (records, end) = parse(&bytes);
        assert_eq!(end, bytes.len() as u64);
        let bytes = std::fs::read(dir.join(SHADERS_FILE)).unwrap();
        let (containers, end) = parse_shaders(&bytes);
        assert_eq!(end, bytes.len() as u64);
        let count = std::env::var("VI_TEST_RECORDS").unwrap().parse::<usize>().unwrap();
        let unseen = &records[count..];
        let hints = skin_hints(&records[..count], &containers);
        assert!(hints.len() <= MAX_RESIDENT_SKIN);
        let keys: BTreeSet<_> = hints.iter().map(|(key, recipe)| {
            assert_eq!(recipe.key(), *key);
            assert!(recipe.graphics().unwrap().is_srgb_d16_depth_pass());
            key.clone()
        }).collect();
        let expected: Vec<_> = unseen.iter().filter(|r| r.srgb_d16_mesh_key().is_some() && skin_pass(r, &containers))
            .map(Listed::key).collect();
        assert!(!expected.is_empty());
        for key in &expected { assert!(keys.contains(key), "missing prediction {key}"); }
        let actual: BTreeSet<_> = predict_srgb_d16(&records[..count], &containers).into_iter()
            .filter(|(_, retain)| *retain).map(|(p, _)| p.key().to_string()).collect();
        assert_eq!(keys, actual);
        let now = skin_hints(&records, &containers);
        assert!(now.iter().all(|(k, _)| !expected.contains(k)));
        println!("{} bounded hints, {} later recorded exact matches", keys.len(), expected.len());
        if std::env::var_os("VI_TEST_RESIDENT_D3D12").is_some() {
            let selected: Vec<_> = predict_srgb_d16(&records[..count], &containers).into_iter()
                .filter(|(p, keep)| *keep && expected.iter().any(|k| k == p.key())).collect();
            let requested = unseen.iter().filter(|r| expected.contains(&r.key())).map(|r| {
                let shaders = r.shaders.iter().map(|(stage, hash)| super::super::shader(stage, &containers[hash])).collect();
                super::super::make::Pending::new(shaders, r.graphics())
            }).collect();
            super::super::make::check_skin_residency(selected, requested);
        }
    }

    #[test]
    #[ignore = "read-only check of VI_TEST_PSO_CATALOG and VI_TEST_EFFECT_KEYS"]
    fn recorded_effects_are_available_before_the_first_draw() {
        let dir = std::path::PathBuf::from(std::env::var_os("VI_TEST_PSO_CATALOG").unwrap());
        let bytes = std::fs::read(dir.join(FILE)).unwrap();
        let (records, end) = parse(&bytes);
        assert_eq!(end, bytes.len() as u64);
        let bytes = std::fs::read(dir.join(SHADERS_FILE)).unwrap();
        let (containers, end) = parse_shaders(&bytes);
        assert_eq!(end, bytes.len() as u64);
        let start = std::time::Instant::now();
        let keys = resident_effect_keys(&records, &containers);
        println!("{} of {} exact effects selected in {:?}", keys.len(), records.len(), start.elapsed());
        let (_, recipes) = select_warm_recipes(records, &Scores::new(), &MeshHints::default(), &keys);
        let mut catalog = PrefetchCatalog {
            recipes, containers, exact: Scores::new(), mesh: MeshHints::default(),
            quad_bases: BTreeSet::new(), weathering: BTreeSet::new(), effects: keys, optional_skin: Vec::new(),
        };
        let expected = std::env::var("VI_TEST_EFFECT_KEYS").unwrap();
        let mut prepared = Vec::new();
        for key in expected.split(',') {
            assert!(catalog.effects.contains(key), "missing full startup effect {key}");
            let pending = catalog.pending(key).expect("missing warm effect");
            assert_eq!(pending.key(), key);
            prepared.push(super::super::make::shared(pending));
        }
        if std::env::var_os("VI_TEST_RESIDENT_D3D12").is_some() {
            // Isolated process only. No title or writable game cache is required.
            super::super::make::check_resident_effects(&prepared);
        }
    }

    fn weathering_pass(id: u64, writes: bool) -> Listed {
        let mut raster = vec![0; size_of::<D3D12_RASTERIZER_DESC>()];
        raster[..4].copy_from_slice(&D3D12_FILL_MODE_SOLID.0.to_le_bytes());
        raster[4..8].copy_from_slice(&D3D12_CULL_MODE_NONE.0.to_le_bytes());
        let mut depth = vec![0; size_of::<D3D12_DEPTH_STENCIL_DESC>()];
        depth[..4].copy_from_slice(&1u32.to_le_bytes());
        depth[4..8].copy_from_slice(&u32::from(writes).to_le_bytes());
        depth[8..12].copy_from_slice(&D3D12_COMPARISON_FUNC_GREATER_EQUAL.0.to_le_bytes());
        Listed {
            shaders: vec![("vertex", format!("{id:016x}")), ("pixel", "ffffffffffffffff".into())],
            state: Some(vec![(10, raster), (11, depth), (14, 19u32.to_le_bytes().to_vec()),
                (16, 20u32.to_le_bytes().to_vec())]),
        }
    }

    #[test]
    fn tiled_weathering_needs_both_stages_and_the_read_only_rectangle_layout() {
        let matching = weathering_pass(1, false);
        let key = matching.key();
        let mut wrong_stage = weathering_pass(1, false);
        wrong_stage.shaders[0].0 = "mesh";
        let records = vec![matching, weathering_pass(1, true), weathering_pass(2, false), wrong_stage];
        let mut shaders = HashMap::from([
            ("0000000000000001".to_owned(), b"VS_TiledWeathering_A".to_vec()),
            ("0000000000000002".to_owned(), b"VS_Unrelated".to_vec()),
            ("ffffffffffffffff".to_owned(), b"PS_Unrelated".to_vec()),
        ]);
        assert!(tiled_weathering_keys(&records, &shaders).is_empty());
        shaders.insert("ffffffffffffffff".to_owned(), b"PS_TiledWeathering_SpecialFeaturesEnabled".to_vec());
        let selected = tiled_weathering_keys(&records, &shaders);
        assert_eq!(selected, BTreeSet::from([key.clone()]));
        let (_, recipes) = select_warm_recipes(records, &Scores::new(), &MeshHints::default(), &selected);
        assert_eq!(recipes.len(), 1);
        assert!(recipes.contains_key(&key));
    }

    #[test]
    fn tiled_weathering_deduplicates_before_applying_the_residency_limit() {
        let mut records = vec![weathering_pass(0, false)];
        let mut shaders = HashMap::from([("ffffffffffffffff".into(), b"PS_TiledWeathering_A".to_vec())]);
        for id in 0..=MAX_TILED_WEATHERING as u64 {
            shaders.insert(format!("{id:016x}"), b"VS_TiledWeathering_A".to_vec());
            records.push(weathering_pass(id, false));
        }
        let selected = tiled_weathering_keys(&records, &shaders);
        assert_eq!(selected.len(), MAX_TILED_WEATHERING);
        assert!(selected.contains(&records[0].key()));
        assert!(!selected.contains(&records.last().unwrap().key()));
    }

    fn mesh_pass(id: u64, writes: bool) -> Listed {
        let mut depth = vec![0; size_of::<D3D12_DEPTH_STENCIL_DESC>()];
        depth[..4].copy_from_slice(&1u32.to_le_bytes());
        depth[4..8].copy_from_slice(&u32::from(writes).to_le_bytes());
        let mut targets = vec![0; size_of::<D3D12_RT_FORMAT_ARRAY>()];
        targets[..4].copy_from_slice(&DXGI_FORMAT_R8G8B8A8_UNORM_SRGB.0.to_le_bytes());
        targets[32..36].copy_from_slice(&1u32.to_le_bytes());
        Listed {
            shaders: vec![("mesh", format!("{id:016x}")), ("pixel", "0000000000000011".into())],
            state: Some(vec![(11, depth), (15, targets), (16, DXGI_FORMAT_D16_UNORM.0.to_le_bytes().to_vec())]),
        }
    }

    #[test]
    fn fade_prediction_requires_distinct_matching_observations_and_unseen_base() {
        let mut shaders = HashMap::from([("0000000000000011".into(), b"material:PS_TexturedDeferred_01_Wrapped".to_vec())]);
        for id in 0..6 {
            shaders.insert(format!("{id:016x}"), b"material:MS_VS_TransformLit_01_Wrapped".to_vec());
        }
        let mut records: Vec<_> = (0..5).map(|id| mesh_pass(id, false)).collect();
        let observed: HashSet<_> = records.iter().take(3).map(Listed::key).collect();
        records.push(mesh_pass(1, false));
        records.push(mesh_pass(4, false));
        let mask: HashSet<_> = predict_masks(&records, &shaders, &observed).iter().map(|r| r.key()).collect();
        assert_eq!(mask, HashSet::from([records[3].key(), records[4].key()]));
        shaders.remove("0000000000000001");
        assert!(predict_masks(&records, &shaders, &observed).is_empty());
    }

    #[test]
    fn resident_mesh_pass_selects_exact_recent_records_without_learning_and_is_bounded() {
        let mut records: Vec<_> = (0..100).map(|id| mesh_pass(id, true)).collect();
        records.push(mesh_pass(99, true)); // Duplicate catalog entry cannot consume a slot.
        records.push(mesh_pass(100, false));
        let mut depth_only = mesh_pass(101, true);
        depth_only.shaders.pop();
        records.push(depth_only);

        let hints = mesh_hints(&records, &Scores::default());
        assert!(hints.keys.is_empty());
        assert_eq!(hints.srgb_d16, records[4..100].iter().rev().map(Listed::key).collect::<Vec<_>>());
    }

    fn six_target_mesh(id: u64, writes: bool) -> Listed {
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_D32_FLOAT, DXGI_FORMAT_R8G8B8A8_UNORM};
        let mut pass = mesh_pass(id, writes);
        let fields = pass.state.as_mut().unwrap();
        let targets = &mut fields[1].1;
        for format in targets[..24].chunks_exact_mut(4) {
            format.copy_from_slice(&DXGI_FORMAT_R8G8B8A8_UNORM.0.to_le_bytes());
        }
        targets[32..36].copy_from_slice(&6u32.to_le_bytes());
        fields[2].1 = DXGI_FORMAT_D32_FLOAT.0.to_le_bytes().to_vec();
        pass
    }

    #[test]
    fn attachment_prediction_requires_distinct_witnesses_and_preserves_exact_target_state() {
        let mut records = vec![six_target_mesh(1, true), mesh_pass(1, true), six_target_mesh(1, true),
            mesh_pass(1, true), six_target_mesh(3, true), six_target_mesh(3, true),
            six_target_mesh(4, true), six_target_mesh(5, false)];
        assert!(predict_srgb_d16_records(&records, 100).is_empty());

        records.extend([six_target_mesh(2, true), mesh_pass(2, true)]);
        let predictions = predict_srgb_d16_records(&records, 100);
        assert_eq!(predictions.iter().map(|candidate| candidate.key.as_str()).collect::<Vec<_>>(),
            [mesh_pass(4, true).key(), mesh_pass(3, true).key()]);
        let expected = mesh_pass(4, true).graphics().unwrap();
        assert_eq!(predictions[0].target.graphics().unwrap().describe(), expected.describe());
        assert_eq!(predict_srgb_d16_records(&records, 1)[0].key, mesh_pass(4, true).key());
    }
}
