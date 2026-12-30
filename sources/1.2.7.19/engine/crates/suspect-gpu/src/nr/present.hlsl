// DLSS 5 neural rendering's passes over the finished picture (`crate::nr::present`), compiled on demand (`cs_5_1`): the
// picture the model is shown, and its answer laid on the game's picture as a change of each channel.
//
// The game's exposure, tone mapping and colours are in this picture already, so that nothing has to be metered or
// guessed. The model works on sRGB codes: an SDR picture is that as it is; an HDR10 one (PQ over BT.2020) is brought to
// linear BT.709 with the game's paper white at 1, and its lights under 1 with their hue kept (x / sqrt(x^2 + 1) on the
// brightest channel). In linear light, per channel,
//
//     result = (original + K) * (given + K) / (shown + K) - K
//
// so that the lights and the detail the model did not see stay. Where it changed nothing the picture's own code is given
// back, and black stays black: the model answers it with one or two codes of 255, which in HDR10 is a grey that shows.
//
// The curve, the resolve and its limit in HDR10 are those of larp-more-better's pull requests 444 (dcastell1) and 704
// (LooNiEOG, typewordgorkem), after Deepy's custom build and Vodka, themselves after bangforyourbuck-sudo, somacoder,
// Git-Uzair, morphberry, Giuseppe Barchetta and Jx275. The rule that keeps the lights ([`keep_lights`]) is the Coroq
// contributors'. GPL-3.0-or-later.

cbuffer Params : register(b0) {
    uint g_lay;     // 0 down, 1 lay
    uint g_full_w;
    uint g_full_h;
    uint g_work_w;
    uint g_work_h;
    uint g_hdr10;   // the picture's codes are PQ over BT.2020; else sRGB's
    uint g_decoded; // the view of the picture has decoded its sRGB codes
    uint g_apart;   // lay: there is a picture without the interface to compare with
    float g_white;  // HDR10: the nits of the game's paper white
    float g_lights; // lay: the least of each channel of a light that is kept, as a part; 0 keeps none
};

Texture2D<float4> g_full : register(t0);  // the picture
Texture2D<float4> g_shown : register(t1); // lay: what the model was shown
Texture2D<float4> g_given : register(t2); // lay: what the model gave
Texture2D<float4> g_bare : register(t3);  // lay: the picture without the interface, in codes
RWTexture2D<float4> g_out : register(u0);
SamplerState g_linear : register(s0);

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
/// Where the resolve goes from a difference to a factor, in light with white at 1.
static const float K = 0.05;
/// The most a pixel's light is raised in HDR10, as a factor: a highlight in a part the model brightened as a whole.
static const float MOST = 2.0;
/// The light up to which the model's change fades in from none at black: 1.65 codes of 255 in SDR, 0.1 nits in HDR10 with
/// the paper white at 203.
static const float BLACK = 0.0005;
/// From this difference between the picture and the one without the interface on a pixel starts to be the interface's,
/// and from the second it is all its own, which the model does not touch.
static const float2 INTERFACE = float2(2.0, 10.0) / 255.0;
/// The sRGB code, as the model was shown it, from which a pixel starts to be a light, and from which it is one whole.
static const float2 LIT = float2(0.6, 0.9);

float3 finite_or(float3 v, float3 other) {
    return float3(isfinite(v.x) ? v.x : other.x, isfinite(v.y) ? v.y : other.y, isfinite(v.z) ? v.z : other.z);
}

float highest(float3 v) {
    return max(v.x, max(v.y, v.z));
}

float3 linear_to_srgb(float3 v) {
    v = saturate(v);
    return float3(v.x <= 0.0031308 ? v.x * 12.92 : 1.055 * pow(v.x, 1.0 / 2.4) - 0.055,
                  v.y <= 0.0031308 ? v.y * 12.92 : 1.055 * pow(v.y, 1.0 / 2.4) - 0.055,
                  v.z <= 0.0031308 ? v.z * 12.92 : 1.055 * pow(v.z, 1.0 / 2.4) - 0.055);
}

float3 srgb_to_linear(float3 v) {
    v = saturate(v);
    return float3(v.x <= 0.04045 ? v.x / 12.92 : pow((v.x + 0.055) / 1.055, 2.4),
                  v.y <= 0.04045 ? v.y / 12.92 : pow((v.y + 0.055) / 1.055, 2.4),
                  v.z <= 0.04045 ? v.z / 12.92 : pow((v.z + 0.055) / 1.055, 2.4));
}

// SMPTE ST 2084.
static const float PQ_M1 = 0.1593017578125;
static const float PQ_M2 = 78.84375;
static const float PQ_C1 = 0.8359375;
static const float PQ_C2 = 18.8515625;
static const float PQ_C3 = 18.6875;

float3 pq_to_nits(float3 code) {
    float3 p = pow(saturate(code), 1.0 / PQ_M2);
    return 10000.0 * pow(max(p - PQ_C1, 0.0) / max(PQ_C2 - PQ_C3 * p, 1e-6), 1.0 / PQ_M1);
}

float3 nits_to_pq(float3 nits) {
    float3 y = pow(saturate(nits / 10000.0), PQ_M1);
    return pow((PQ_C1 + PQ_C2 * y) / (1.0 + PQ_C3 * y), PQ_M2);
}

float3 bt2020_to_bt709(float3 c) {
    return float3(dot(c, float3(1.6604910, -0.5876411, -0.0728499)),
                  dot(c, float3(-0.1245505, 1.1328999, -0.0083494)),
                  dot(c, float3(-0.0181508, -0.1005789, 1.1187297)));
}

float3 bt709_to_bt2020(float3 c) {
    return float3(dot(c, float3(0.6274040, 0.3292820, 0.0433136)),
                  dot(c, float3(0.0690970, 0.9195400, 0.0113612)),
                  dot(c, float3(0.0163916, 0.0880132, 0.8955950)));
}

/// The picture's value as light, BT.709 with white, or HDR10's paper white, at 1; below 0 outside BT.709.
float3 light_of(float3 v) {
    if (g_hdr10 != 0) {
        return bt2020_to_bt709(pq_to_nits(v)) / g_white;
    }
    return g_decoded != 0 ? saturate(v) : srgb_to_linear(v);
}

/// [`light_of`] undone, into the picture's codes.
float3 code_of(float3 light) {
    return g_hdr10 != 0 ? nits_to_pq(max(bt709_to_bt2020(light), 0.0) * g_white) : linear_to_srgb(light);
}

/// A pixel of the picture as light for the model.
float3 taken(float3 v) {
    v = max(light_of(v), 0.0);
    if (g_hdr10 != 0) {
        float m = highest(v);
        v *= rsqrt(m * m + 1.0);
    }
    return v;
}

/// The model answers a lamp in the dark with a grey: 255 comes back as 160, and signs and beacons lose their colour. So a
/// pixel the picture shows bright keeps `g_lights` of each of its channels: it goes back toward the picture's by the
/// smallest part that is enough, so that its colour comes back with it. What the model does not darken stays its own.
float3 keep_lights(float3 before, float3 result) {
    float m = highest(before);
    float level = highest(linear_to_srgb(g_hdr10 != 0 ? before * rsqrt(m * m + 1.0) : before));
    float3 least = before * (g_lights * smoothstep(LIT.x, LIT.y, level));
    float3 part = result < least ? (least - result) / max(before - result, 1e-6) : 0.0;
    return lerp(result, before, highest(part));
}

/// The picture at `at`, counted in its pixels, between the four nearest, each taken before they are mixed.
float3 tapped(float2 at) {
    float2 low = floor(at - 0.5);
    float2 part = at - 0.5 - low;
    float3 sum = 0.0;
    [unroll] for (int i = 0; i < 4; ++i) {
        int2 next = int2(i & 1, i >> 1);
        int2 pixel = clamp(int2(low) + next, int2(0, 0), int2(g_full_w, g_full_h) - 1);
        float2 weight = next != 0 ? part : 1.0 - part;
        sum += weight.x * weight.y * taken(g_full.Load(int3(pixel, 0)).rgb);
    }
    return sum;
}

void down(uint2 at) {
    float3 sum = 0.0;
    if (g_work_w == g_full_w && g_work_h == g_full_h) {
        sum = taken(g_full.Load(int3(at, 0)).rgb);
    } else {
        // Four bilinear taps cover the pixel's footprint, up to four pixels a side.
        float2 span = float2(g_full_w, g_full_h) / float2(g_work_w, g_work_h);
        float2 centre = (float2(at) + 0.5) * span;
        [loop] for (int i = 0; i < 4; ++i) {
            float2 tap = float2((i & 1) != 0 ? 0.25 : -0.25, (i & 2) != 0 ? 0.25 : -0.25) * span;
            sum += 0.25 * tapped(centre + tap);
        }
    }
    g_out[at] = float4(linear_to_srgb(sum), 1.0);
}

void lay(uint2 at) {
    float4 source = g_full.Load(int3(at, 0));
    float3 code = g_decoded != 0 ? linear_to_srgb(source.rgb) : source.rgb;
    float2 uv = (float2(at) + 0.5) / float2(g_full_w, g_full_h);
    float3 shown = g_shown.SampleLevel(g_linear, uv, 0).rgb;
    float3 given = finite_or(g_given.SampleLevel(g_linear, uv, 0).rgb, shown);
    float3 light = light_of(source.rgb);
    float3 before = max(light, 0.0);
    float3 result = (before + K) * (srgb_to_linear(given) + K) / (srgb_to_linear(shown) + K) - K;
    if (g_hdr10 != 0) {
        float now = dot(max(result, 0.0), LUMA);
        float most = dot(before, LUMA) * MOST + 0.02;
        if (now > most) {
            result *= most / now;
        }
    }
    result = max(finite_or(result, before), 0.0);
    if (g_lights > 0.0) {
        result = keep_lights(before, result);
    }
    // Colour outside BT.709, which the model does not see, stays.
    result += min(light, 0.0);
    result = lerp(light, result, smoothstep(0.0, BLACK, highest(before)));
    // Only the difference is added to the picture's own code: what the two conversions round is not in it. The sums above
    // round too, which PQ makes a code or two of on a channel near black: a model that changed nothing is not asked them.
    float3 change = all(given == shown) ? 0.0 : code_of(result) - code_of(light);
    if (g_apart != 0) {
        float apart = highest(abs(code - g_bare.Load(int3(at, 0)).rgb));
        change *= 1.0 - smoothstep(INTERFACE.x, INTERFACE.y, apart);
    }
    g_out[at] = float4(saturate(code + change), source.a);
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint2 size = g_lay != 0 ? uint2(g_full_w, g_full_h) : uint2(g_work_w, g_work_h);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    if (g_lay != 0) {
        lay(id.xy);
    } else {
        down(id.xy);
    }
}
