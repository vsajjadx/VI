//! `SUSPECT_RT=off` (`[suspect] host_ray_tracing`): the rays trace an empty scene.
//!
//! The title asks for its structures as always. Every size it is told is [`SIZE`], its builds,
//! rehydrates and copies are not recorded, its asks for a compacted size are answered with the same
//! size, and every structure view shows the one top level of ours made here. Ported from VIctory
//! Suspect 1.2.0 (its `rt.rs`: `off`, `answer_off`, `make_empty`).

use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::Interface;

use super::{C, C_NO_LIST, C_POST_GIVEN, C_POST_NO_COPY, Records, buffer, post_asks, uav_barrier};
use crate::host::HostList;

/// Decided once, before anything of the title is built. Off only when asked.
pub(super) fn off() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    *OFF.get_or_init(|| {
        let off = suspect_core::switch::word("SUSPECT_RT", &["hardware", "off"]) == Some("off");
        if off {
            tracing::info!("host ray tracing: SUSPECT_RT=off, rays trace an empty scene");
        }
        off
    })
}

/// What the title is told a structure and its scratch take: the least it can allocate.
const SIZE: u64 = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BYTE_ALIGNMENT as u64;

/// The sizes of a structure of the inputs at `inputs`: not 0, the title's word for no structure.
pub(super) fn sizes(inputs: u64) -> [u64; 3] {
    if inputs == 0 { [0; 3] } else { [SIZE; 3] }
}

/// The slots of the title's staging buffer a compacted size was asked into: the title copies it from
/// there into the buffer its CPU reads ([`super::size_copied`]).
static SLOTS: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());

/// The size at the title's slot `from`, if one was asked there.
pub(super) fn size_at(from: u64) -> Option<u64> {
    (off() && SLOTS.lock().unwrap_or_else(|e| e.into_inner()).contains(&from)).then_some(SIZE)
}

/// The compacted sizes a build call asks for, answered when its list has run; nothing is built.
pub(super) fn answer(list: usize, count: u32, descs: *const u8) {
    let count = u64::from(count.min(4096));
    let records = Records::read(descs as u64, count);
    let asks: Vec<u64> = (0..count)
        .filter(|&i| records.u64(i, 0).is_some_and(|dest| dest != 0))
        .flat_map(|i| post_asks(records.u32(i, 0x30), records.u64(i, 0x38)))
        .collect();
    if asks.is_empty() {
        return;
    }
    let done = crate::list::with_recording(list as crate::object::This, |l, _| answer_on(l, &asks));
    if done.is_none() {
        C[C_NO_LIST].fetch_add(1, Ordering::Relaxed);
    }
}

fn answer_on(l: &HostList, asks: &[u64]) {
    for &dest in asks {
        if crate::pieces::holds(dest, 8) {
            crate::pieces::refused(crate::pieces::Refused::PostBuild, dest, 8);
            continue;
        }
        if crate::regions::owned(dest as usize, 8) {
            crate::bufobj::destination(dest as usize, 8);
            l.defer_write(dest as *mut u8, crate::queue::Written::Value(SIZE), 8);
            C[C_POST_GIVEN].fetch_add(1, Ordering::Relaxed);
        } else {
            C[C_POST_NO_COPY].fetch_add(1, Ordering::Relaxed);
        }
        SLOTS.lock().unwrap_or_else(|e| e.into_inner()).insert(dest);
    }
}

/// How far the one triangle lies from the origin, on each axis: 17 000 km away, far past any t max the
/// title gives (10 km).
const FAR: f32 = 1.0e7;

/// The top level every view shows: empty for the title, not for the card. One instance (mask 0xFF) of
/// a bottom level of one triangle no ray reaches. A top level of no instances hung the RX 6650 XT
/// (RDNA 2, `DXGI_ERROR_DEVICE_HUNG` ~3 s into the world), where every query traces it: the driver's
/// walk of a structure with no root.
pub(super) fn make_empty(host: &'static crate::host::Host, device: &ID3D12Device5) -> Option<ID3D12Resource> {
    // The inputs: 3 vertices (36 bytes) then, at 64, the instance (64 bytes, 16-aligned).
    const INSTANCE_AT: usize = 64;
    const _: () = assert!(size_of::<D3D12_RAYTRACING_INSTANCE_DESC>() == 64);
    let (inputs_buffer, data) = host.shared_buffer(crate::hostmem::Pool::RayTracing, 128)?;
    // SAFETY: a live buffer.
    let inputs_gpu = unsafe { inputs_buffer.GetGPUVirtualAddress() };
    let vertices: [f32; 9] = [FAR, -FAR, FAR, FAR + 1.0, -FAR, FAR, FAR, -FAR, FAR + 1.0];
    // SAFETY: the mapping of a buffer of 128 bytes; 36 bytes at its start.
    unsafe { std::ptr::copy_nonoverlapping(vertices.as_ptr().cast::<u8>(), data, 36) };
    let geometry = D3D12_RAYTRACING_GEOMETRY_DESC {
        Type: D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES,
        Flags: D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE,
        Anonymous: D3D12_RAYTRACING_GEOMETRY_DESC_0 {
            Triangles: D3D12_RAYTRACING_GEOMETRY_TRIANGLES_DESC {
                VertexFormat: DXGI_FORMAT_R32G32B32_FLOAT,
                VertexCount: 3,
                VertexBuffer: D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE { StartAddress: inputs_gpu, StrideInBytes: 12 },
                ..Default::default()
            },
        },
    };
    let bottom_inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
        Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL,
        NumDescs: 1,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 { pGeometryDescs: &geometry },
        ..Default::default()
    };
    let top_inputs = D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS {
        Type: D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL,
        NumDescs: 1,
        DescsLayout: D3D12_ELEMENTS_LAYOUT_ARRAY,
        Anonymous: D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS_0 {
            InstanceDescs: inputs_gpu + INSTANCE_AT as u64,
        },
        ..Default::default()
    };
    let prebuild = |inputs: &D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS| {
        let mut info = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO::default();
        // SAFETY: plain inputs; the geometry's description lives through the call.
        unsafe { device.GetRaytracingAccelerationStructurePrebuildInfo(inputs, &mut info) };
        info
    };
    let (bottom_info, top_info) = (prebuild(&bottom_inputs), prebuild(&top_inputs));
    let structure =
        |size| buffer(size, D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE, "ray tracing structure");
    let (bottom, top) = (structure(bottom_info.ResultDataMaxSizeInBytes)?, structure(top_info.ResultDataMaxSizeInBytes)?);
    crate::host::name(&bottom, || "host ray tracing: the empty top level's bottom level".into());
    crate::host::name(&top, || "host ray tracing: the empty top level".into());
    let scratch = buffer(
        bottom_info.ScratchDataSizeInBytes.max(top_info.ScratchDataSizeInBytes).max(256),
        D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
        "ray tracing scratch",
    )?;
    let instance = D3D12_RAYTRACING_INSTANCE_DESC {
        Transform: [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        // InstanceID 0, InstanceMask 0xFF.
        _bitfield1: 0xFF << 24,
        // Hit group 0, no flags.
        _bitfield2: 0,
        // SAFETY: a live buffer.
        AccelerationStructure: unsafe { bottom.GetGPUVirtualAddress() },
    };
    // SAFETY: the mapping of a buffer of 128 bytes; 64 bytes at 64.
    unsafe { data.add(INSTANCE_AT).cast::<D3D12_RAYTRACING_INSTANCE_DESC>().write_unaligned(instance) };
    let list = host.new_list().ok()?;
    let l4 = list.list.cast::<ID3D12GraphicsCommandList4>().ok()?;
    list.mark_work();
    // SAFETY: an open list of ours and live buffers.
    unsafe {
        let build = |dest: &ID3D12Resource, inputs| D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC {
            DestAccelerationStructureData: dest.GetGPUVirtualAddress(),
            Inputs: inputs,
            SourceAccelerationStructureData: 0,
            ScratchAccelerationStructureData: scratch.GetGPUVirtualAddress(),
        };
        l4.BuildRaytracingAccelerationStructure(&build(&bottom, bottom_inputs), None);
        // The top level reads the bottom one and uses its scratch again.
        l4.ResourceBarrier(&[uav_barrier()]);
        l4.BuildRaytracingAccelerationStructure(&build(&top, top_inputs), None);
    }
    list.keep(&scratch);
    list.keep(&inputs_buffer);
    list.close();
    host.execute(&[&list]);
    // The top level names it for the process's life.
    std::mem::forget(bottom);
    Some(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_structure_is_told_the_least_size_and_no_inputs_are_told_none() {
        assert_eq!(sizes(0), [0; 3]);
        assert_eq!(sizes(0x1000), [256; 3]);
    }

    #[test]
    fn ray_tracing_stays_on_the_card_unless_it_is_turned_off() {
        const CHILD: &str = "SUSPECT_TEST_RT_OFF";
        const NAME: &str = "rt::off::tests::ray_tracing_stays_on_the_card_unless_it_is_turned_off";
        if let Ok(expected) = std::env::var(CHILD) {
            assert_eq!(off(), expected == "off");
            SLOTS.lock().unwrap().insert(0x40);
            assert_eq!(size_at(0x40), (expected == "off").then_some(SIZE));
            assert_eq!(size_at(0x48), None);
            return;
        }
        for (value, expected) in [(None, "on"), (Some("hardware"), "on"), (Some("none"), "on"), (Some(" OFF "), "off")] {
            let mut child = std::process::Command::new(std::env::current_exe().unwrap());
            child.args(["--exact", NAME]).env(CHILD, expected).env_remove("SUSPECT_RT");
            if let Some(value) = value {
                child.env("SUSPECT_RT", value);
            }
            assert!(child.status().unwrap().success(), "{value:?}");
        }
    }

    /// On the card: the empty scene is made without a word from the debug layer, every structure view shows
    /// it, built or not, and a ray through the title's part of the world hits nothing.
    #[test]
    #[ignore = "requires D3D12 ray tracing on a real adapter"]
    fn d3d12_rt_off_shows_an_empty_scene_in_every_view() {
        crate::cardmem::isolated_gpu_test_env(
            concat!(module_path!(), "::d3d12_rt_off_shows_an_empty_scene_in_every_view"),
            Some("6144"),
            &[("SUSPECT_RT", Some("off"))],
            || {
                let mut layer: Option<ID3D12Debug> = None;
                // SAFETY: the isolated child sets its switch before creating the host.
                unsafe {
                    let debug = D3D12GetDebugInterface(&mut layer).is_ok() && layer.is_some();
                    std::env::set_var("SUSPECT_D3D12_DEBUG", if debug { "1" } else { "0" });
                }
                crate::cardmem::ask(Some(6 << 30));
                crate::bvh::set_hooked_for_test(true);
                let host = crate::host::host().expect("D3D12 host");
                assert_eq!(super::super::prebuild(0x1_0000, 0), Some([SIZE; 3]), "no inputs are read");
                let ready = super::super::made().expect("made at the title's first ask");
                super::super::built(0, 0, std::ptr::null());
                super::super::rehydrated(0, 1, std::ptr::null(), std::ptr::null());
                super::super::copied(0, 0x1_0000, 0x2_0000, 1);
                let block = super::super::block(1 << 20, |_| panic!("a buffer of ours"));
                assert!(block != 0 && block % 256 == 0);
                let list = host.new_list().expect("list");
                for title in [None, Some(block), Some(block + 256)] {
                    let (gpu, _) = super::super::structure(&list, title, "3592426e3e9142d8", 0).expect("never dropped");
                    assert_eq!(gpu, ready.empty_gpu, "{title:x?}");
                }
                list.close();
                host.execute(&[&list]);
                match crate::nvapi::run_op98_probe_on_tlas(&host.device, ready.empty_gpu, [0.25, 0.25, 0.0], [0.0, 0.0, 1.0], None, None) {
                    Ok(read) => assert!(!read.hit, "a ray hit the empty scene"),
                    Err(why) => eprintln!("no ray traced: {why}"),
                }
                // SAFETY: a plain query.
                unsafe { host.device.GetDeviceRemovedReason() }.expect("D3D12 device health");
                if host.debug_layer() {
                    assert_eq!(host.log_messages(), None, "D3D12 reported validation errors");
                }
                eprintln!("debug layer: {}", host.debug_layer());
            },
        );
    }
}
