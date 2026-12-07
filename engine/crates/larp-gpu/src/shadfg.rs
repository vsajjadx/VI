// SPDX-FileCopyrightText: Copyright 2026 shadPS4 Emulator Project
// SPDX-License-Identifier: GPL-2.0-or-later
//! Independent shadPS4 FSR 3.1.6 frame generation, adapted to the VI D3D12
//! presentation queue from vsajjadx/shadPS4 40db8606767f442a09cba544f3c3595374bea8a3,
//! src/video_core/renderer_vulkan/vk_frame_generation.{h,cpp}.
//!
//! The title's final color is the only motion input. Depth and motion textures
//! are zero, jitter is zero, scale is one, and camera values are fixed as in
//! the original. The shared FidelityFX ABI in fsrfg is just the DX12 SDK
//! binding. The legacy title-depth/motion FSR generator is not used.
//! A small GPU scene-cut signature is read only after the presentation fence
//! completes, for optional next-frame reset and telemetry only. The same
//! list performs the scene-cut output selection on GPU. Queue-ordered
//! presentation cannot starve on a CPU readback deadline.

use std::sync::{OnceLock,atomic::{AtomicBool,Ordering}};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use crate::host::transition;

const SOURCE: &str = include_str!("shadfg.hlsl");
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
const WRITE: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
const CONSTANTS: u32 = 5;

pub(crate) fn interval_valid(ms: f32) -> bool {
    ms.is_finite() && (2.0..=80.0).contains(&ms)
}
fn signature_size(size: [u32; 2]) -> [u32; 2] {
    let mut s = [(size[0]/2).max(1), (size[1]/2).max(1)];
    while s[0] > 48 {
        s = [(s[0]/2).max(1),(s[1]/2).max(1)];
    }
    s
}
pub(crate) fn supported_format(format: DXGI_FORMAT) -> bool {
    // The source implementation deliberately accepts 32-bit SDR RGBA only.
    format == DXGI_FORMAT_R8G8B8A8_UNORM
}

struct Shared {
    root: ID3D12RootSignature,
    clear: ID3D12PipelineState,
    signature: ID3D12PipelineState,
    opaque: ID3D12PipelineState,
}
fn shared() -> Result<&'static Shared, String> {
    static SHARED: OnceLock<Result<Shared,String>> = OnceLock::new();
    SHARED.get_or_init(Shared::make).as_ref().map_err(Clone::clone)
}
pub(crate) fn prepare() -> Result<(),String> {
    shared().map(|_| ())
}
impl Shared {
    fn make() -> Result<Self,String> {
        let device = &crate::host::host().ok_or("no host device")?.device;
        let ranges = [
            D3D12_DESCRIPTOR_RANGE {RangeType:D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors:2, BaseShaderRegister:0, RegisterSpace:0, OffsetInDescriptorsFromTableStart:0},
            D3D12_DESCRIPTOR_RANGE {RangeType:D3D12_DESCRIPTOR_RANGE_TYPE_UAV, NumDescriptors:5, BaseShaderRegister:0, RegisterSpace:0, OffsetInDescriptorsFromTableStart:2},
        ];
        let params = [
            crate::host::root_param_constants(0,CONSTANTS),
            D3D12_ROOT_PARAMETER {
                ParameterType:D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                Anonymous:D3D12_ROOT_PARAMETER_0 { DescriptorTable:D3D12_ROOT_DESCRIPTOR_TABLE {NumDescriptorRanges:ranges.len() as u32,pDescriptorRanges:ranges.as_ptr()} },
                ShaderVisibility:D3D12_SHADER_VISIBILITY_ALL,
            },
        ];
        let sampler = D3D12_STATIC_SAMPLER_DESC {
            Filter:D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU:D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV:D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW:D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            ComparisonFunc:D3D12_COMPARISON_FUNC_NEVER,
            MaxLOD:f32::MAX,
            ShaderRegister:0,
            ShaderVisibility:D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        };
        let desc = D3D12_ROOT_SIGNATURE_DESC {
            NumParameters:params.len() as u32,pParameters:params.as_ptr(),
            NumStaticSamplers:1,pStaticSamplers:&sampler,
            Flags:D3D12_ROOT_SIGNATURE_FLAG_NONE,
        };
        let root: ID3D12RootSignature = unsafe {
            let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
            D3D12SerializeRootSignature(&desc,D3D_ROOT_SIGNATURE_VERSION_1,&mut blob,None)
                .map_err(|e|format!("shadFG root: {e}"))?;
            let blob=blob.ok_or("shadFG root blob missing")?;
            device.CreateRootSignature(0,std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(),blob.GetBufferSize()))
                .map_err(|e|format!("shadFG root: {e}"))?
        };
        let pso = |entry| -> Result<ID3D12PipelineState,String> {
            let code=crate::host::compile(SOURCE,entry,windows::core::s!("cs_5_1"))
                .map_err(|e|format!("shadFG shader: {e}"))?;
            unsafe {
                device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature:std::mem::transmute_copy(&root),
                    CS:D3D12_SHADER_BYTECODE {pShaderBytecode:code.as_ptr().cast(),BytecodeLength:code.len()},
                    ..Default::default()
                }).map_err(|e|format!("shadFG PSO: {e}"))
            }
        };
        let clear=pso(windows::core::s!("clear_inputs"))?;
        let signature=pso(windows::core::s!("scene_cut"))?;
        let opaque=pso(windows::core::s!("opaque"))?;
        tracing::info!("shadPS4 FG: standalone input, scene-cut and opaque PSOs prepared");
        Ok(Self{root,clear,signature,opaque})
    }
}
fn texture(size:[u32;2],format:DXGI_FORMAT,flags:D3D12_RESOURCE_FLAGS,state:D3D12_RESOURCE_STATES)->Result<ID3D12Resource,String>{
    let d=D3D12_RESOURCE_DESC {
        Dimension:D3D12_RESOURCE_DIMENSION_TEXTURE2D,Width:u64::from(size[0]),Height:size[1],
        DepthOrArraySize:1,MipLevels:1,Format:format,
        SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},Flags:flags,..Default::default()
    };
    crate::dlssfg::texture(&d,state).ok_or_else(||"shadFG texture allocation failed".into())
}
fn buffer(bytes:u64,heap:D3D12_HEAP_TYPE,flags:D3D12_RESOURCE_FLAGS,state:D3D12_RESOURCE_STATES)->Result<ID3D12Resource,String>{
    let host=crate::host::host().ok_or("no host device")?;
    let props=D3D12_HEAP_PROPERTIES{Type:heap,..Default::default()};
    let desc=D3D12_RESOURCE_DESC {
        Dimension:D3D12_RESOURCE_DIMENSION_BUFFER,Width:bytes,Height:1,DepthOrArraySize:1,MipLevels:1,
        SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},Layout:D3D12_TEXTURE_LAYOUT_ROW_MAJOR,Flags:flags,
        ..Default::default()
    };
    let mut resource=None;
    unsafe{host.device.CreateCommittedResource(&props,D3D12_HEAP_FLAG_NONE,&desc,state,None,&mut resource)}
        .map_err(|e|format!("shadFG signature buffer: {e}"))?;
    resource.ok_or_else(||"shadFG signature allocation failed".into())
}
pub(crate) struct Context {
    sdk:crate::fsrfg::Context,
    size:[u32;2],
    color:ID3D12Resource,
    history:ID3D12Resource,
    // Becomes true only after successful queue submission, not recording.
    inputs_submitted:AtomicBool,
    depth:ID3D12Resource,
    motion:ID3D12Resource,
    raw:ID3D12Resource,
    opaque:ID3D12Resource,
    flag:ID3D12Resource,
    readback:ID3D12Resource,
    heap:ID3D12DescriptorHeap,
    pub(crate) provider:String,
    pub(crate) memory:u64,
}
impl Context {
    pub(crate) fn make(size:[u32;2],format:DXGI_FORMAT)->Result<Self,String>{
        if size.contains(&0)||!supported_format(format){return Err("shadPS4 FG requires SDR RGBA8".into());}
        prepare()?;
        // Same 3.1.6 algorithm as the shadPS4 bridge. Never silently use
        // a different generation provider in this replacement path.
        let sdk=crate::fsrfg::Context::make(crate::ffx::Library::Amd,size,format,size,0)?;
        if sdk.provider!="3.1.6"{return Err(format!("shadFG requires FSR 3.1.6, found {}",sdk.provider));}
        let provider=sdk.provider.clone();
        let signature=signature_size(size);
        let cells=signature[0]*signature[1];
        let history_bytes=u64::from(cells)*16;
        let memory=sdk.memory+u64::from(size[0])*u64::from(size[1])*20+history_bytes+8;
        let uav=D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        let color=texture(size,format,uav,READ)?;
        let history=buffer(history_bytes,D3D12_HEAP_TYPE_DEFAULT,uav,WRITE)?;
        let inputs_submitted=AtomicBool::new(false);
        let depth=texture(size,DXGI_FORMAT_R32_FLOAT,uav,READ)?;
        let motion=texture(size,DXGI_FORMAT_R16G16_FLOAT,uav,READ)?;
        let raw=texture(size,format,uav,WRITE)?;
        let opaque=texture(size,format,uav,WRITE)?;
        let flag=buffer(4,D3D12_HEAP_TYPE_DEFAULT,uav,WRITE)?;
        let readback=buffer(4,D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_FLAG_NONE,D3D12_RESOURCE_STATE_COPY_DEST)?;
        let device=&crate::host::host().ok_or("no host device")?.device;
        let heap:ID3D12DescriptorHeap=unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type:D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,NumDescriptors:7,
                Flags:D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,NodeMask:0,
            })
        }.map_err(|e|format!("shadFG heap: {e}"))?;
        // All seven descriptors are immutable for this context's entire
        // lifetime. No ring wrap can overwrite an in-flight descriptor.
        unsafe {
            let base=heap.GetCPUDescriptorHandleForHeapStart().ptr;
            let step=device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let at=|n:usize|D3D12_CPU_DESCRIPTOR_HANDLE{ptr:base+n*step};
            for (i,t) in [&color,&raw].into_iter().enumerate(){
                let desc=D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format:format,ViewDimension:D3D12_SRV_DIMENSION_TEXTURE2D,
                    Shader4ComponentMapping:D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous:D3D12_SHADER_RESOURCE_VIEW_DESC_0{Texture2D:D3D12_TEX2D_SRV{MipLevels:1,..Default::default()}},
                };
                device.CreateShaderResourceView(t,Some(&desc),at(i));
            }
            for (i,t,fmt) in [(2,&depth,DXGI_FORMAT_R32_FLOAT),(3,&motion,DXGI_FORMAT_R16G16_FLOAT),(5,&opaque,format)]{
                let desc=D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format:fmt,ViewDimension:D3D12_UAV_DIMENSION_TEXTURE2D,
                    Anonymous:D3D12_UNORDERED_ACCESS_VIEW_DESC_0{Texture2D:D3D12_TEX2D_UAV{MipSlice:0,PlaneSlice:0}},
                };
                device.CreateUnorderedAccessView(t,None::<&ID3D12Resource>,Some(&desc),at(i));
            }
            let desc=D3D12_UNORDERED_ACCESS_VIEW_DESC{
                Format:DXGI_FORMAT_R32_UINT,ViewDimension:D3D12_UAV_DIMENSION_BUFFER,
                Anonymous:D3D12_UNORDERED_ACCESS_VIEW_DESC_0{Buffer:D3D12_BUFFER_UAV{NumElements:1,..Default::default()}},
            };
            device.CreateUnorderedAccessView(&flag,None::<&ID3D12Resource>,Some(&desc),at(4));
            let history_desc=D3D12_UNORDERED_ACCESS_VIEW_DESC{
                Format:DXGI_FORMAT_UNKNOWN,ViewDimension:D3D12_UAV_DIMENSION_BUFFER,
                Anonymous:D3D12_UNORDERED_ACCESS_VIEW_DESC_0{Buffer:D3D12_BUFFER_UAV{
                    NumElements:cells,StructureByteStride:16,..Default::default()
                }},
            };
            device.CreateUnorderedAccessView(&history,None::<&ID3D12Resource>,Some(&history_desc),at(6));
        }
        Ok(Self{sdk,size,color,history,inputs_submitted,depth,motion,raw,opaque,flag,readback,heap,provider,memory})
    }
    // Called only on the owning presentation queue, and the caller retains
    // this context until its submission fence completes. All copies stay
    // in the states declared at creation between generations.
    pub(crate) fn generate(&self,list:&ID3D12GraphicsCommandList,picture:&ID3D12Resource,
        output:&ID3D12Resource,hudless:Option<&ID3D12Resource>,swap_chain:*mut std::ffi::c_void,
        frame_ms:f32,reset:bool)->Result<(),String>{
        let shared=shared()?;
        let signature=signature_size(self.size);
        let initialize=!self.inputs_submitted.load(Ordering::Acquire);
        // No uninitialized history reads, even if a failed recording left
        // the context alive. All successful submissions use the same queue.
        let reset=reset||initialize;
        let args=[self.size[0],self.size[1],signature[0],signature[1],u32::from(reset)];
        let bind=||unsafe{
            list.SetDescriptorHeaps(&[Some(self.heap.clone())]);
            list.SetComputeRootSignature(&shared.root);
            list.SetComputeRoot32BitConstants(0,CONSTANTS,args.as_ptr().cast(),0);
            list.SetComputeRootDescriptorTable(1,self.heap.GetGPUDescriptorHandleForHeapStart());
        };
        let groups=(self.size[0].div_ceil(8),self.size[1].div_ceil(8));
        unsafe {
            list.ResourceBarrier(&[transition(picture,READ,D3D12_RESOURCE_STATE_COPY_SOURCE),transition(&self.color,READ,D3D12_RESOURCE_STATE_COPY_DEST)]);
            list.CopyResource(&self.color,picture);
            list.ResourceBarrier(&[transition(picture,D3D12_RESOURCE_STATE_COPY_SOURCE,READ),transition(&self.color,D3D12_RESOURCE_STATE_COPY_DEST,READ)]);
            bind();
            if initialize{
                list.ResourceBarrier(&[transition(&self.depth,READ,WRITE),transition(&self.motion,READ,WRITE)]);
                list.SetPipelineState(&shared.clear);
                list.Dispatch(groups.0,groups.1,1);
                list.ResourceBarrier(&[transition(&self.depth,WRITE,READ),transition(&self.motion,WRITE,READ)]);
            }
            // The SDK receives depth and motion as COMPUTE_READ inputs.
            // Static zeros persist across resets and successful submissions.
            list.SetPipelineState(&shared.signature);
            list.Dispatch(1,1,1);
            list.ResourceBarrier(&[
                D3D12_RESOURCE_BARRIER{
                    Type:D3D12_RESOURCE_BARRIER_TYPE_UAV,
                    Flags:D3D12_RESOURCE_BARRIER_FLAG_NONE,
                    Anonymous:D3D12_RESOURCE_BARRIER_0{UAV:std::mem::ManuallyDrop::new(
                        D3D12_RESOURCE_UAV_BARRIER{pResource:std::mem::transmute_copy(&self.history)}
                    )},
                },
                transition(&self.flag,WRITE,D3D12_RESOURCE_STATE_COPY_SOURCE),
            ]);
            list.CopyBufferRegion(&self.readback,0,&self.flag,0,4);
            list.ResourceBarrier(&[transition(&self.flag,D3D12_RESOURCE_STATE_COPY_SOURCE,WRITE)]);
        }
        let frame=crate::fsrfg::Frame{
            swap_chain,depth:&self.depth,vectors:&self.motion,picture:&self.color,output:&self.raw,
            size:self.size,format:DXGI_FORMAT_R8G8B8A8_UNORM,render:self.size,
            jitter:[0.0;2],vectors_scale:[1.0;2],planes:[0.1,1000.0],fov:1.0,
            frame_ms:if (1.0..=200.0).contains(&frame_ms){frame_ms}else{33.3},
            reset,meters:1.0,luminance:Some([0.0,1.0]),position:[0.0;3],up:[0.0,1.0,0.0],right:[1.0,0.0,0.0],forward:[0.0,0.0,1.0],
            hudless,
        };
        self.sdk.generate(list,&frame)?;
        unsafe{
            list.ResourceBarrier(&[transition(&self.raw,WRITE,READ)]);
            bind();
            list.SetPipelineState(&shared.opaque);
            list.Dispatch(groups.0,groups.1,1);
            list.ResourceBarrier(&[transition(&self.raw,READ,WRITE),transition(&self.opaque,WRITE,D3D12_RESOURCE_STATE_COPY_SOURCE),
                transition(output,WRITE,D3D12_RESOURCE_STATE_COPY_DEST)]);
            list.CopyResource(output,&self.opaque);
            list.ResourceBarrier(&[transition(output,D3D12_RESOURCE_STATE_COPY_DEST,WRITE),
                transition(&self.opaque,D3D12_RESOURCE_STATE_COPY_SOURCE,WRITE)]);
        }
        Ok(())
    }
    /// Only call after a successful queue submission and SDK generation.
    /// The initialization command precedes all future reads on that queue;
    /// no CPU fence wait is necessary, and failed recordings retry it.
    pub(crate) fn mark_inputs_submitted(&self){
        if !self.inputs_submitted.swap(true,Ordering::AcqRel){
            tracing::info!("shadPS4 FG: immutable zero inputs initialized; compact RGB history active");
        }
    }
    /// Caller checks the exact submission fence before mapping and before
    /// another generation is recorded. This is optional telemetry/history
    /// reset; not a prerequisite to display the queue-ordered output.
    pub(crate) fn scene_cut(&self)->Option<bool>{
        let mut data=std::ptr::null_mut();
        let read=D3D12_RANGE{Begin:0,End:4};
        unsafe{
            if self.readback.Map(0,Some(&read),Some(&mut data)).is_err()||data.is_null(){return None;}
            let cut=data.cast::<u32>().read_unaligned()!=0;
            self.readback.Unmap(0,Some(&D3D12_RANGE{Begin:0,End:0}));
            Some(cut)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn shad_fg_signature_extent(){
        assert_eq!(signature_size([1920,1080]),[30,16]);
        assert_eq!(signature_size([3840,2160]),[30,16]);
        assert_eq!(signature_size([1,1]),[1,1]);
    }
    #[test] fn shad_fg_invalid_intervals_and_hdr_are_rejected(){
        for n in [0.0,1.99,80.01,1000.0,f32::NAN,f32::INFINITY]{assert!(!interval_valid(n));}
        for n in [2.0,16.7,40.0,80.0]{assert!(interval_valid(n));}
        assert!(supported_format(DXGI_FORMAT_R8G8B8A8_UNORM));
        assert!(!supported_format(DXGI_FORMAT_R16G16B16A16_FLOAT));
    }
}
