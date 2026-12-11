//! No title, disk catalog or learned keys. Deliberately hold shader input
//! before real native creation, then use the normal worker and D3D12 device.
use super::*;
use larp_shader::HwStage;
use std::time::{Duration, Instant};
use windows::core::s;

fn program(stage: HwStage, source: &str) -> Translated {
    let profile = match stage {
        HwStage::Cs => s!("cs_5_1"),
        HwStage::Vs => s!("vs_5_1"),
        HwStage::Ps => s!("ps_5_1"),
        _ => unreachable!(),
    };
    let dxil = crate::host::compile(source, s!("main"), profile).unwrap();
    Translated {
        host: larp_shader::emit::HostShader {
            stage, dxil, user_data: vec![], samplers: vec![], static_samplers: vec![],
            root_cbvs: vec![], root_srvs: vec![], root_uavs: vec![], root_indexed_views: vec![],
            half_views: vec![], half_accesses: 0, constant_reads: vec![], slot_views: vec![], lds_meetings: [0; 2],
        },
        used: vec![], stores: false, stores_by_address: false, stores_images: false,
        threads: (stage == HwStage::Cs).then_some([1, 1, 1]), replaced: false, plan: OnceLock::new(),
    }
}

pub(crate) fn delayed_pipeline(graphics: bool) -> (This, impl FnOnce() + Send) {
    crate::startup::test_handoff();
    let (stage, source, mut shaders, state) = if graphics {
        use windows::Win32::Graphics::{Direct3D12::*, Dxgi::Common::*};
        let vs = shader("vertex", b"VI deferred native test VS");
        let vertex = program(HwStage::Vs, "float4 main(uint v:SV_VertexID):SV_Position { return float4(v%2,v/2,0,1); }");
        assert!(vs.translated.set(Some(vertex)).is_ok());
        let mut g = Box::new(host::GraphicsState::default());
        g.topology = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        g.targets.NumRenderTargets = 6;
        g.targets.RTFormats[..6].fill(DXGI_FORMAT_R8G8B8A8_UNORM);
        let depth = [16u32, DXGI_FORMAT_D32_FLOAT.0 as u32];
        // SAFETY: stream subobject 16 has a 32-bit tag and one 32-bit format.
        assert!(unsafe { g.read(16, depth.as_ptr().cast()) });
        assert!(g.is_depth_tested_geometry() && !g.is_optional_world_color());
        (HwStage::Ps, "void main(out float4 a:SV_Target0,out float4 b:SV_Target1,out float4 c:SV_Target2,
            out float4 d:SV_Target3,out float4 e:SV_Target4,out float4 f:SV_Target5) { a=b=c=d=e=f=1; }",
            vec![vs], Some(g))
    } else {
        (HwStage::Cs, "[numthreads(1,1,1)] void main() {}", vec![], None)
    };
    let held = shader(if graphics { "pixel" } else { "compute" }, source.as_bytes());
    shaders.push(held.clone());
    let (entered, ready) = std::sync::mpsc::channel();
    let (release, gate) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        held.translated.get_or_init(|| {
            entered.send(()).unwrap();
            let _ = gate.recv_timeout(Duration::from_secs(30));
            Some(program(stage, source))
        });
    });
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    let pipeline = Box::new(Pipeline {
        object: Object::new(&FUNCTIONS), packet: [0; 8],
        host: Arc::new(make::Pending::new(shaders.clone(), state)),
        quad: OnceLock::new(), builder: false, shaders, bound: Default::default(),
    });
    let ptr: This = Box::into_raw(pipeline).cast_const().cast();
    object::add_ref(ptr);
    (ptr, move || {
        release.send(()).unwrap();
        worker.join().unwrap();
    })
}

#[test]
#[ignore = "requires a D3D12 adapter; run in its own process"]
fn new_six_target_depth_pipeline_finishes_without_a_blocking_demand() {
    let host = crate::host::host().expect("D3D12 adapter");
    println!("adapter: {}", crate::host::wait_test_support::adapter_name(host));
    let (ptr, finish) = delayed_pipeline(true);
    let start = Instant::now();
    let first = recording_dependency(ptr, false).expect("must yield on a fresh six-target PSO");
    let first_call = start.elapsed();
    std::thread::sleep(Duration::from_millis(30));
    let start = Instant::now();
    let again = recording_dependency(ptr, false).expect("must still be pending");
    let second_call = start.elapsed();
    assert!(Arc::ptr_eq(&first.0, &again.0));
    assert!(again.overdue() && first.overdue());
    assert!(peek_host_pipeline(ptr).is_none());
    finish();
    let end = Instant::now() + Duration::from_secs(10);
    while !first.complete() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(first.complete() && peek_host_pipeline(ptr).is_some());
    assert!(recording_dependency(ptr, false).is_none());
    assert_eq!(release(ptr), 0);
    println!("first demand {first_call:?}, overdue recheck {second_call:?}, exact six-target PSO resident");
    assert!(first_call < Duration::from_millis(8) && second_call < Duration::from_millis(8));
}
