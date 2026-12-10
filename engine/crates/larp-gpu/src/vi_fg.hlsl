// SPDX-License-Identifier: GPL-3.0-or-later
// D3D12 adaptation of shadPS4 FrameGenerator's zero inputs, scene-cut
// signature and opaque presentation. Original revision: 40db8606767f442a.
cbuffer Params : register(b0) {
    uint2 size;
    uint2 signatureSize;
    uint resetHistory;
};
Texture2D<float4> currentColor : register(t0);
Texture2D<float4> rawGenerated : register(t1);
RWTexture2D<float> zeroDepth : register(u0);
RWTexture2D<float2> zeroMotion : register(u1);
RWBuffer<uint> cutResult : register(u2);
RWTexture2D<float4> opaqueGenerated : register(u3);
// Each lane owns its history cells. Store the exact 4x4 RGB sum,
// not a reduced-precision or differently filtered previous texture.
RWStructuredBuffer<float4> signatureHistory : register(u4);
SamplerState linearClamp : register(s0);

[numthreads(8,8,1)]
void clear_inputs(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    zeroDepth[id.xy] = 0.0;
    zeroMotion[id.xy] = float2(0,0);
}

// Small, averaged RGB signature. The original Vulkan implementation reduces
// to a width <=48 then compares mean normalized absolute RGB difference
// against 0.08. This D3D12 adaptation samples a 4x4 grid per signature cell;
// it uses no title motion vectors and no CPU/GPU synchronous readback.
groupshared float differences[256];
[numthreads(256,1,1)]
void scene_cut(uint3 id : SV_GroupThreadID) {
    uint lane = id.x;
    // A reset still seeds every cell before any subsequent frame reads it.
    uint count = signatureSize.x * signatureSize.y;
    float sum = 0.0;
    for (uint n = lane; n < count; n += 256) {
        uint2 cell = uint2(n % signatureSize.x, n / signatureSize.x);
        float3 b = 0;
        [unroll] for (uint y=0;y<4;y++) {
            [unroll] for (uint x=0;x<4;x++) {
                float2 uv = (float2(cell) + (float2(x,y)+0.5)/4.0)/float2(signatureSize);
                b += currentColor.SampleLevel(linearClamp,uv,0).rgb;
            }
        }
        [branch] if (resetHistory == 0) {
            float3 a = signatureHistory[n].rgb;
            sum += dot(abs(a-b), float3(1,1,1)) / (16.0*3.0);
        }
        signatureHistory[n] = float4(b,0);
    }
    differences[lane] = sum;
    GroupMemoryBarrierWithGroupSync();
    [unroll] for (uint step=128;step>0;step>>=1) {
        if (lane<step) differences[lane] += differences[lane+step];
        GroupMemoryBarrierWithGroupSync();
    }
    if (lane==0) cutResult[0] = resetHistory != 0 || differences[0] > 0.08*float(count) ? 1 : 0;
}

[numthreads(8,8,1)]
void opaque(uint3 id : SV_DispatchThreadID) {
    if (any(id.xy >= size)) return;
    // Scene-cut rejection belongs on the GPU, not on a CPU fence deadline.
    // The flag was written by scene_cut on this same command list and is
    // ordered by the COPY_SOURCE transition in vi_fg.rs. For an abrupt
    // cut, choose a real image, never cross-blend two unrelated scenes.
    // Alpha in the FSR output is an inpainting weight, not opacity.
    float3 rgb;
    if (cutResult[0] != 0) {
        rgb = currentColor.Load(int3(id.xy,0)).rgb;
    } else {
        rgb = rawGenerated.Load(int3(id.xy,0)).rgb;
    }
    opaqueGenerated[id.xy] = float4(rgb,1);
}
