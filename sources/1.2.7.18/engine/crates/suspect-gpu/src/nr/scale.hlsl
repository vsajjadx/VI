// DLSS 5 neural rendering's own passes (`crate::nr::scale`), compiled on demand (`cs_5_1`): the picture the model is
// shown, and its answer laid on the full picture as a change of each channel.
//
// The title's upscaled picture is scene-linear, before its exposure and tone mapping, with lights far above 1. The model
// has no input for an exposure or a colour space and works on a picture as a display shows it: 0 to 1, with the sRGB
// curve. So with `g_display`, "down" shows it that picture (metered, the lights pressed under 1 with their hue kept,
// sRGB) and "lay" brings back only what the model changed, as a factor on the light the title rendered:
//
//     result = original * (given + D) / (shown + D)        given and shown decoded to linear light
//
// Without `g_display` (a picture that is not linear, or SUSPECT_DLSS_NR_ENCODE=0) the picture keeps its own encoding, at
// a part of the size only:
//
//     result = (original + K) * (given + K) / (shown + K) - K
//
// Where the model changed nothing the picture stays as it was, with the detail and the lights the model did not see.
// That holds for any reading of the light: a wrong one shows the model a poor picture and cannot change ours.
//
// The curve, the resolve and its limit are VIctory Suspect 1.x's (its `nr/shader.hlsl`; resolution scaling by Jx275),
// which ran on the finished picture. Metering the picture here, after the upscaler, and laying only the change back was
// first described in public by intergalactic-pirate (larp-more-better's issue 367). The order of the passes and the
// lights given back to the title are after NVIDIA's RTX Remix (MIT). The rule that keeps the lights the model darkens
// ([`keep_lights`]) is the Coroq contributors', who have it over the finished picture. GPL-3.0-or-later.

cbuffer Params : register(b0) {
    uint g_lay;     // 0 down, 1 lay
    uint g_full_w;
    uint g_full_h;
    uint g_work_w;
    uint g_work_h;
    float g_most;   // the most a pixel's light is raised, as a factor
    uint g_display; // 1: the model is shown a display's picture
    uint g_reset;   // meter: 1 forgets the light before
    float g_lights; // lay, with g_display: the least of each channel of a light that is kept, as a part; 0 keeps none
};

Texture2D<float4> g_full : register(t0);  // the picture
Texture2D<float4> g_shown : register(t1); // lay: what the model was shown
Texture2D<float4> g_given : register(t2); // lay: what the model gave
Texture2D<float> g_gain : register(t3);   // the metered light, in its one pixel
RWTexture2D<float4> g_out : register(u0);
RWTexture2D<float> g_metered : register(u0); // meter: that pixel
SamplerState g_linear : register(s0);

static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);
static const float K = 0.05;
static const float D = 0.01;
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

/// What the picture's light is multiplied with for the model; 1 until there has been something to read.
float gain() {
    float light = g_gain.Load(int3(0, 0, 0));
    return isfinite(light) && light > 0.0 ? light : 1.0;
}

/// The lights under 1, every channel by the same factor.
float3 pressed(float3 v) {
    float m = highest(v);
    return v * rsqrt(m * m + 1.0);
}

/// The model answers a lamp in the dark with a grey: 255 comes back as 160, and signs and beacons lose their colour. So a
/// pixel it was shown bright keeps `g_lights` of each of its channels: it goes back toward the title's by the smallest
/// part that is enough, so that its colour comes back with it. What the model does not darken stays its own.
float3 keep_lights(float3 before, float3 result) {
    float level = highest(linear_to_srgb(pressed(before * gain())));
    float3 least = before * (g_lights * smoothstep(LIT.x, LIT.y, level));
    float3 part = result < least ? (least - result) / max(before - result, 1e-6) : 0.0;
    return lerp(result, before, highest(part));
}

/// A pixel of the picture for "down", for a display with its lights under 1; an infinite one is as bright as any.
float3 taken(float3 v, float light) {
    v = finite_or(v, g_display != 0 ? (v > 0.0) * 1e4 : 0.0);
    return g_display != 0 ? pressed(min(max(v, 0.0) * light, 1e4)) : v;
}

/// The picture at `at`, counted in its pixels, between the four nearest. Each is taken before they are mixed: mixed as
/// they are, one small lamp fills the pixels beside it, and what the model does to it lands on the dark road there.
float3 tapped(float2 at, float light) {
    float2 low = floor(at - 0.5);
    float2 part = at - 0.5 - low;
    float3 sum = 0.0;
    [unroll] for (int i = 0; i < 4; ++i) {
        int2 next = int2(i & 1, i >> 1);
        int2 pixel = clamp(int2(low) + next, int2(0, 0), int2(g_full_w, g_full_h) - 1);
        float2 weight = next != 0 ? part : 1.0 - part;
        sum += weight.x * weight.y * taken(g_full.Load(int3(pixel, 0)).rgb, light);
    }
    return sum;
}

[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint2 at = id.xy;
    if (g_lay == 0) {
        if (at.x >= g_work_w || at.y >= g_work_h) {
            return;
        }
        float light = g_display != 0 ? gain() : 1.0;
        float3 sum = 0.0;
        if (g_work_w == g_full_w && g_work_h == g_full_h) {
            sum = taken(g_full.Load(int3(at, 0)).rgb, light);
        } else {
            // Four bilinear taps cover the pixel's footprint, up to four pixels a side.
            float2 span = float2(g_full_w, g_full_h) / float2(g_work_w, g_work_h);
            float2 centre = (float2(at) + 0.5) * span;
            [loop] for (int i = 0; i < 4; ++i) {
                float2 tap = float2((i & 1) != 0 ? 0.25 : -0.25, (i & 2) != 0 ? 0.25 : -0.25) * span;
                sum += 0.25 * tapped(centre + tap, light);
            }
        }
        g_out[at] = float4(g_display != 0 ? linear_to_srgb(sum) : sum, 1.0);
        return;
    }
    if (at.x >= g_full_w || at.y >= g_full_h) {
        return;
    }
    float4 source = g_full.Load(int3(at, 0));
    float2 uv = (float2(at) + 0.5) / float2(g_full_w, g_full_h);
    float3 shown = max(g_shown.SampleLevel(g_linear, uv, 0).rgb, 0.0);
    // An answer that is no number changes nothing.
    float3 given = max(finite_or(g_given.SampleLevel(g_linear, uv, 0).rgb, shown), 0.0);
    float3 before = max(source.rgb, 0.0);
    float was = dot(before, LUMA);
    float3 result;
    float most;
    if (g_display != 0) {
        result = before * ((srgb_to_linear(given) + D) / (srgb_to_linear(shown) + D));
        most = was * g_most;
    } else {
        result = (before + K) * (given + K) / (shown + K) - K;
        most = was * g_most + 0.02;
    }
    float now = dot(max(result, 0.0), LUMA);
    if (now > most) {
        result *= most / now;
    }
    if (g_display != 0) {
        // The brightest lights stay the title's: the model sees them all as white, and a tint it gives one would come
        // back multiplied by all of its light. The band between, a lamp's glow, takes a part of such a tint without `g_lights`.
        result = lerp(result, before, smoothstep(1.0, 8.0, highest(before) * gain()));
    }
    // An infinite light makes no number of the sums above and stays the title's: `max` alone would turn it black.
    result = max(finite_or(result, before), 0.0);
    if (g_display != 0 && g_lights > 0.0) {
        result = finite_or(keep_lights(before, result), before);
    }
    // Colour below zero, which the model does not see, stays. So does the alpha, as the upscaler left it.
    g_out[at] = float4(result + min(source.rgb, 0.0), source.a);
}

// ---- the light the picture is shown with ----

/// Light at or under this is black (bars, a fade, a loading screen) and is left out of the mean, which it would drag down
/// and so show the rest of the picture far too bright.
static const float BLACK = 1e-6;
/// The least a point that is not black counts as. Left out as well, the dark of a deep night would leave its lamps to be
/// read alone, and the model would be shown a far darker picture just as the night gets darker.
static const float DARKEST = 1e-4;
/// The points of 4096 that must not be black for a new reading; with fewer the last one stays.
static const float ENOUGH = 64.0;
/// The most the picture is brightened for the model. A night stays darker than a day, so that the glow round its lamps is
/// not shown as white, and a dark spell does not leave the next picture white.
static const float RAISED = 8.0;

groupshared float2 g_sums[256]; // of a thread's 16 points: the sum of their light in stops, how many are not black

/// One group over the whole picture: 64 x 64 points, the mean of their light in stops, brought to a middle grey. It
/// follows the picture slowly, so that the model's own memory of the frames before stays of use.
[numthreads(16, 16, 1)]
void meter(uint3 id : SV_DispatchThreadID, uint index : SV_GroupIndex) {
    float2 sum = 0.0;
    [unroll] for (int y = 0; y < 4; ++y) {
        [unroll] for (int x = 0; x < 4; ++x) {
            float2 uv = (float2(id.xy * 4 + uint2(x, y)) + 0.5) / 64.0;
            float3 v = max(finite_or(g_full.SampleLevel(g_linear, uv, 0).rgb, 0.0), 0.0);
            float light = dot(v, LUMA);
            float lit = light > BLACK ? 1.0 : 0.0;
            sum += lit * float2(log2(clamp(light, DARKEST, 1e4)), 1.0);
        }
    }
    g_sums[index] = sum;
    GroupMemoryBarrierWithGroupSync();
    if (index != 0) {
        return;
    }
    float2 all_points = 0.0;
    [loop] for (int i = 0; i < 256; ++i) {
        all_points += g_sums[i];
    }
    float was = g_metered[uint2(0, 0)];
    bool known = g_reset == 0 && isfinite(was) && was > 0.0;
    // 0 is "nothing read yet": the first picture that is not black is then taken at once.
    float next = known ? was : 0.0;
    if (all_points.y >= ENOUGH) {
        float now = clamp(0.18 / exp2(all_points.x / all_points.y), 1.0 / 256.0, RAISED);
        next = known ? exp2(lerp(log2(was), log2(now), 0.08)) : now;
    }
    g_metered[uint2(0, 0)] = next;
}
