// SPDX-License-Identifier: GPL-3.0-or-later
// Standalone synthetic D3D12 software test. No game files or GPU driver calls.
#include <windows.h>
#include <d3d12.h>
#include <dxgi1_4.h>
#include <wrl/client.h>
#include <cstdio>
#include <cstdint>
#include <vector>
#include <fstream>
#include <stdexcept>
#include <cstring>
#include <cfloat>
using Microsoft::WRL::ComPtr;
static void check(HRESULT hr,const char* s){if(FAILED(hr)){std::printf("FAIL %s HRESULT=%08lx\n",s,(unsigned long)hr);throw std::runtime_error(s);}}
#define CK(x) check((x),#x)
static D3D12_RESOURCE_DESC tex(DXGI_FORMAT f,D3D12_RESOURCE_FLAGS flags){D3D12_RESOURCE_DESC d{};d.Dimension=D3D12_RESOURCE_DIMENSION_TEXTURE2D;d.Width=8;d.Height=8;d.DepthOrArraySize=1;d.MipLevels=1;d.Format=f;d.SampleDesc.Count=1;d.Flags=flags;return d;}
static D3D12_RESOURCE_DESC buf(UINT64 n,D3D12_RESOURCE_FLAGS flags=D3D12_RESOURCE_FLAG_NONE){D3D12_RESOURCE_DESC d{};d.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;d.Width=n;d.Height=1;d.DepthOrArraySize=1;d.MipLevels=1;d.SampleDesc.Count=1;d.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;d.Flags=flags;return d;}
static ComPtr<ID3D12Resource> res(ID3D12Device* d,D3D12_HEAP_TYPE type,D3D12_RESOURCE_DESC desc,D3D12_RESOURCE_STATES state){
 D3D12_HEAP_PROPERTIES h{};h.Type=type;h.CreationNodeMask=1;h.VisibleNodeMask=1;
 ComPtr<ID3D12Resource> r;CK(d->CreateCommittedResource(&h,D3D12_HEAP_FLAG_NONE,&desc,state,nullptr,IID_PPV_ARGS(&r)));return r;
}
static void trans(ID3D12GraphicsCommandList* l,ID3D12Resource* r,D3D12_RESOURCE_STATES a,D3D12_RESOURCE_STATES b){
 D3D12_RESOURCE_BARRIER x{};x.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;x.Transition={r,D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,a,b};l->ResourceBarrier(1,&x);
}
static D3D12_TEXTURE_COPY_LOCATION loc(ID3D12Resource* r,UINT64 off,bool placed){
 D3D12_TEXTURE_COPY_LOCATION x{};x.pResource=r;
 if(placed){x.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;x.PlacedFootprint.Offset=off;x.PlacedFootprint.Footprint={DXGI_FORMAT_R8G8B8A8_UNORM,8,8,1,256};}
 else{x.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;x.SubresourceIndex=0;}
 return x;
}
static std::vector<char> code(const char* p){std::ifstream f(p,std::ios::binary);if(!f)throw std::runtime_error(p);return {std::istreambuf_iterator<char>(f),std::istreambuf_iterator<char>()};}
int main(){try{
 ComPtr<IDXGIFactory4> factory;CK(CreateDXGIFactory1(IID_PPV_ARGS(&factory)));
 ComPtr<IDXGIAdapter> warp;CK(factory->EnumWarpAdapter(IID_PPV_ARGS(&warp)));
 ComPtr<ID3D12Device> d;CK(D3D12CreateDevice(warp.Get(),D3D_FEATURE_LEVEL_11_0,IID_PPV_ARGS(&d)));
 std::puts("WARP software adapter, no physical GPU context");
 D3D12_COMMAND_QUEUE_DESC qd{};qd.Type=D3D12_COMMAND_LIST_TYPE_DIRECT;
 ComPtr<ID3D12CommandQueue> q;CK(d->CreateCommandQueue(&qd,IID_PPV_ARGS(&q)));
 ComPtr<ID3D12Fence> fence;CK(d->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)));
 HANDLE event=CreateEventW(nullptr,FALSE,FALSE,nullptr);if(!event)throw std::runtime_error("event");
 D3D12_DESCRIPTOR_RANGE ranges[]={{D3D12_DESCRIPTOR_RANGE_TYPE_SRV,3,0,0,0},{D3D12_DESCRIPTOR_RANGE_TYPE_UAV,4,0,0,3}};
 D3D12_ROOT_PARAMETER params[2]{};params[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;params[0].Constants={0,0,5};params[0].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
 params[1].ParameterType=D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;params[1].DescriptorTable={2,ranges};params[1].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
 D3D12_STATIC_SAMPLER_DESC samp{};samp.Filter=D3D12_FILTER_MIN_MAG_MIP_LINEAR;samp.AddressU=samp.AddressV=samp.AddressW=D3D12_TEXTURE_ADDRESS_MODE_CLAMP;samp.ComparisonFunc=D3D12_COMPARISON_FUNC_NEVER;samp.MaxAnisotropy=1;samp.MaxLOD=FLT_MAX;samp.ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
 D3D12_ROOT_SIGNATURE_DESC rd{2,params,1,&samp,D3D12_ROOT_SIGNATURE_FLAG_NONE};
 ComPtr<ID3DBlob> blob,errors;CK(D3D12SerializeRootSignature(&rd,D3D_ROOT_SIGNATURE_VERSION_1,&blob,&errors));
 ComPtr<ID3D12RootSignature> root;CK(d->CreateRootSignature(0,blob->GetBufferPointer(),blob->GetBufferSize(),IID_PPV_ARGS(&root)));
 auto pipeline=[&](const char* path){auto c=code(path);D3D12_COMPUTE_PIPELINE_STATE_DESC p{};p.pRootSignature=root.Get();p.CS={c.data(),c.size()};ComPtr<ID3D12PipelineState> r;CK(d->CreateComputePipelineState(&p,IID_PPV_ARGS(&r)));return r;};
 auto cut=pipeline("scene_cut.cso"),opaque=pipeline("opaque.cso");
 struct Case{const char* label;unsigned char a,b;UINT reset,expected_cut;unsigned char expected_color;};
 const Case cases[]={{"identical",80,80,0,0,173},{"below_threshold",20,40,0,0,173},{"above_threshold",20,41,0,1,41},{"hard_cut",0,255,0,1,255},{"reset",70,70,1,1,70}};
 UINT64 signal=0;
 for(auto t:cases){
  auto read=D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,write=D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
  auto current=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,tex(DXGI_FORMAT_R8G8B8A8_UNORM,D3D12_RESOURCE_FLAG_NONE),D3D12_RESOURCE_STATE_COPY_DEST);
  auto previous=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,tex(DXGI_FORMAT_R8G8B8A8_UNORM,D3D12_RESOURCE_FLAG_NONE),D3D12_RESOURCE_STATE_COPY_DEST);
  auto raw=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,tex(DXGI_FORMAT_R8G8B8A8_UNORM,D3D12_RESOURCE_FLAG_NONE),D3D12_RESOURCE_STATE_COPY_DEST);
  auto dep=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,tex(DXGI_FORMAT_R32_FLOAT,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),write);
  auto mv=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,tex(DXGI_FORMAT_R16G16_FLOAT,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),write);
  auto flag=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,buf(4,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),write);
  auto out=res(d.Get(),D3D12_HEAP_TYPE_DEFAULT,tex(DXGI_FORMAT_R8G8B8A8_UNORM,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),write);
  auto upload=res(d.Get(),D3D12_HEAP_TYPE_UPLOAD,buf(6144),D3D12_RESOURCE_STATE_GENERIC_READ);
  auto result=res(d.Get(),D3D12_HEAP_TYPE_READBACK,buf(2560),D3D12_RESOURCE_STATE_COPY_DEST);
  unsigned char* ptr=nullptr;D3D12_RANGE no_read{0,0};CK(upload->Map(0,&no_read,(void**)&ptr));
  std::memset(ptr,0,6144);unsigned char values[3]={t.b,t.a,173};
  for(UINT k=0;k<3;k++)for(UINT y=0;y<8;y++)for(UINT x=0;x<8;x++){auto p=ptr+k*2048+y*256+x*4;p[0]=p[1]=p[2]=values[k];p[3]=9;}
  upload->Unmap(0,nullptr);
  D3D12_DESCRIPTOR_HEAP_DESC hd{};hd.Type=D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV;hd.NumDescriptors=7;hd.Flags=D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE;
  ComPtr<ID3D12DescriptorHeap> heap;CK(d->CreateDescriptorHeap(&hd,IID_PPV_ARGS(&heap)));
  auto start=heap->GetCPUDescriptorHandleForHeapStart();UINT step=d->GetDescriptorHandleIncrementSize(hd.Type);
  auto at=[&](UINT i){return D3D12_CPU_DESCRIPTOR_HANDLE{start.ptr+(SIZE_T)i*step};};
  D3D12_SHADER_RESOURCE_VIEW_DESC srv{};srv.Format=DXGI_FORMAT_R8G8B8A8_UNORM;srv.ViewDimension=D3D12_SRV_DIMENSION_TEXTURE2D;srv.Shader4ComponentMapping=D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;srv.Texture2D.MipLevels=1;
  ID3D12Resource* inputs[]={current.Get(),previous.Get(),raw.Get()};
  for(UINT i=0;i<3;i++)d->CreateShaderResourceView(inputs[i],&srv,at(i));
  D3D12_UNORDERED_ACCESS_VIEW_DESC uav{};uav.ViewDimension=D3D12_UAV_DIMENSION_TEXTURE2D;uav.Format=DXGI_FORMAT_R32_FLOAT;d->CreateUnorderedAccessView(dep.Get(),nullptr,&uav,at(3));uav.Format=DXGI_FORMAT_R16G16_FLOAT;d->CreateUnorderedAccessView(mv.Get(),nullptr,&uav,at(4));
  uav={};uav.ViewDimension=D3D12_UAV_DIMENSION_BUFFER;uav.Format=DXGI_FORMAT_R32_UINT;uav.Buffer.NumElements=1;d->CreateUnorderedAccessView(flag.Get(),nullptr,&uav,at(5));
  uav={};uav.ViewDimension=D3D12_UAV_DIMENSION_TEXTURE2D;uav.Format=DXGI_FORMAT_R8G8B8A8_UNORM;d->CreateUnorderedAccessView(out.Get(),nullptr,&uav,at(6));
  ComPtr<ID3D12CommandAllocator> ca;CK(d->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&ca)));
  ComPtr<ID3D12GraphicsCommandList> list;CK(d->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,ca.Get(),nullptr,IID_PPV_ARGS(&list)));
  for(UINT i=0;i<3;i++){auto dst=loc(inputs[i],0,false),src=loc(upload.Get(),i*2048,true);list->CopyTextureRegion(&dst,0,0,0,&src,nullptr);trans(list.Get(),inputs[i],D3D12_RESOURCE_STATE_COPY_DEST,read);}
  ID3D12DescriptorHeap* heaps[]={heap.Get()};list->SetDescriptorHeaps(1,heaps);list->SetComputeRootSignature(root.Get());UINT constants[]={8,8,2,2,t.reset};list->SetComputeRoot32BitConstants(0,5,constants,0);list->SetComputeRootDescriptorTable(1,heap->GetGPUDescriptorHandleForHeapStart());
  list->SetPipelineState(cut.Get());list->Dispatch(1,1,1);trans(list.Get(),flag.Get(),write,D3D12_RESOURCE_STATE_COPY_SOURCE);list->CopyBufferRegion(result.Get(),0,flag.Get(),0,4);trans(list.Get(),flag.Get(),D3D12_RESOURCE_STATE_COPY_SOURCE,write);
  list->SetPipelineState(opaque.Get());list->Dispatch(1,1,1);trans(list.Get(),out.Get(),write,D3D12_RESOURCE_STATE_COPY_SOURCE);auto dest=loc(result.Get(),512,true),source=loc(out.Get(),0,false);list->CopyTextureRegion(&dest,0,0,0,&source,nullptr);
  CK(list->Close());ID3D12CommandList* lists[]={list.Get()};q->ExecuteCommandLists(1,lists);CK(q->Signal(fence.Get(),++signal));CK(fence->SetEventOnCompletion(signal,event));if(WaitForSingleObject(event,5000)!=WAIT_OBJECT_0)throw std::runtime_error("WARP timeout");
  D3D12_RANGE range{0,2560};CK(result->Map(0,&range,(void**)&ptr));UINT got;std::memcpy(&got,ptr,4);bool ok=got==t.expected_cut;
  for(UINT y=0;y<8;y++)for(UINT x=0;x<8;x++){auto p=ptr+512+y*256+x*4;ok=ok&&p[0]==t.expected_color&&p[1]==t.expected_color&&p[2]==t.expected_color&&p[3]==255;}
  std::printf("%s %s cut=%u rgb=%u alpha=%u\n",ok?"PASS":"FAIL",t.label,got,ptr[512],ptr[515]);result->Unmap(0,&no_read);if(!ok)throw std::runtime_error(t.label);
 }
 CloseHandle(event);std::puts("WARP_SCENE_CUT_OPAQUE_5_PASS");return 0;
}catch(const std::exception& e){std::printf("ERROR %s\n",e.what());return 1;}}
