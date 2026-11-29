#define RS "RootConstants(b0, num32BitConstants=14), DescriptorTable(SRV(t0, numDescriptors=5), visibility=SHADER_VISIBILITY_PIXEL), StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_LINEAR, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP), StaticSampler(s1, filter=FILTER_MIN_MAG_MIP_POINT, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP)"

cbuffer Parameters : register(b0) {
    float2 motionScale;
    float2 motionJitter;
    float phase;
    float overlayWidth;
    uint hasOverlay;
    uint invertedDepth;
    uint encodeSrgb;
    uint quality;
    uint2 motionExtent;
    uint2 depthExtent;
};

Texture2D<float4> previousScene : register(t0);
Texture2D<float4> currentScene : register(t1);
Texture2D<float2> motionTexture : register(t2);
Texture2D<float> depthTexture : register(t3);
Texture2D<float4> overlayTexture : register(t4);
SamplerState linearClamp : register(s0);
SamplerState pointClamp : register(s1);

struct Vertex {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

[RootSignature(RS)]
Vertex vs(uint id : SV_VertexID) {
    Vertex v;
    v.uv = float2((id << 1) & 2, id & 2);
    v.position = float4(v.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return v;
}

bool inFrame(float2 uv) {
    return all(uv >= 0.0) && all(uv <= 1.0);
}

float2 flow(float2 uv, out bool valid) {
    float2 mv = motionTexture.SampleLevel(pointClamp, uv, 0) * motionScale - motionJitter;
    valid = !any(isnan(mv)) && !any(isinf(mv));
    return valid ? clamp(mv, -2.0, 2.0) : float2(0, 0);
}

float2 flow(float2 uv) {
    bool valid;
    return flow(uv, valid);
}

float4 blendLegacy(float2 uv) {
    // The title supplies current-to-previous motion. Solve for the current
    // position whose trajectory crosses this pixel at the requested phase.
    float2 currentUv = uv;
    float2 motion = flow(currentUv);
    float depth = depthTexture.SampleLevel(pointClamp, currentUv, 0);
    [unroll] for (uint step = 0; step < 2; ++step) {
        float2 candidate = uv - (1.0 - phase) * motion;
        float candidateDepth = depthTexture.SampleLevel(pointClamp, candidate, 0);
        float closer = invertedDepth != 0 ? candidateDepth - depth : depth - candidateDepth;
        // Keep the foreground vector when the refinement steps across a
        // depth discontinuity into the background.
        if (inFrame(candidate) && closer >= -0.005) {
            currentUv = candidate;
            depth = candidateDepth;
            motion = flow(candidate);
        }
    }

    float2 previousUv = currentUv + motion;
    float4 current = currentScene.SampleLevel(linearClamp, currentUv, 0);
    float4 previous = previousScene.SampleLevel(linearClamp, previousUv, 0);
    float disagreement = length(previous.rgb - current.rgb);
    float visible = inFrame(previousUv) ? 1.0 - smoothstep(0.18, 0.65, disagreement) : 0.0;
    return lerp(current, previous, (1.0 - phase) * visible);
}

uint2 guideTexel(float2 uv, uint2 extent) {
    return min(uint2(saturate(uv) * float2(extent)), extent - 1u);
}

float2 guideMotion(float2 uv) {
    return motionTexture.Load(int3(guideTexel(uv, motionExtent), 0)) * motionScale - motionJitter;
}

float nearDepth(float2 uv) {
    float depth = depthTexture.Load(int3(guideTexel(uv, depthExtent), 0));
    return invertedDepth != 0 ? depth : 1.0 - depth;
}

float4 resolveCurrent(float2 uv) {
    uint width, height;
    currentScene.GetDimensions(width, height);
    float2 size = float2(width, height);
    float2 motion = guideMotion(uv);
    float2 offset = (1.0 - phase) * motion;
    float2 projected = uv - offset;

    // Fast motion can expose pixels the current frame does not contain.
    // Keep the current silhouette there and use one color sample everywhere.
    float2 sampleUv = uv;
    [branch] if (inFrame(projected) && all(abs(offset * size) <= 6.0)) {
        float anchorDepth = nearDepth(uv);
        float sampleDepth = nearDepth(projected);
        float tolerance = max(0.04 * max(anchorDepth, sampleDepth), 0.00001);
        float2 residual = abs((projected - uv + (1.0 - phase) * guideMotion(projected)) * size);
        if (anchorDepth >= 0.0 && anchorDepth <= 1.0 &&
            sampleDepth >= 0.0 && sampleDepth <= 1.0 &&
            abs(anchorDepth - sampleDepth) <= tolerance && all(residual <= 0.75)) {
            sampleUv = projected;
        }
    }
    return currentScene.SampleLevel(linearClamp, sampleUv, 0);
}

[RootSignature(RS)]
float4 ps(Vertex v) : SV_Target {
    float4 scene;
    [branch] if ((quality & 1u) != 0) {
        scene = resolveCurrent(v.uv);
    } else {
        scene = blendLegacy(v.uv);
    }

    if (hasOverlay != 0) {
        float2 ui = v.uv;
        if (overlayWidth > 0.0)
            ui.x = (ui.x - 0.5) / overlayWidth + 0.5;
        if (inFrame(ui)) {
            float4 overlay = overlayTexture.SampleLevel(linearClamp, ui, 0);
            scene.rgb = saturate(overlay.rgb + scene.rgb * (1.0 - saturate(overlay.a)));
        }
    }
    if (encodeSrgb != 0) {
        float3 colour = saturate(scene.rgb);
        scene.rgb = colour <= 0.0031308 ? 12.92 * colour : 1.055 * pow(colour, 1.0 / 2.4) - 0.055;
    }
    return float4(scene.rgb, 1);
}
