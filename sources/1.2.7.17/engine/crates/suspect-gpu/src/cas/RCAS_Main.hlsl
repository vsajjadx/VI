// AMD FidelityFX RCAS (Robust Contrast Adaptive Sharpening) with single-pixel
// denoise damping and analytical anti-ringing lobe bounds, sharpen-only compute
// pass for DLSS's picture, in SDR [0, 1] and in linear scene-referred HDR.

cbuffer RcasConfig : register(b0)
{
    uint kWidth;
    uint kHeight;
    float kSharpness;
    uint kHdrMode;
};

Texture2D<float4> in_texture : register(t0);
RWTexture2D<float4> out_texture : register(u0);

static const float RCAS_FP16_MAX = 65504.0f;

float3 RcasSanitize(float3 c)
{
    return float3(
        (c.r > 0.0f) ? min(c.r, RCAS_FP16_MAX) : 0.0f,
        (c.g > 0.0f) ? min(c.g, RCAS_FP16_MAX) : 0.0f,
        (c.b > 0.0f) ? min(c.b, RCAS_FP16_MAX) : 0.0f
    );
}

float RcasMax3(float3 v)
{
    return max(v.r, max(v.g, v.b));
}

// HDR: the full finite FP16 range into [0, 1), hue kept, with a square root
// response near black, so that no highlight headroom is lost to an asymptote.
float3 RcasToWork(float3 c)
{
#if RCAS_HDR_MODE == 1
    float m = RcasMax3(c);
    float tm = sqrt(log2(1.0f + m) * (1.0f / 16.0f));
    return (m > 0.0f) ? c * (tm / m) : float3(0.0f, 0.0f, 0.0f);
#else
    return saturate(c);
#endif
}

float3 RcasFromWork(float3 t, float maxLinear)
{
#if RCAS_HDR_MODE == 1
    t = max(t, 0.0f);
    float tm = RcasMax3(t);
    if (tm <= 1e-7f)
    {
        return float3(0.0f, 0.0f, 0.0f);
    }
    float u = min(tm, 1.0f);
    float m = exp2(u * u * 16.0f) - 1.0f;
    // Overshoot is limited both locally and at the FP16 storage boundary.
    m = min(m, maxLinear * 1.25f + 0.25f);
    m = min(m, RCAS_FP16_MAX);
    return t * (m / tm);
#else
    return saturate(t);
#endif
}

float RcasLuma(float3 c)
{
    return 0.25f * c.r + 0.5f * c.g + 0.25f * c.b;
}

float3 RcasFilter(float3 b, float3 d, float3 e, float3 f, float3 h, float s)
{
    float bL = RcasLuma(b);
    float dL = RcasLuma(d);
    float eL = RcasLuma(e);
    float fL = RcasLuma(f);
    float hL = RcasLuma(h);

    float nz = 0.25f * (bL + dL + fL + hL) - eL;
    float maxL = max(max(max(bL, dL), max(fL, hL)), eL);
    float minL = min(min(min(bL, dL), min(fL, hL)), eL);
    nz = saturate(abs(nz) * rcp(max(maxL - minL, 1e-5f)));
    nz = -0.5f * nz + 1.0f;

    float3 mn4 = min(min(b, d), min(f, h));
    float3 mx4 = max(max(b, d), max(f, h));

    float3 hitMin = min(mn4, e) * rcp(max(4.0f * mx4, 1e-5f));
    float3 hitMax = (1.0f - max(mx4, e)) * rcp(min(4.0f * mn4 - 4.0f, -1e-5f));
    float3 lobeRGB = max(-hitMin, hitMax);

    // RCAS limit: 0.25 - 1/16 = 0.1875.
    float lobe = max(-0.1875f, min(RcasMax3(lobeRGB), 0.0f)) * s * nz;
    return (lobe * (b + d + f + h) + e) * rcp(4.0f * lobe + 1.0f);
}

[numthreads(8, 8, 1)]
void main(uint3 dispatchThreadId : SV_DispatchThreadID)
{
    if (dispatchThreadId.x >= kWidth || dispatchThreadId.y >= kHeight)
    {
        return;
    }

    int2 pos = int2(dispatchThreadId.xy);
    int2 maxCoord = int2((int)kWidth - 1, (int)kHeight - 1);

    //   b
    // d e f
    //   h
    float4 centerRaw = in_texture.Load(int3(pos, 0));
    float3 b = RcasSanitize(in_texture.Load(int3(max(pos + int2(0, -1), 0), 0)).rgb);
    float3 d = RcasSanitize(in_texture.Load(int3(max(pos + int2(-1, 0), 0), 0)).rgb);
    float3 e = RcasSanitize(centerRaw.rgb);
    float3 f = RcasSanitize(in_texture.Load(int3(min(pos + int2(1, 0), maxCoord), 0)).rgb);
    float3 h = RcasSanitize(in_texture.Load(int3(min(pos + int2(0, 1), maxCoord), 0)).rgb);

    float maxLinear = max(max(max(RcasMax3(b), RcasMax3(d)), max(RcasMax3(f), RcasMax3(h))), RcasMax3(e));
    float3 outWork = RcasFilter(RcasToWork(b), RcasToWork(d), RcasToWork(e), RcasToWork(f), RcasToWork(h), saturate(kSharpness));

    out_texture[pos] = float4(RcasFromWork(outWork, maxLinear), centerRaw.a);
}
