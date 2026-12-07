#include <windows.h>
#include <d3d12.h>
#include <dxgi1_6.h>
#include <wrl/client.h>
#include <fstream>
#include <iostream>
#include <vector>
#include <array>
#include <stdexcept>
#include <cstring>
#include <cstdint>
using Microsoft::WRL::ComPtr;
static void check(HRESULT h){if(FAILED(h)){std::cerr<<"HRESULT "<<std::hex<<(unsigned)h<<std::endl;throw std::runtime_error("D3D12 failure");}}
static const UINT W=32,H=16,PITCH=256;
using Pixel=std::array<uint8_t,4>;
static D3D12_RESOURCE_DESC desc(DXGI_FORMAT fmt,D3D12_RESOURCE_FLAGS flags){D3D12_RESOURCE_DESC d{};d.Dimension=D3D12_RESOURCE_DIMENSION_TEXTURE2D;d.Width=W;d.Height=H;d.DepthOrArraySize=1;d.MipLevels=1;d.Format=fmt;d.SampleDesc.Count=1;d.Flags=flags;return d;}
static D3D12_RESOURCE_DESC buf(UINT64 n,D3D12_RESOURCE_FLAGS flags){D3D12_RESOURCE_DESC d{};d.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;d.Width=n;d.Height=1;d.DepthOrArraySize=1;d.MipLevels=1;d.SampleDesc.Count=1;d.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;d.Flags=flags;return d;}
static ComPtr<ID3D12Resource> resource(ID3D12Device* dev,D3D12_RESOURCE_DESC d,D3D12_HEAP_TYPE type,D3D12_RESOURCE_STATES state){ComPtr<ID3D12Resource> r;D3D12_HEAP_PROPERTIES h{};h.Type=type;h.CreationNodeMask=h.VisibleNodeMask=1;check(dev->CreateCommittedResource(&h,D3D12_HEAP_FLAG_NONE,&d,state,nullptr,IID_PPV_ARGS(&r)));return r;}
static void transition(ID3D12GraphicsCommandList* l,ID3D12Resource* r,D3D12_RESOURCE_STATES a,D3D12_RESOURCE_STATES b){D3D12_RESOURCE_BARRIER x{};x.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION;x.Transition.pResource=r;x.Transition.StateBefore=a;x.Transition.StateAfter=b;x.Transition.Subresource=D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES;l->ResourceBarrier(1,&x);}
static D3D12_TEXTURE_COPY_LOCATION sub(ID3D12Resource* r){D3D12_TEXTURE_COPY_LOCATION l{};l.pResource=r;l.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX;return l;}
static D3D12_TEXTURE_COPY_LOCATION footprint(ID3D12Resource* r){D3D12_TEXTURE_COPY_LOCATION l{};l.pResource=r;l.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;l.PlacedFootprint.Footprint={DXGI_FORMAT_R8G8B8A8_UNORM,W,H,1,PITCH};return l;}
static ComPtr<ID3D12Resource> upload(ID3D12Device* dev,ID3D12GraphicsCommandList* list,ID3D12Resource* tex,Pixel p){auto u=resource(dev,buf(PITCH*H,D3D12_RESOURCE_FLAG_NONE),D3D12_HEAP_TYPE_UPLOAD,D3D12_RESOURCE_STATE_GENERIC_READ);void* dst=nullptr;D3D12_RANGE no{0,0};check(u->Map(0,&no,&dst));std::memset(dst,0,PITCH*H);for(UINT y=0;y<H;y++)for(UINT x=0;x<W;x++)std::memcpy((uint8_t*)dst+y*PITCH+x*4,p.data(),4);u->Unmap(0,nullptr);auto a=sub(tex),b=footprint(u.Get());list->CopyTextureRegion(&a,0,0,0,&b,nullptr);transition(list,tex,D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);return u;}
static std::vector<char> readFile(const char* path){std::ifstream f(path,std::ios::binary);if(!f)throw std::runtime_error(path);return std::vector<char>((std::istreambuf_iterator<char>(f)),{});}
static ComPtr<ID3D12PipelineState> makePSO(ID3D12Device* d,ID3D12RootSignature* r,const char* path){auto code=readFile(path);D3D12_COMPUTE_PIPELINE_STATE_DESC p{};p.pRootSignature=r;p.CS={code.data(),code.size()};ComPtr<ID3D12PipelineState> out;check(d->CreateComputePipelineState(&p,IID_PPV_ARGS(&out)));return out;}
int main(){
 try{
  ComPtr<IDXGIFactory4> f;check(CreateDXGIFactory1(IID_PPV_ARGS(&f)));
  ComPtr<IDXGIAdapter> warp;check(f->EnumWarpAdapter(IID_PPV_ARGS(&warp)));
  ComPtr<ID3D12Device> d;check(D3D12CreateDevice(warp.Get(),D3D_FEATURE_LEVEL_11_0,IID_PPV_ARGS(&d)));
  ComPtr<ID3D12CommandQueue> queue;D3D12_COMMAND_QUEUE_DESC q{};q.Type=D3D12_COMMAND_LIST_TYPE_DIRECT;check(d->CreateCommandQueue(&q,IID_PPV_ARGS(&queue)));
  D3D12_DESCRIPTOR_RANGE ranges[2]{};ranges[0]={D3D12_DESCRIPTOR_RANGE_TYPE_SRV,2,0,0,0};ranges[1]={D3D12_DESCRIPTOR_RANGE_TYPE_UAV,5,0,0,2};
  D3D12_ROOT_PARAMETER params[2]{};params[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;params[0].Constants={0,0,5};params[0].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
  params[1].ParameterType=D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;params[1].DescriptorTable={2,ranges};params[1].ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
  D3D12_STATIC_SAMPLER_DESC sampler{};sampler.Filter=D3D12_FILTER_MIN_MAG_MIP_LINEAR;sampler.AddressU=sampler.AddressV=sampler.AddressW=D3D12_TEXTURE_ADDRESS_MODE_CLAMP;sampler.ComparisonFunc=D3D12_COMPARISON_FUNC_NEVER;sampler.MaxLOD=D3D12_FLOAT32_MAX;sampler.ShaderVisibility=D3D12_SHADER_VISIBILITY_ALL;
  D3D12_ROOT_SIGNATURE_DESC rd{2,params,1,&sampler,D3D12_ROOT_SIGNATURE_FLAG_NONE};ComPtr<ID3DBlob> sig,err;check(D3D12SerializeRootSignature(&rd,D3D_ROOT_SIGNATURE_VERSION_1,&sig,&err));
  ComPtr<ID3D12RootSignature> root;check(d->CreateRootSignature(0,sig->GetBufferPointer(),sig->GetBufferSize(),IID_PPV_ARGS(&root)));
  auto clear=makePSO(d.Get(),root.Get(),"clear_inputs.cso"),scene=makePSO(d.Get(),root.Get(),"scene_cut.cso"),opaque=makePSO(d.Get(),root.Get(),"opaque.cso");
  ComPtr<ID3D12Fence> fence;check(d->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence)));HANDLE evt=CreateEventW(nullptr,FALSE,FALSE,nullptr);if(!evt)throw std::runtime_error("event");
  struct Case{const char* name;Pixel cur,prev,raw;UINT reset;UINT cut;Pixel expected;};
  std::array<Case,5> cases{{
   {"same_scene",{32,32,32,255},{32,32,32,255},{10,80,150,0},0,0,{10,80,150,255}},
   {"large_cut",{32,32,32,255},{224,224,224,255},{10,80,150,0},0,1,{32,32,32,255}},
   {"explicit_reset",{32,32,32,255},{32,32,32,255},{10,80,150,0},1,1,{32,32,32,255}},
   {"below_threshold",{32,32,32,255},{51,51,51,255},{10,80,150,0},0,0,{10,80,150,255}},
   {"above_threshold",{32,32,32,255},{53,53,53,255},{10,80,150,0},0,1,{32,32,32,255}}
  }};
  UINT64 serial=0;
  for(const auto& t:cases){
   ComPtr<ID3D12CommandAllocator> alloc;check(d->CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT,IID_PPV_ARGS(&alloc)));
   ComPtr<ID3D12GraphicsCommandList> list;check(d->CreateCommandList(0,D3D12_COMMAND_LIST_TYPE_DIRECT,alloc.Get(),nullptr,IID_PPV_ARGS(&list)));
   std::array<ComPtr<ID3D12Resource>,3> tex,up;
   for(UINT i=0;i<3;i++){tex[i]=resource(d.Get(),desc(DXGI_FORMAT_R8G8B8A8_UNORM,D3D12_RESOURCE_FLAG_NONE),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_COPY_DEST);up[i]=upload(d.Get(),list.Get(),tex[i].Get(),i==0?t.cur:i==1?t.prev:t.raw);}
   auto depth=resource(d.Get(),desc(DXGI_FORMAT_R32_FLOAT,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
   auto mv=resource(d.Get(),desc(DXGI_FORMAT_R16G16_FLOAT,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
   auto flag=resource(d.Get(),buf(4,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
   auto out=resource(d.Get(),desc(DXGI_FORMAT_R8G8B8A8_UNORM,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
   auto read=resource(d.Get(),buf(PITCH*H+4,D3D12_RESOURCE_FLAG_NONE),D3D12_HEAP_TYPE_READBACK,D3D12_RESOURCE_STATE_COPY_DEST);
   const UINT cells=(W/2)*(H/2);
   auto history=resource(d.Get(),buf(UINT64(cells)*16,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),D3D12_HEAP_TYPE_DEFAULT,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
   std::array<ComPtr<ID3D12DescriptorHeap>,2> heaps;
   for(UINT h=0;h<2;h++){
    D3D12_DESCRIPTOR_HEAP_DESC hd{D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,7,D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,0};
    check(d->CreateDescriptorHeap(&hd,IID_PPV_ARGS(&heaps[h])));
    auto base=heaps[h]->GetCPUDescriptorHandleForHeapStart();auto step=d->GetDescriptorHandleIncrementSize(hd.Type);auto at=[&](UINT i){return D3D12_CPU_DESCRIPTOR_HANDLE{base.ptr+step*i};};
    for(UINT i=0;i<2;i++){
      D3D12_SHADER_RESOURCE_VIEW_DESC sd{};sd.Format=DXGI_FORMAT_R8G8B8A8_UNORM;sd.ViewDimension=D3D12_SRV_DIMENSION_TEXTURE2D;sd.Shader4ComponentMapping=D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;sd.Texture2D.MipLevels=1;
      d->CreateShaderResourceView(tex[i==0?(h==0?1:0):2].Get(),&sd,at(i));
    }
    auto uav=[&](ID3D12Resource* r,DXGI_FORMAT fmt,UINT i){D3D12_UNORDERED_ACCESS_VIEW_DESC ud{};ud.Format=fmt;ud.ViewDimension=D3D12_UAV_DIMENSION_TEXTURE2D;d->CreateUnorderedAccessView(r,nullptr,&ud,at(i));};
    uav(depth.Get(),DXGI_FORMAT_R32_FLOAT,2);uav(mv.Get(),DXGI_FORMAT_R16G16_FLOAT,3);uav(out.Get(),DXGI_FORMAT_R8G8B8A8_UNORM,5);
    D3D12_UNORDERED_ACCESS_VIEW_DESC ud{};ud.Format=DXGI_FORMAT_R32_UINT;ud.ViewDimension=D3D12_UAV_DIMENSION_BUFFER;ud.Buffer.NumElements=1;d->CreateUnorderedAccessView(flag.Get(),nullptr,&ud,at(4));
    D3D12_UNORDERED_ACCESS_VIEW_DESC hist{};hist.Format=DXGI_FORMAT_UNKNOWN;hist.ViewDimension=D3D12_UAV_DIMENSION_BUFFER;hist.Buffer.NumElements=cells;hist.Buffer.StructureByteStride=16;
    d->CreateUnorderedAccessView(history.Get(),nullptr,&hist,at(6));
   }
   auto bind=[&](UINT h,UINT reset){
     ID3D12DescriptorHeap* listHeaps[]={heaps[h].Get()};
     list->SetDescriptorHeaps(1,listHeaps);list->SetComputeRootSignature(root.Get());
     UINT args[]={W,H,W/2,H/2,reset};list->SetComputeRoot32BitConstants(0,5,args,0);
     list->SetComputeRootDescriptorTable(1,heaps[h]->GetGPUDescriptorHandleForHeapStart());
   };
   auto orderUav=[&](ID3D12Resource* resource){
     D3D12_RESOURCE_BARRIER b{};b.Type=D3D12_RESOURCE_BARRIER_TYPE_UAV;b.UAV.pResource=resource;list->ResourceBarrier(1,&b);
   };
   // First real frame: initialize read-only inputs once and seed history.
   bind(0,1);
   list->SetPipelineState(clear.Get());list->Dispatch(W/8,H/8,1);
   transition(list.Get(),depth.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
   transition(list.Get(),mv.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE);
   list->SetPipelineState(scene.Get());list->Dispatch(1,1,1);
   orderUav(history.Get());orderUav(flag.Get());
   // Second real frame: reuse zeros; never clear or recopy previous color.
   bind(1,t.reset);list->SetPipelineState(scene.Get());list->Dispatch(1,1,1);
   orderUav(history.Get());
   transition(list.Get(),flag.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COPY_SOURCE);
   list->CopyBufferRegion(read.Get(),PITCH*H,flag.Get(),0,4);
   transition(list.Get(),flag.Get(),D3D12_RESOURCE_STATE_COPY_SOURCE,D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
   list->SetPipelineState(opaque.Get());list->Dispatch(W/8,H/8,1);
   transition(list.Get(),out.Get(),D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COPY_SOURCE);
   auto dest=footprint(read.Get()),source=sub(out.Get());list->CopyTextureRegion(&dest,0,0,0,&source,nullptr);
   check(list->Close());ID3D12CommandList* lists[]={list.Get()};queue->ExecuteCommandLists(1,lists);check(queue->Signal(fence.Get(),++serial));check(fence->SetEventOnCompletion(serial,evt));if(WaitForSingleObject(evt,10000)!=WAIT_OBJECT_0)throw std::runtime_error("WARP timeout");
   D3D12_RANGE rr{0,PITCH*H+4};void* ptr=nullptr;check(read->Map(0,&rr,&ptr));UINT cut=0;std::memcpy(&cut,(uint8_t*)ptr+PITCH*H,4);
   bool ok=(cut==t.cut);for(UINT y=0;y<H;y++)for(UINT x=0;x<W;x++)if(std::memcmp((uint8_t*)ptr+y*PITCH+x*4,t.expected.data(),4))ok=false;
   read->Unmap(0,nullptr);
   std::cout<<(ok?"PASS ":"FAIL ")<<t.name<<" flag="<<cut<<" pixels="<<(W*H)<<"\n";
   if(!ok)throw std::runtime_error("Wrong output color or scene flag");
  }
  CloseHandle(evt);std::cout<<"WARP_COMPACT_HISTORY_TESTS_OK 5 sequential cases (software adapter; not FSR SDK gameplay)\n";return 0;
 }catch(const std::exception& e){std::cerr<<e.what()<<std::endl;return 1;}
}
