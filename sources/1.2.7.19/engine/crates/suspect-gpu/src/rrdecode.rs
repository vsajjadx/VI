//! The decode pass of DLSS Ray Reconstruction's guides (`crate::gbuffer`):
//! the title's G-buffer holds its albedo as sRGB, its normal as 24-bit
//! octahedral bytes beside smoothness, and its specular albedo encoded; ray
//! reconstruction takes linear albedo (no sRGB formats), world normals in
//! `[-1, 1]` with roughness in their alpha (packed) and linear specular
//! albedo integrated with the environment BRDF. A compute shader of ours, recorded on the host list just before
//! the evaluation, writes the three into textures of ours (RGBA16F, the
//! G-buffer's size), which are handed over in place of the targets. Ported
//! Ray-reconstruction decode pass: the albedo
//! copy added.
//!
//! The math is here twice: in the shader, and in Rust (test only) to check
//! it against the title's encoding as its pixel shaders do it. Keep the two
//! alike.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::s;

use crate::rrraw::guides::{kept_finish, kept_water};

/// A side of the square of pixels a thread group decodes.
const GROUP: u32 = 8;
/// Descriptor heaps in turn: one per evaluation, none rewritten while a
/// frame in flight may still read it.
const HEAPS: usize = 16;
/// What the pass reads: the three targets, the hit distance snapshot, the depth, the kept water's surface and
/// depth, then the kept finish.
const SRVS: usize = 8;
/// Views in a heap: those, then the four outputs.
const VIEWS: u32 = SRVS as u32 + 4;

/// The state the outputs are in between passes and when handed over.
const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(
    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0,
);

const ROOT: &str = "RootConstants(num32BitConstants=20, b0), DescriptorTable(SRV(t0, numDescriptors=8), UAV(u0, numDescriptors=4))";

const SOURCE: &str = r#"
cbuffer Constants : register(b0)
{
    uint width;
    uint height;
    // bit 0: hit distance snapshot bound; bit 1: depth inverted (1 near); bit 2: depth bound;
    // bits 3..4: hit filter mode (0 = bilateral3, 1 = nearest, 2 = legacy);
    // bit 5: a surface that wrote nothing in the G-buffer gets the sky's guides;
    // bit 6: the title's water bound; bit 7: its wet films and clear coats
    uint flags;
    float near_plane;
    float far_plane;
    uint hit_width;
    uint hit_height;
    // How much of the normals' disagreement the roughness and normal guides take, 0 (none) to 1.
    float toksvig_strength;
    float3 camera_right;
    float projection_x;
    float3 camera_up;
    float projection_y;
    float3 camera_forward;
};
Texture2D<float4> albedo_in : register(t0);
Texture2D<float4> normals_in : register(t1);
Texture2D<float4> specular_in : register(t2);
RWTexture2D<float4> albedo_out : register(u0);
RWTexture2D<float4> normal_roughness_out : register(u1);
RWTexture2D<float4> specular_out : register(u2);
// The reflections' hit distance (`crate::rrhit`): active guide size (half at GI-High, full at GI-Ultra), signed metres in red.
Texture2D<float4> hit_in : register(t3);
Texture2D<float> depth_in : register(t4);
// The title's water (`crate::rrraw::guides::kept_water`): its packed normal in red, green and blue, its mark
// and roughness in alpha; and its depth, as the scene's. Marked 1, and only so, it is this frame's.
Texture2D<float4> water_in : register(t5);
Texture2D<float> water_depth_in : register(t6);
// The title's wet films and clear coats (`crate::rrraw::guides::kept_finish`), packed as the water. No normal: no film.
Texture2D<float4> finish_in : register(t7);
RWTexture2D<float> hit_distance_out : register(u3);

float linear_depth(float d)
{
    float rz = (flags & 2u) != 0u ? d : 1.0 - d;
    if (!(rz > 1e-6) || !isfinite(rz))
        return 0.0;
    return (near_plane * far_plane) / (near_plane + rz * (far_plane - near_plane));
}

// The title's 24-bit octahedral normal: green, blue, alpha bytes; 12 bits
// of u, then 12 of v, low byte first.
float3 oct24(float4 t)
{
    uint3 b = (uint3)round(saturate(t.yzw) * 255.0);
    uint u = b.x | ((b.y & 15u) << 8);
    uint v = (b.y >> 4) | (b.z << 4);
    float2 e = float2(u, v) * (2.0 / 4095.0) - 1.0;
    float3 n = float3(e, 1.0 - abs(e.x) - abs(e.y));
    float f = saturate(-n.z);
    n.x += n.x >= 0.0 ? -f : f;
    n.y += n.y >= 0.0 ? -f : f;
    return normalize(n);
}

float valid_sample(float value, float fallback)
{
    return isfinite(value) && value >= 0.0 ? value : fallback;
}

// Environment BRDF fit used by RR guide conversion. The input is
// the material's F0; NGX needs the view-dependent specular albedo.
float3 environment_brdf(float3 f0, float alpha, float n_dot_v)
{
    float nov = saturate(abs(n_dot_v));
    float3 x = float3(1.0, nov, nov * nov * nov);
    float3 y = float3(1.0, alpha, alpha * alpha * alpha);
    float2x2 bias_num = float2x2(0.99044, -1.28514, 1.29678, -0.755907);
    float3x3 bias_den = float3x3(1.0, 2.92338, 59.4188, 20.3225, -27.0302, 222.592, 121.563, 626.13, 316.627);
    float2x2 scale_num = float2x2(0.0365463, 3.32707, 9.0632, -9.04756);
    float3x3 scale_den = float3x3(1.0, 3.59685, -1.36772, 9.04401, -16.3174, 9.22949, 5.56589, 19.7886, -20.2123);
    float bias = dot(mul(bias_num, x.xy), y.xy) / dot(mul(bias_den, x), y);
    float scale = dot(mul(scale_num, x.xy), y.xy) / dot(mul(scale_den, float3(1.0, nov * nov, x.z)), y);
    bias *= saturate(f0.g * 50.0);
    return f0 * max(0.0, scale) + max(0.0, bias);
}

// Toward the middle of a pixel, one along the view: a surface `z` away is at z times it.
float3 eye_ray(int2 p)
{
    float2 ndc = ((float2(p) + 0.5) / float2(width, height) * 2.0 - 1.0) * float2(1.0, -1.0);
    return ndc.x / projection_x * camera_right + ndc.y / projection_y * camera_up + camera_forward;
}

// The film of water or the lacquer over a pixel's material that the title's reflections come from this
// frame: its normal, and its roughness in alpha. Zero where there is none.
float4 finish_at(int2 p)
{
    float4 texel = finish_in.Load(int3(p, 0));
    uint bits = (uint)round(saturate(texel.a) * 255.0);
    float4 finish = 0.0;
    [branch] if ((bits >> 6) == 1u && any(texel.rgb))
        finish = float4(oct24(float4(0.0, texel.rgb)), float(bits & 63u) / 63.0);
    return finish;
}

// Bumps smaller than a pixel turn a smooth surface into sparks: where the normals around a pixel of one
// surface disagree, the lobe that covers them all is wider than the material's (Toksvig). This raises the
// roughness guide, and turns the normal guide to their mean, by that much and never lowers it; it fades out
// from a roughness of 0.45 to 0.65. The filter is larp-huang 0.60.5's (dlssrr.rs, plane-aware), as Fidelity
// 1.7.2 and Kelvaroq (build 19) carry it, GPL-3.0-or-later. The specular albedo and the hit distance keep
// the material's own values. A `finished` pixel has a film or a lacquer: its neighbours' count, and not the
// material below them.
void toksvig(int2 p, float z, bool finished, inout float3 n, inout float roughness)
{
    static const int2 around[8] = {
        int2(-1, 0), int2(1, 0), int2(0, -1), int2(0, 1), int2(-1, -1), int2(1, -1), int2(-1, 1), int2(1, 1)
    };
    float3 ray = eye_ray(p);
    float3 centre = z * ray;
    float tolerance = max(0.025, 0.015 * z);
    // Differences from the centre's normal, whose own weight is two.
    float3 delta_n = 0.0;
    float total = 2.0;
    [unroll] for (uint i = 0u; i < 8u; ++i)
    {
        int2 q = p + around[i];
        if (any(q < 0) || q.x >= int(width) || q.y >= int(height))
            continue;
        float other_z = linear_depth(depth_in.Load(int3(q, 0)));
        float4 other_t = normals_in.Load(int3(q, 0));
        if (!(other_z > 0.0) || !all(isfinite(other_t)) || !any(other_t))
            continue;
        // How far it is from the surface's plane, not in depth: at a grazing angle two pixels of one road
        // are far apart along the view.
        float3 other = other_z * eye_ray(q);
        float on_plane = saturate(1.0 - abs(dot(n, other - centre)) / tolerance);
        float3 normal = oct24(other_t);
        float other_roughness = saturate(1.0 - other_t.x);
        [branch] if (finished)
        {
            float4 finish = finish_at(q);
            if (!any(finish))
                continue;
            normal = finish.xyz;
            other_roughness = finish.w;
        }
        float facing = saturate((dot(n, normal) - 0.72) / 0.28);
        // Another finish is another material, though it lies flat beside this one.
        float material = saturate((0.25 - abs(other_roughness - roughness)) / 0.18);
        float weight = on_plane * facing * material * (i < 4u ? 1.0 : 0.70710678);
        delta_n += weight * (normal - n);
        total += weight;
    }
    if (!any(delta_n != 0.0))
        return;
    float3 mean = n + delta_n / total;
    float len = length(mean);
    float3 axis = mean / max(len, 1e-4);
    float variance = saturate((1.0 - len) / max(len, 0.25));
    float broadened = sqrt(saturate(roughness * roughness + 0.15 * max(variance - 0.01, 0.0)));
    float grazing = saturate((0.85 - abs(dot(axis, normalize(ray)))) / 0.55);
    float amount = toksvig_strength * saturate((0.65 - roughness) / 0.20) * max(0.96 * grazing, 0.85 * saturate(14.0 * variance));
    n = normalize(lerp(n, axis, amount));
    roughness = lerp(roughness, max(roughness, broadened), amount);
}

void scene(uint3 id)
{
    float3 alb = albedo_in[id.xy].rgb;
    float4 t = normals_in[id.xy];
    float3 s = specular_in[id.xy].rgb;
    bool with_depth = (flags & 4u) != 0u;
    float sky_rz = with_depth ? ((flags & 2u) != 0u ? depth_in[id.xy] : 1.0 - depth_in[id.xy]) : 1.0;
    // Every bit of what the title writes there is clear: no surface it draws leaves that behind, not a
    // black one either, whose normal or smoothness is not zero.
    bool unwritten = !any(alb) && !any(t) && !any(s);
    bool sky = with_depth ? sky_rz <= 0.0 : unwritten;
    // Something in the depth without a surface of its own (drawn after the G-buffer): black albedo and a
    // normal straight down are not its guides. Kelvaroq's rule (build 8, GPL-3.0-or-later).
    if (sky || ((flags & 32u) != 0u && unwritten))
    {
        // A clear texel has no surface. Use neutral diffuse albedo and no
        // specular or normal guide, also when these textures were used last frame.
        albedo_out[id.xy] = float4(0.5, 0.5, 0.5, 1.0);
        normal_roughness_out[id.xy] = 0.0;
        specular_out[id.xy] = float4(0.0, 0.0, 0.0, 1.0);
        hit_distance_out[id.xy] = (flags & 1u) != 0u ? 65504.0 : 0.0;
        return;
    }
    alb = float3(valid_sample(alb.x, 0.0), valid_sample(alb.y, 0.0), valid_sample(alb.z, 0.0));
    albedo_out[id.xy] = float4(alb, 1.0);
    if (!all(isfinite(t)) || any(t < 0.0))
        t = float4(0.0, 0.0, 8.0 / 255.0, 128.0 / 255.0); // Rough surface, normal near +Z.
    float3 normal = oct24(t);
    float rough = saturate(1.0 - t.x); // Red holds smoothness.
    // A wet film or a clear coat is what reflects, not the rough material below it, which is all that the
    // G-buffer holds: the title's own rays leave from it. `normal` stays the material's, to tell the
    // surfaces around a pixel apart below.
    float3 top = normal;
    bool finished = false;
    [branch] if ((flags & 128u) != 0u)
    {
        float4 finish = finish_at(int2(id.xy));
        if (any(finish))
        {
            finished = true;
            top = finish.xyz;
            rough = finish.w;
        }
    }
    float3 guide_normal = top;
    float guide_rough = rough;
    [branch] if (toksvig_strength > 0.0 && with_depth && rough < 0.65)
        toksvig(int2(id.xy), linear_depth(depth_in[id.xy]), finished, guide_normal, guide_rough);
    normal_roughness_out[id.xy] = float4(guide_normal, guide_rough);
    s = saturate(float3(valid_sample(s.x, 0.0), valid_sample(s.y, 0.0), valid_sample(s.z, 0.0)));
    float3 squared = s * s;
    float3 f0 = squared * (2.0 - squared);
    float3 ray = normalize(eye_ray(int2(id.xy)));
    specular_out[id.xy] = float4(environment_brdf(f0, rough * rough, dot(top, -ray)), 1.0);

    // Specular hit distance (`DLSSD.SpecularHitDistance`, `SUSPECT_RR_HIT_FILTER`):
    //   0 = bilateral3 (default): 3x3 center-weighted linear filter stopped on BOTH depth (<= max(4%, 0.08 m))
    //       and oct24 normal similarity (dot >= 0.90), rough < 0.85. Sky/far reflection misses
    //       (`abs(raw) >= 9999.0`) map to `max_hit` (`min(far_plane, 1000.0)` or `1000.0` when
    //       `far_plane <= 1.0` / infinite reverse-Z) rather than falling back to `0.0 m`.
    //   1 = nearest: single active-guide sample, rough < 0.85, mapping `abs(raw) >= 9999.0` to `max_hit`.
    //   2 = legacy: prior 5x5 depth-only harmonic mean with rough < 0.48 -> 64.0 m.
    uint filter_mode = (flags >> 3u) & 3u;
    float max_hit = (isfinite(far_plane) && far_plane > 1.0) ? min(far_plane, 1000.0) : 1000.0;
    float hit = (filter_mode == 2u) ? 64.0 : 0.0;
    if ((flags & 1u) != 0u && hit_width > 0u && hit_height > 0u)
    {
        int2 hit_max = int2(int(hit_width) - 1, int(hit_height) - 1);
        int2 full_max = int2(int(width) - 1, int(height) - 1);
        float2 uv = (float2(id.xy) + 0.5) / float2(width, height);
        int2 hc = clamp(int2(floor(uv * float2(hit_width, hit_height))), int2(0, 0), hit_max);
        bool has_depth = (flags & 4u) != 0u;
        float zc = has_depth ? linear_depth(depth_in[id.xy]) : 0.0;
        float eps = zc > 0.0 ? max(zc * 0.04, 0.08) : 1e9;
        if (filter_mode == 2u)
        {
            if (rough < 0.48)
            {
                float inv_sum = 0.0;
                float w_sum = 0.0;
                [unroll] for (int dy = -2; dy <= 2; ++dy)
                {
                    [unroll] for (int dx = -2; dx <= 2; ++dx)
                    {
                        int2 q = clamp(hc + int2(dx, dy), int2(0, 0), hit_max);
                        float raw = hit_in.Load(int3(q, 0)).x;
                        float d = abs(raw);
                        if (!isfinite(raw) || d <= 0.001)
                            continue;
                        float w = (dx == 0 && dy == 0) ? 3.0 : 1.0 / (1.0 + 0.5 * float(dx * dx + dy * dy));
                        if (has_depth && zc > 0.0 && (dx != 0 || dy != 0))
                        {
                            int2 dq = clamp(int2(((2u * uint2(q) + 1u) * uint2(width, height) - 1u) / (2u * uint2(hit_width, hit_height))), int2(0, 0), full_max);
                            float zq = linear_depth(depth_in.Load(int3(dq, 0)));
                            if (zq <= 0.0 || abs(zq - zc) > eps)
                                continue;
                        }
                        inv_sum += w / clamp(d, 0.12, 64.0);
                        w_sum += w;
                    }
                }
                if (inv_sum > 0.0)
                    hit = lerp(64.0, clamp(w_sum / inv_sum, 0.12, 64.0), saturate((0.48 - rough) / 0.12));
            }
        }
        else if (rough < 0.85)
        {
            if (filter_mode == 1u)
            {
                float raw = hit_in.Load(int3(hc, 0)).x;
                float d = abs(raw);
                if (isfinite(raw) && d > 0.001)
                    hit = (d >= 9999.0) ? max_hit : clamp(d, 0.05, max_hit);
            }
            else
            {
                float d_sum = 0.0;
                float w_sum = 0.0;
                bool center_miss = false;
                uint miss_count = 0u;
                [unroll] for (int dy = -1; dy <= 1; ++dy)
                {
                    [unroll] for (int dx = -1; dx <= 1; ++dx)
                    {
                        int2 q = hc + int2(dx, dy);
                        if (q.x < 0 || q.y < 0 || q.x > hit_max.x || q.y > hit_max.y)
                            continue;
                        float raw = hit_in.Load(int3(q, 0)).x;
                        float d = abs(raw);
                        if (!isfinite(raw) || d <= 0.001)
                            continue;
                        if (dx != 0 || dy != 0)
                        {
                            int2 dq = clamp(int2(((2u * uint2(q) + 1u) * uint2(width, height) - 1u) / (2u * uint2(hit_width, hit_height))), int2(0, 0), full_max);
                            if (has_depth && zc > 0.0)
                            {
                                float zq = linear_depth(depth_in.Load(int3(dq, 0)));
                                if (zq <= 0.0 || abs(zq - zc) > eps)
                                    continue;
                            }
                            float4 tq = normals_in.Load(int3(dq, 0));
                            if (!all(isfinite(tq)) || any(tq < 0.0))
                                continue;
                            if (!any(tq) && !any(albedo_in.Load(int3(dq, 0)).rgb) && !any(specular_in.Load(int3(dq, 0)).rgb))
                                continue;
                            if (dot(normal, oct24(tq)) < 0.90)
                                continue;
                        }
                        // Keep sky misses out of the valid-hit average so real reflection hits
                        // near a sky silhouette are never smeared toward max_hit; output max_hit
                        // when the center ray missed to sky or when all surface-matched taps missed.
                        if (d >= 9999.0)
                        {
                            if (dx == 0 && dy == 0)
                                center_miss = true;
                            miss_count += 1u;
                            continue;
                        }
                        float w = (dx == 0 && dy == 0) ? 4.0 : ((dx == 0 || dy == 0) ? 2.0 : 1.0);
                        d_sum += w * clamp(d, 0.05, max_hit);
                        w_sum += w;
                    }
                }
                if (center_miss)
                    hit = max_hit;
                else if (w_sum > 0.0)
                    hit = clamp(d_sum / w_sum, 0.05, max_hit);
                else if (miss_count > 0u)
                    hit = max_hit;
            }
        }
    }
    hit_distance_out[id.xy] = hit;
}

// Water is drawn after the G-buffer, which holds the ground below it or nothing. Where it is in front of
// that, its own surface goes to the guides, and the network takes what it mirrors for a reflection and
// cleans it as one. It has no colour of its own (what shows through it is in the picture) and reflects
// 2 % at right angles. Its rays' lengths are not kept: 0 says there is none. Water that is not marked as this
// frame's, or without a normal or a roughness, is left. VODKA v0.9.2's rule (skuzadev, after larp-more-better's
// water guide), GPL-3.0-or-later.
void water(int2 p)
{
    float4 texel = water_in.Load(int3(p, 0));
    uint bits = (uint)round(saturate(texel.a) * 255.0);
    if ((bits >> 6) != 1u || (bits & 63u) == 0u || !any(texel.rgb))
        return;
    bool inverted = (flags & 2u) != 0u;
    float in_front = water_depth_in.Load(int3(p, 0));
    float behind = (flags & 4u) != 0u ? depth_in.Load(int3(p, 0)) : 0.0;
    if (!inverted)
    {
        in_front = 1.0 - in_front;
        behind = (flags & 4u) != 0u ? 1.0 - behind : 0.0;
    }
    // By its bits, over 0 and up to 1: a comparison of floats lets a value that is no number through.
    uint depth_bits = asuint(in_front);
    if (depth_bits == 0u || depth_bits > asuint(1.0) || in_front < behind * 0.999)
        return;
    float3 normal = oct24(float4(0.0, texel.rgb));
    float rough = float(bits & 63u) / 63.0;
    albedo_out[p] = float4(0.0, 0.0, 0.0, 1.0);
    normal_roughness_out[p] = float4(normal, rough);
    specular_out[p] = float4(environment_brdf(0.02, rough * rough, dot(normal, -normalize(eye_ray(p)))), 1.0);
    if ((flags & 1u) != 0u)
        hit_distance_out[p] = 0.0;
}

[RootSignature(SUSPECT_RR_ROOT)]
[numthreads(8, 8, 1)]
void suspect_rr_decode(uint3 id : SV_DispatchThreadID)
{
    if (id.x >= width || id.y >= height)
        return;
    scene(id);
    [branch] if ((flags & 64u) != 0u)
        water(int2(id.xy));
}
"#;

/// Hit-distance filter mode (`SUSPECT_RR_HIT_FILTER=bilateral3|nearest|legacy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitFilter {
    Bilateral3 = 0,
    Nearest = 1,
    Legacy = 2,
}

static HIT_FILTER_MODE: AtomicU8 = AtomicU8::new(HitFilter::Bilateral3 as u8);
static HIT_FILTER_INIT: Once = Once::new();

fn hit_filter_from_u8(raw: u8) -> HitFilter {
    match raw {
        1 => HitFilter::Nearest,
        2 => HitFilter::Legacy,
        _ => HitFilter::Bilateral3,
    }
}

fn ensure_hit_filter_init() {
    HIT_FILTER_INIT.call_once(|| {
        let mode = parse_hit_filter(std::env::var("SUSPECT_RR_HIT_FILTER").ok().as_deref());
        tracing::info!(?mode, "DLSS Ray Reconstruction: specular hit distance filter (SUSPECT_RR_HIT_FILTER)");
        HIT_FILTER_MODE.store(mode as u8, Ordering::Relaxed);
    });
}

pub(crate) fn parse_hit_filter(raw: Option<&str>) -> HitFilter {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("nearest" | "point" | "vodka") => HitFilter::Nearest,
        Some("legacy" | "harmonic" | "harmonic5") => HitFilter::Legacy,
        _ => HitFilter::Bilateral3,
    }
}

/// Returns the live specular hit-distance filter mode (`SUSPECT_RR_HIT_FILTER`, default `Bilateral3`).
pub fn hit_filter() -> HitFilter {
    ensure_hit_filter_init();
    hit_filter_from_u8(HIT_FILTER_MODE.load(Ordering::Relaxed))
}

/// Live-updates the specular hit-distance filter mode.
pub fn set_hit_filter(mode: HitFilter) {
    ensure_hit_filter_init();
    HIT_FILTER_MODE.store(mode as u8, Ordering::Relaxed);
}

/// Canonical string representation of [`HitFilter`].
pub fn hit_filter_name(mode: HitFilter) -> &'static str {
    match mode {
        HitFilter::Bilateral3 => "bilateral3",
        HitFilter::Nearest => "nearest",
        HitFilter::Legacy => "legacy",
    }
}

/// What the pass gives beyond the plain decode of the G-buffer, each with its own switch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extras {
    /// The sky's guides where the depth has something and the G-buffer nothing.
    pub unwritten: bool,
    /// How much of the normals' disagreement around a pixel the roughness takes, 0 to 1.
    pub toksvig: f32,
}

impl Extras {
    /// What the environment asks for, for the ordinary route. The raw reflections (`crate::rrraw`) finish
    /// these guides with passes of their own and take none of it.
    pub(crate) fn wanted() -> Self {
        static WANTED: OnceLock<Extras> = OnceLock::new();
        *WANTED.get_or_init(|| {
            let env = |name| std::env::var(name).ok();
            let extras = Extras {
                unwritten: parse_on(env("SUSPECT_RR_UNWRITTEN").as_deref()),
                toksvig: parse_strength(env("SUSPECT_RR_TOKSVIG").as_deref()),
            };
            tracing::info!(?extras, "DLSS Ray Reconstruction: what the guides add to the G-buffer's");
            extras
        })
    }

    fn flags(self) -> u32 {
        u32::from(self.unwritten) << 5
    }
}

/// A switch that is on unless it is told off.
pub(crate) fn parse_on(raw: Option<&str>) -> bool {
    !matches!(raw.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "no"))
}

/// A part from 0 to 1, all of it unless told: a number out of that or none is all of it, and "off" none.
fn parse_strength(raw: Option<&str>) -> f32 {
    if !parse_on(raw) {
        return 0.0;
    }
    raw.and_then(|v| v.trim().parse::<f32>().ok()).filter(|v| (0.0..=1.0).contains(v)).unwrap_or(1.0)
}

fn source() -> String {
    format!("#define SUSPECT_RR_ROOT \"{ROOT}\"\n{SOURCE}")
}

/// The compiled pass.
struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Pass {}
// SAFETY: as above.
unsafe impl Sync for Pass {}

/// The pass once it is made; the first ask starts making it on a thread of
/// its own (until then the upscaling falls back to Super Resolution), and a
/// pass that fails to make stays absent (said once).
static MADE: OnceLock<Option<Pass>> = OnceLock::new();
static STARTED: AtomicBool = AtomicBool::new(false);

fn pass() -> Option<&'static Pass> {
    if let Some(made) = MADE.get() {
        return made.as_ref();
    }
    if !STARTED.swap(true, Ordering::AcqRel) {
        let spawned = std::thread::Builder::new()
            .name("suspect-rr-decode-compile".into())
            .spawn(|| {
                let _ = MADE.set(make());
                crate::rrmotion::prepare();
                kept_water::prepare();
                kept_finish::prepare();
            });
        if spawned.is_err() {
            let _ = MADE.set(None);
        }
    }
    None
}

/// Starts making the pass (the upscaler was set to ray reconstruction).
pub(crate) fn prepare() {
    let _ = pass();
}

/// Whether the pass is made.
pub(crate) fn ready() -> bool {
    pass().is_some()
}

/// Whether background compilation finished and permanently failed.
pub(crate) fn failed() -> bool {
    MADE.get().is_some_and(Option::is_none)
}

/// Retires cached RR decode output textures through the host GPU fence when
/// the last upscaler context is destroyed (reclaiming up to ~215 MiB at 4K).
pub(crate) fn clear() {
    if let Some(old) = OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).take() {
        crate::host::retire(old);
    }
}

fn make() -> Option<Pass> {
    let host = crate::host::host()?;
    make_for_device(&host.device)
}

fn make_for_device(device: &ID3D12Device) -> Option<Pass> {
    let code = match crate::host::compile(&source(), s!("suspect_rr_decode"), s!("cs_5_1")) {
        Ok(code) => code,
        Err(e) => {
            tracing::warn!(error = %e, "DLSS Ray Reconstruction: the guide decode shader did not compile");
            return None;
        }
    };
    // SAFETY: the code's own bytes, the root signature inside it; plain creations.
    let made = unsafe {
        device
            .CreateRootSignature::<ID3D12RootSignature>(0, &code)
            .and_then(|root| {
                let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                };
                let pso = device.CreateComputePipelineState::<ID3D12PipelineState>(&desc)?;
                Ok(Pass { root, pso })
            })
    };
    match made {
        Ok(pass) => {
            tracing::info!("DLSS Ray Reconstruction: the guide decode pass is made");
            Some(pass)
        }
        Err(e) => {
            tracing::warn!(error = %e, "DLSS Ray Reconstruction: the guide decode pass was not made");
            None
        }
    }
}

/// Our outputs at a size: albedo, normals with roughness, specular albedo.
/// Every list that names them holds a share until it has run.
pub(crate) struct Outputs {
    pub albedo: ID3D12Resource,
    pub normal_roughness: ID3D12Resource,
    pub specular: ID3D12Resource,
    /// The reflections' hit distance in metres (R16F; `DLSSD.SpecularHitDistance`, `crate::rrhit`).
    pub hit_distance: ID3D12Resource,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Outputs {}
// SAFETY: as above.
unsafe impl Sync for Outputs {}

/// Adapter VRAM threshold (MiB) at or below which we treat VRAM as tight (`<= 16 GiB`).
const TIGHT_VRAM_MIB: u64 = 17_408;
/// Adapter VRAM threshold (MiB) at or below which we keep a single decode output set (`<= 12 GiB`).
const LOW_VRAM_MIB: u64 = 13_312;
/// Render dimension threshold at or above which ring depth is capped for 4K/DLAA VRAM headroom.
const FOUR_K_DIM: u32 = 3840;
/// Cooldown (in `take` calls) before retrying lazy slot growth after a transient allocation failure.
const GROWTH_RETRY_COOLDOWN: u32 = 60;

/// VRAM- and resolution-gated output ring depth for RR guide decode:
/// - `<= 12 GiB`, or `4K` (`width.max(height) >= 3840`) on `<= 16 GiB`: `1` set (~216 MB at 4K; barriers order reuse).
/// - `<= 16 GiB` at `< 4K`, or `> 16 GiB` at `>= 4K`: `2` sets.
/// - `> 16 GiB` (or unknown VRAM `0`) at `< 4K`: `3` sets.
pub(crate) fn ring_depth_for(dedicated_mib: u64, size: [u32; 2]) -> usize {
    let is_4k = size[0].max(size[1]) >= FOUR_K_DIM;
    let low_vram = dedicated_mib > 0 && dedicated_mib <= LOW_VRAM_MIB;
    let tight_vram = dedicated_mib > 0 && dedicated_mib <= TIGHT_VRAM_MIB;
    if low_vram || (tight_vram && is_4k) {
        1
    } else if tight_vram || is_4k {
        2
    } else {
        3
    }
}

fn current_ring_depth(size: [u32; 2]) -> usize {
    let mib = crate::host::host().map_or(0, |h| h.adapter_memory() >> 20);
    ring_depth_for(mib, size)
}

/// Error returned by [`record`], separating transient allocation/readiness failures
/// (which trigger a per-frame SR fallback without setting `RR_BROKEN`) from permanent
/// compile failures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordError {
    Transient(&'static str),
    Permanent(&'static str),
}

#[derive(Debug)]
struct OutputRing<T> {
    size: [u32; 2],
    cap: usize,
    next: usize,
    growth_cooldown: u32,
    slots: Vec<T>,
}

impl<T: Clone> OutputRing<T> {
    fn new(size: [u32; 2], cap: usize, first: T) -> Self {
        let cap = cap.max(1);
        let mut slots = Vec::with_capacity(cap);
        slots.push(first);
        Self { size, cap, next: 0, growth_cooldown: 0, slots }
    }

    fn take_existing(&mut self) -> T {
        let len = self.slots.len();
        let idx = self.next % len;
        self.next = (idx + 1) % len;
        self.slots[idx].clone()
    }

    fn push_and_take(&mut self, slot: T) -> T {
        let prev_len = self.slots.len();
        self.slots.push(slot);
        self.growth_cooldown = 0;
        if prev_len > 0 {
            self.next %= prev_len;
        } else {
            self.next = 0;
        }
        self.slots[prev_len].clone()
    }
}

/// Lazily acquires one decode output slot (allocating at most 1 slot per call outside `ring_lock`,
/// up to `cap`). On lazy-growth allocation failure when at least one slot for `size` already exists,
/// reuses an existing slot and backs off growth retries instead of failing. Returns any replaced
/// rings and discarded race allocations so the caller retires/drops them strictly outside the mutex.
fn acquire_output_slot<T: Clone, E>(
    ring_lock: &Mutex<Option<OutputRing<T>>>,
    size: [u32; 2],
    cap: usize,
    cooldown_on_fail: u32,
    make: impl FnOnce() -> Result<T, E>,
) -> Result<(T, Vec<OutputRing<T>>, Option<T>), (E, Vec<OutputRing<T>>)> {
    let cap = cap.max(1);
    let mut retired = Vec::new();
    {
        let mut guard = ring_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ring) = guard.as_mut() {
            if ring.size == size && ring.cap == cap && !ring.slots.is_empty() {
                if ring.slots.len() >= ring.cap {
                    return Ok((ring.take_existing(), retired, None));
                }
                if ring.growth_cooldown > 0 {
                    ring.growth_cooldown -= 1;
                    return Ok((ring.take_existing(), retired, None));
                }
            } else if let Some(old) = guard.take() {
                retired.push(old);
            }
        }
    }

    match make() {
        Ok(fresh_slot) => {
            let mut guard = ring_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ring) = guard.as_mut()
                && ring.size == size
                && ring.cap == cap
                && !ring.slots.is_empty()
            {
                if ring.slots.len() < ring.cap {
                    return Ok((ring.push_and_take(fresh_slot), retired, None));
                }
                return Ok((ring.take_existing(), retired, Some(fresh_slot)));
            }
            let out = fresh_slot.clone();
            if let Some(old) = guard.replace(OutputRing::new(size, cap, fresh_slot)) {
                retired.push(old);
            }
            Ok((out, retired, None))
        }
        Err(err) => {
            let mut guard = ring_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ring) = guard.as_mut()
                && ring.size == size
                && !ring.slots.is_empty()
            {
                ring.growth_cooldown = cooldown_on_fail;
                return Ok((ring.take_existing(), retired, None));
            }
            Err((err, retired))
        }
    }
}

static OUTPUTS: Mutex<Option<OutputRing<Arc<Outputs>>>> = Mutex::new(None);
struct Heaps(Vec<ID3D12DescriptorHeap>);
// SAFETY: as above.
unsafe impl Send for Heaps {}
static HEAP_LIST: Mutex<Heaps> = Mutex::new(Heaps(Vec::new()));
static NEXT_HEAP: AtomicUsize = AtomicUsize::new(0);

fn output(device: &ID3D12Device, size: [u32; 2]) -> Result<ID3D12Resource, &'static str> {
    output_as(device, size, DXGI_FORMAT_R16G16B16A16_FLOAT)
}

fn output_as(device: &ID3D12Device, size: [u32; 2], format: DXGI_FORMAT) -> Result<ID3D12Resource, &'static str> {
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size[0]),
        Height: size[1],
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain creation into our own out value.
    unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, READ, None, &mut made)
    }
    .map_err(|_| "no texture for the decoded guides")?;
    let made = made.ok_or("no texture for the decoded guides")?;
    crate::hostmem::committed(crate::hostmem::Pool::Sharpen, &heap, &made);
    crate::residency::set_resource(device, &made, crate::residency::Priority::Critical);
    Ok(made)
}

/// A G-buffer target's format as the pass views it: its bytes as they are,
/// or decoded from sRGB for `srgb` (the albedo bound sRGB).
fn view_format(format: DXGI_FORMAT, srgb: bool) -> DXGI_FORMAT {
    match format {
        // (A UNORM texture cannot be viewed sRGB, nor bound so.)
        DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB if srgb => {
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        }
        DXGI_FORMAT_R8G8B8A8_TYPELESS | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => {
            DXGI_FORMAT_R8G8B8A8_UNORM
        }
        other => other,
    }
}

/// Records the decode of `inputs` (host textures of the albedo, normals and
/// specular targets, in a state a compute shader reads) into `list` for a
/// `size` scene. Leaves the list's heaps, root signature and pipeline
/// changed: the caller restores the title's state. The outputs are in
/// [`READ`] and held by `list`. `water` and `finish` are of the scene's
/// size, and wiped once they were read.
pub(crate) fn record(
    list: &crate::host::HostList,
    inputs: [&ID3D12Resource; 3],
    albedo_srgb: bool,
    size: [u32; 2],
    depth: Option<&ID3D12Resource>,
    planes: [f32; 2],
    depth_inverted: bool,
    camera: &[[[f32; 4]; 4]; 2],
    extras: Extras,
    water: Option<&kept_water::Taken>,
    finish: Option<&ID3D12Resource>,
) -> Result<(Arc<Outputs>, bool), RecordError> {
    let pass = pass().ok_or_else(|| {
        if failed() {
            RecordError::Permanent("the guide decode pass failed to compile")
        } else {
            RecordError::Transient("the guide decode pass is not made (yet)")
        }
    })?;
    let host = crate::host::host().ok_or(RecordError::Transient("no host device"))?;
    let device = &host.device;
    let (outputs, retired_rings, discarded) = match acquire_output_slot(
        &OUTPUTS,
        size,
        current_ring_depth(size),
        GROWTH_RETRY_COOLDOWN,
        || {
            Ok(Arc::new(Outputs {
                albedo: output(device, size)?,
                normal_roughness: output(device, size)?,
                specular: output(device, size)?,
                hit_distance: output_as(device, size, DXGI_FORMAT_R16_FLOAT)?,
            }))
        },
    ) {
        Ok(got) => got,
        Err((why, retired_rings)) => {
            for old in retired_rings {
                crate::host::retire(old);
            }
            return Err(RecordError::Transient(why));
        }
    };
    drop(discarded);
    for old in retired_rings {
        crate::host::retire(old);
    }
    let heap = {
        let mut heaps = HEAP_LIST.lock().unwrap_or_else(|e| e.into_inner());
        while heaps.0.len() < HEAPS {
            // SAFETY: plain creation.
            let made = unsafe {
                device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: VIEWS,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
            };
            heaps
                .0
                .push(made.map_err(|_| RecordError::Transient("no descriptor heap for the guide decode"))?);
        }
        heaps.0[NEXT_HEAP.fetch_add(1, Ordering::Relaxed) % HEAPS].clone()
    };
    // The reflections' hit distance (`crate::rrhit`), Direct-queue serialized single snapshot, and the depth it is filtered by.
    let hit = crate::rrhit::take_for_decode().filter(|h| h.size[0] > 0 && h.size[1] > 0);
    let hit_size = hit.as_ref().map_or([0, 0], |h| h.size);
    let has_hit = hit.is_some();
    let depth_format = depth.and_then(|d| {
        // SAFETY: a live texture's description.
        let desc = unsafe { d.GetDesc() };
        if desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
            || desc.DepthOrArraySize != 1
            || desc.SampleDesc.Count != 1
            || (desc.Flags & D3D12_RESOURCE_FLAG_DENY_SHADER_RESOURCE) != D3D12_RESOURCE_FLAG_NONE
            || desc.Width < u64::from(size[0])
            || desc.Height < size[1]
        {
            return None;
        }
        depth_view_format(desc.Format)
    });
    // What cannot be wiped behind this decode is not shown in it: a later one would show it too.
    let water = water.and_then(|water| Some((water, kept_water::wipe(&water.surface, size).ok()?)));
    let finish = finish.and_then(|finish| Some((finish, kept_water::wipe(finish, size).ok()?)));
    let reads = Reads {
        targets: inputs,
        albedo_srgb,
        hit: hit.as_ref().map(|h| (&h.texture, h.format)),
        depth: depth.zip(depth_format),
        water: water.as_ref().map(|(water, _)| *water),
        finish: finish.as_ref().map(|(finish, _)| *finish),
    };
    let words = constants(size, planes, depth_inverted, hit_size, hit_filter(), camera, extras, &reads);
    // SAFETY: an open list, and a heap no frame in flight reads (taken in turn).
    unsafe { encode(device, &list.list, pass, &heap, &reads, &outputs, &words) };
    list.hold(Box::new(outputs.clone()));
    if let Some(hit) = hit {
        list.keep(&hit.texture);
    }
    if let Some((water, wipe)) = water {
        list.keep(&water.depth);
        wipe.record(list);
    }
    if let Some((_, wipe)) = finish {
        wipe.record(list);
    }
    Ok((outputs, has_hit))
}

/// What the pass reads: host textures in a state a compute shader reads, the optional ones with the
/// format to view them in.
struct Reads<'a> {
    targets: [&'a ID3D12Resource; 3],
    albedo_srgb: bool,
    hit: Option<(&'a ID3D12Resource, DXGI_FORMAT)>,
    depth: Option<(&'a ID3D12Resource, DXGI_FORMAT)>,
    water: Option<&'a kept_water::Taken>,
    finish: Option<&'a ID3D12Resource>,
}

/// The shader's constants, in its order.
fn constants(
    size: [u32; 2],
    planes: [f32; 2],
    depth_inverted: bool,
    hit_size: [u32; 2],
    filter: HitFilter,
    camera: &[[[f32; 4]; 4]; 2],
    extras: Extras,
    reads: &Reads<'_>,
) -> [u32; 20] {
    let flags = u32::from(reads.hit.is_some())
        | (u32::from(depth_inverted) << 1)
        | (u32::from(reads.depth.is_some()) << 2)
        | ((filter as u32) << 3)
        | extras.flags()
        | (u32::from(reads.water.is_some()) << 6)
        | (u32::from(reads.finish.is_some()) << 7);
    let mut words = [0; 20];
    words[..7].copy_from_slice(&[
        size[0],
        size[1],
        flags,
        planes[0].to_bits(),
        planes[1].to_bits(),
        hit_size[0],
        hit_size[1],
    ]);
    words[7] = extras.toksvig.to_bits();
    words[8..].copy_from_slice(&camera_constants(camera));
    words
}

/// Writes the views into `heap` and records the dispatch.
///
/// # Safety
/// `l` is open, and no list still to run reads `heap`.
unsafe fn encode(
    device: &ID3D12Device,
    l: &ID3D12GraphicsCommandList,
    pass: &Pass,
    heap: &ID3D12DescriptorHeap,
    reads: &Reads<'_>,
    outputs: &Outputs,
    words: &[u32; 20],
) {
    let size = [words[0], words[1]];
    let outs = [
        &outputs.albedo,
        &outputs.normal_roughness,
        &outputs.specular,
        &outputs.hit_distance,
    ];
    // SAFETY: views of live textures; the outputs go from READ to unordered
    // access and back around the dispatch.
    unsafe {
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
            as usize;
        let cpu = heap.GetCPUDescriptorHandleForHeapStart();
        let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: cpu.ptr + i * step,
        };
        for (i, input) in reads.targets.iter().enumerate() {
            let desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: view_format(input.GetDesc().Format, i == 0 && reads.albedo_srgb),
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV {
                        MipLevels: 1,
                        ..Default::default()
                    },
                },
            };
            device.CreateShaderResourceView(Some(*input), Some(&desc), at(i));
        }
        // t3 the hit distance snapshot, t4 the depth, t5 and t6 the water, t7 the finish
        // (null views when absent: they read zero).
        let srv = |format: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: format,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
        };
        for (slot, read, absent) in [
            (3, reads.hit, DXGI_FORMAT_R16G16B16A16_FLOAT),
            (4, reads.depth, DXGI_FORMAT_R32_FLOAT),
            (5, reads.water.map(|water| (&water.surface, kept_water::SURFACE)), kept_water::SURFACE),
            (6, reads.water.map(|water| (&water.depth, kept_water::DEPTH)), kept_water::DEPTH),
            (7, reads.finish.map(|finish| (finish, kept_water::SURFACE)), kept_water::SURFACE),
        ] {
            let format = read.map_or(absent, |(_, format)| format);
            device.CreateShaderResourceView(read.map(|(texture, _)| texture), Some(&srv(format)), at(slot));
        }
        for (i, out) in outs.iter().enumerate() {
            let desc = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: if i == 3 { DXGI_FORMAT_R16_FLOAT } else { DXGI_FORMAT_R16G16B16A16_FLOAT },
                ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_UAV {
                        MipSlice: 0,
                        PlaneSlice: 0,
                    },
                },
            };
            device.CreateUnorderedAccessView(
                Some(*out),
                None::<&ID3D12Resource>,
                Some(&desc),
                at(SRVS + i),
            );
        }
        let uav = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        l.ResourceBarrier(&outs.map(|o| crate::host::transition(o, READ, uav)));
        l.SetDescriptorHeaps(&[Some(heap.clone())]);
        l.SetComputeRootSignature(&pass.root);
        l.SetPipelineState(&pass.pso);
        l.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
        l.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
        l.Dispatch(size[0].div_ceil(GROUP), size[1].div_ceil(GROUP), 1);
        l.ResourceBarrier(&outs.map(|o| crate::host::transition(o, uav, READ)));
    }
}

/// The rotation of the row-vector world-to-view matrix is orthonormal.
/// Its columns are the camera's right, up and forward vectors in world space.
fn camera_constants([to_view, to_clip]: &[[[f32; 4]; 4]; 2]) -> [u32; 12] {
    [
        to_view[0][0], to_view[1][0], to_view[2][0], to_clip[0][0],
        to_view[0][1], to_view[1][1], to_view[2][1], to_clip[1][1],
        to_view[0][2], to_view[1][2], to_view[2][2], 0.0,
    ].map(f32::to_bits)
}

/// A depth texture's format as a compute shader reads its depth.
fn depth_view_format(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    Some(match format {
        DXGI_FORMAT_R32G8X24_TYPELESS | DXGI_FORMAT_D32_FLOAT_S8X24_UINT => DXGI_FORMAT_R32_FLOAT_X8X24_TYPELESS,
        DXGI_FORMAT_R32_TYPELESS | DXGI_FORMAT_D32_FLOAT | DXGI_FORMAT_R32_FLOAT => DXGI_FORMAT_R32_FLOAT,
        DXGI_FORMAT_R24G8_TYPELESS | DXGI_FORMAT_D24_UNORM_S8_UINT => DXGI_FORMAT_R24_UNORM_X8_TYPELESS,
        DXGI_FORMAT_R16_TYPELESS | DXGI_FORMAT_D16_UNORM | DXGI_FORMAT_R16_UNORM => DXGI_FORMAT_R16_UNORM,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decode shader (the hit distance fill included) compiles as the pass makes it.
    #[test]
    fn the_decode_shader_compiles() {
        if let Err(e) = crate::host::compile(&source(), s!("suspect_rr_decode"), s!("cs_5_1")) {
            panic!("{e}");
        }
    }

    #[test]
    fn decode_camera_constants_use_world_axes_and_clip_scale() {
        let to_view = [
            [0.0, 0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [12.0, 34.0, 56.0, 1.0],
        ];
        let mut to_clip = [[0.0; 4]; 4];
        to_clip[0][0] = 1.25;
        to_clip[1][1] = 2.5;
        assert_eq!(
            camera_constants(&[to_view, to_clip]).map(f32::from_bits),
            [0.0, -1.0, 0.0, 1.25, 0.0, 0.0, 1.0, 2.5, 1.0, 0.0, 0.0, 0.0],
        );
    }

    /// The shader's normal decode, in Rust.
    fn oct24(t: [f32; 4]) -> [f32; 3] {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        let (b0, b1, b2) = (byte(t[1]), byte(t[2]), byte(t[3]));
        let u = b0 | ((b1 & 15) << 8);
        let v = (b1 >> 4) | (b2 << 4);
        let (mut x, mut y) = (
            u as f32 * (2.0 / 4095.0) - 1.0,
            v as f32 * (2.0 / 4095.0) - 1.0,
        );
        let z = 1.0 - x.abs() - y.abs();
        let f = (-z).clamp(0.0, 1.0);
        x += if x >= 0.0 { -f } else { f };
        y += if y >= 0.0 { -f } else { f };
        let l = (x * x + y * y + z * z).sqrt();
        [x / l, y / l, z / l]
    }

    /// Rust mirror of the shader's active-guide coordinate mapping (`hc`) and depth tap (`dq`).
    fn hit_sample_coord(pixel: [u32; 2], full: [u32; 2], hit: [u32; 2]) -> [u32; 2] {
        let hit_max = [hit[0].saturating_sub(1), hit[1].saturating_sub(1)];
        let map = |p: u32, f: u32, h: u32, m: u32| {
            let uv = (p as f32 + 0.5) / (f as f32);
            ((uv * (h as f32)).floor() as i32).clamp(0, m as i32) as u32
        };
        [
            map(pixel[0], full[0], hit[0], hit_max[0]),
            map(pixel[1], full[1], hit[1], hit_max[1]),
        ]
    }

    fn depth_tap_coord(q: [u32; 2], full: [u32; 2], hit: [u32; 2]) -> [u32; 2] {
        let full_max = [full[0].saturating_sub(1), full[1].saturating_sub(1)];
        let map = |qi: u32, f: u32, h: u32, m: u32| {
            (((2u64 * u64::from(qi) + 1) * u64::from(f) - 1) / (2 * u64::from(h))).min(u64::from(m)) as u32
        };
        [
            map(q[0], full[0], hit[0], full_max[0]),
            map(q[1], full[1], hit[1], full_max[1]),
        ]
    }

    #[test]
    fn hit_guide_uv_mapping_covers_half_res_full_res_and_all_four_quadrants() {
        // Legacy half-res (GI-High): matches `id.xy >> 1` and `q * 2` identically across all 4 quadrants.
        let full = [1920, 1080];
        let half = [960, 540];
        for px in [0, 1, 479, 480, 959, 960, 1440, 1918, 1919] {
            for py in [0, 1, 269, 270, 539, 540, 810, 1078, 1079] {
                let hc = hit_sample_coord([px, py], full, half);
                assert_eq!(hc, [px >> 1, py >> 1], "half-res mismatch at ({px},{py})");
                assert_eq!(depth_tap_coord(hc, full, half), [hc[0] * 2, hc[1] * 2]);
            }
        }
        // Full-res (GI-Ultra): exact 1:1 mapping in all four quadrants (TL, TR, BL, BR).
        for &(full_res, q_points) in &[
            ([1920, 1080], [(100, 100), (1800, 100), (100, 980), (1800, 980), (1919, 1079)]),
            ([2688, 1560], [(10, 10), (2600, 10), (10, 1500), (2600, 1500), (2687, 1559)]),
            ([3840, 2160], [(0, 0), (3839, 0), (0, 2159), (3839, 2159), (2500, 1500)]),
        ] {
            for (px, py) in q_points {
                let hc = hit_sample_coord([px, py], full_res, full_res);
                assert_eq!(hc, [px, py], "full-res quadrant mismatch at ({px},{py})");
                assert_eq!(depth_tap_coord(hc, full_res, full_res), [px, py]);
            }
        }
        // P1-1 odd-resolution round-trip invariant: every guide texel q must map to a full-res
        // depth pixel dq whose forward hit_sample_coord(dq) maps right back to q (0 mismatches).
        for &(fw, fh, hw, hh) in &[
            (1920u32, 1080u32, 960u32, 540u32),
            (1919, 1079, 959, 539),
            (1919, 1079, 960, 540),
            (2689, 1561, 1344, 780),
            (2688, 1560, 2688, 1560),
            (3840, 2160, 3840, 2160),
        ] {
            for qx in 0..hw {
                let dq = depth_tap_coord([qx, 0], [fw, fh], [hw, hh]);
                assert_eq!(hit_sample_coord(dq, [fw, fh], [hw, hh])[0], qx, "roundtrip X failed for {fw}/{hw} at qx={qx}");
            }
            for qy in 0..hh {
                let dq = depth_tap_coord([0, qy], [fw, fh], [hw, hh]);
                assert_eq!(hit_sample_coord(dq, [fw, fh], [hw, hh])[1], qy, "roundtrip Y failed for {fh}/{hh} at qy={qy}");
            }
        }
    }

    /// The shader's specular decode of one channel.
    fn specular(t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let a = 1.0 - t * t;
        1.0 - a * a
    }

    /// The title's encoding of a unit normal: octahedral, 12 bits an axis
    /// (`2047.5 * o + 2047.5`, truncated), as UNORM green, blue, alpha.
    fn title_oct24(n: [f32; 3]) -> [f32; 4] {
        let l1 = n[0].abs() + n[1].abs() + n[2].abs();
        let (x, y, z) = (n[0] / l1, n[1] / l1, n[2] / l1);
        let sign = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        let (ox, oy) = if z >= 0.0 {
            (x, y)
        } else {
            ((1.0 - y.abs()) * sign(x), (1.0 - x.abs()) * sign(y))
        };
        let bits = (2047.5 * ox + 2047.5) as u32 | ((2047.5 * oy + 2047.5) as u32) << 12;
        let byte = |shift: u32| ((bits >> shift) & 255) as f32 / 255.0;
        [0.0, byte(0), byte(8), byte(16)]
    }

    #[test]
    fn the_title_normals_come_back() {
        let n = 4000;
        let mut worst = 0.0f32;
        for i in 0..n {
            let z = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - z * z).sqrt();
            let phi = i as f32 * 2.399_963;
            let d = [r * phi.cos(), r * phi.sin(), z];
            let back = oct24(title_oct24(d));
            let dot = (d[0] * back[0] + d[1] * back[1] + d[2] * back[2]).clamp(-1.0, 1.0);
            worst = worst.max(dot.acos());
        }
        // 12 bits an axis, truncated: within a fifth of a degree.
        assert!(worst < 0.003, "worst {worst} rad");
        assert!(oct24(title_oct24([0.0, 0.0, 1.0]))[2] > 0.9999);
        assert!(oct24(title_oct24([0.0, 0.0, -1.0]))[2] < -0.9999);
        // A cleared target decodes to a unit normal (straight down).
        assert!(oct24([0.0; 4])[2] < -0.9999);
    }

    #[test]
    fn specular_albedo_comes_back() {
        for i in 0..=100 {
            let f0 = i as f32 / 100.0;
            let stored = (1.0 - (1.0 - f0).sqrt()).sqrt();
            assert!((specular(stored) - f0).abs() < 1e-5, "{f0}");
        }
    }

    #[test]
    fn the_shader_matches_and_views_decode_srgb_albedo_only() {
        let s = source();
        assert!(s.contains(&format!("#define SUSPECT_RR_ROOT \"{ROOT}\"")));
        assert!(
            s.contains("2.0 / 4095.0")
                && s.contains("(b.y & 15u) << 8")
                && s.contains("(b.z << 4)")
        );
        assert!(s.contains(&format!("[numthreads({GROUP}, {GROUP}, 1)]")));
        assert_eq!(
            view_format(DXGI_FORMAT_R8G8B8A8_TYPELESS, true),
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        );
        assert_eq!(
            view_format(DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, false),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        assert_eq!(
            view_format(DXGI_FORMAT_R8G8B8A8_TYPELESS, false),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
        assert_eq!(
            view_format(DXGI_FORMAT_R8G8B8A8_UNORM, true),
            DXGI_FORMAT_R8G8B8A8_UNORM
        );
    }

    #[test]
    fn hit_filter_env_parser_defaults_to_bilateral3_and_supports_nearest_and_legacy() {
        assert_eq!(parse_hit_filter(None), HitFilter::Bilateral3);
        assert_eq!(parse_hit_filter(Some("")), HitFilter::Bilateral3);
        assert_eq!(parse_hit_filter(Some("bilateral3")), HitFilter::Bilateral3);
        assert_eq!(parse_hit_filter(Some("nearest")), HitFilter::Nearest);
        assert_eq!(parse_hit_filter(Some("LEGACY")), HitFilter::Legacy);
    }

    fn f16_to_f32(bits: u16) -> f32 {
        let sign = u32::from(bits >> 15) << 31;
        let exp = u32::from((bits >> 10) & 0x1f);
        let frac = u32::from(bits & 0x3ff);
        if exp == 0 {
            if frac == 0 {
                f32::from_bits(sign)
            } else {
                let mut f = frac;
                let mut e = 127 - 14;
                while (f & 0x400) == 0 {
                    f <<= 1;
                    e -= 1;
                }
                f &= 0x3ff;
                f32::from_bits(sign | (e << 23) | (f << 13))
            }
        } else if exp == 31 {
            f32::from_bits(sign | (0xff << 23) | (frac << 13))
        } else {
            f32::from_bits(sign | ((exp + 112) << 23) | (frac << 13))
        }
    }

    fn f32_to_f16(v: f32) -> u16 {
        let bits = v.to_bits();
        let sign = ((bits >> 16) & 0x8000) as u16;
        let exp = ((bits >> 23) & 0xff) as i32;
        let frac = bits & 0x7fffff;
        if exp == 0xff {
            return sign | 0x7c00 | if frac != 0 { 1 } else { 0 };
        }
        let new_exp = exp - 112;
        if new_exp >= 31 {
            return sign | 0x7c00;
        }
        if new_exp <= 0 {
            return sign;
        }
        sign | ((new_exp as u16) << 10) | ((frac >> 13) as u16)
    }

    /// A G-buffer as the title writes one, before a camera at the origin that looks along +Z with +X to
    /// its right and +Y up.
    struct Scene {
        size: [u32; 2],
        albedo: Vec<[u8; 4]>,
        normals: Vec<[u8; 4]>,
        specular: Vec<[u8; 4]>,
        hit: Vec<f32>,
        depth: Vec<f32>,
        /// The kept water: its texels and its depth.
        water: Option<(Vec<[u8; 4]>, Vec<f32>)>,
        /// The kept finish.
        finish: Option<Vec<[u8; 4]>>,
    }

    /// The four guides, a value a pixel.
    struct Decoded {
        albedo: Vec<[f32; 4]>,
        normal_roughness: Vec<[f32; 4]>,
        specular: Vec<[f32; 4]>,
        hit: Vec<f32>,
    }

    impl Decoded {
        /// All of one pixel, to compare pixels whole.
        fn pixel(&self, at: usize) -> ([f32; 4], [f32; 4], [f32; 4], f32) {
            (self.albedo[at], self.normal_roughness[at], self.specular[at], self.hit[at])
        }
    }

    const PLANES: [f32; 2] = [0.1, 1000.0];
    const CAMERA: [[[f32; 4]; 4]; 2] =
        [[[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]; 2];

    /// The inverted depth of a surface `z` metres away along the view.
    fn depth_at(z: f32) -> f32 {
        let [near, far] = PLANES;
        (near * far / z - near) / (far - near)
    }

    /// The title's normal target: smoothness, then the octahedral normal's bytes.
    fn gloss_normal(roughness: f32, normal: [f32; 3]) -> [u8; 4] {
        let mut texel = title_oct24(normal);
        texel[0] = 1.0 - roughness;
        texel.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
    }

    impl Scene {
        /// A grey wall across the view, `z` metres away, that reflects something 12 m further.
        fn wall(size: [u32; 2], z: f32, roughness: f32) -> Self {
            let pixels = (size[0] * size[1]) as usize;
            Self {
                size,
                albedo: vec![[128, 128, 128, 255]; pixels],
                normals: vec![gloss_normal(roughness, [0.0, 0.0, -1.0]); pixels],
                specular: vec![[128, 128, 128, 255]; pixels],
                hit: vec![12.0; pixels],
                depth: vec![depth_at(z); pixels],
                water: None,
                finish: None,
            }
        }

        /// Through the pass's own recorder on the card, once for each of `cases`.
        fn decode(&self, cases: &[Extras]) -> Vec<Decoded> {
            use crate::rrraw::energy::tests::{Fixture, bytes_u16, bytes_u32};
            let mut f = Fixture::new();
            let pass = make_for_device(&f.device).expect("the decode pass");
            let colour = |f: &mut Fixture, texels: &[[u8; 4]]| {
                f.texture(self.size, DXGI_FORMAT_R8G8B8A8_UNORM, 4, &texels.concat(), READ, false)
            };
            let targets = [&self.albedo, &self.normals, &self.specular].map(|texels| colour(&mut f, texels));
            let hit: Vec<u16> = self.hit.iter().flat_map(|&d| [f32_to_f16(d), 0, 0, 0]).collect();
            let hit = f.texture(self.size, DXGI_FORMAT_R16G16B16A16_FLOAT, 8, &bytes_u16(hit), READ, false);
            let depth = bytes_u32(self.depth.iter().map(|d| d.to_bits()));
            let depth = f.texture(self.size, DXGI_FORMAT_R32_FLOAT, 4, &depth, READ, false);
            let water = self.water.as_ref().map(|(texels, depth)| kept_water::Taken {
                surface: colour(&mut f, texels),
                depth: f.texture(self.size, kept_water::DEPTH, 4, &bytes_u32(depth.iter().map(|d| d.to_bits())), READ, false),
            });
            let finish = self.finish.as_ref().map(|texels| colour(&mut f, texels));
            let reads = Reads {
                targets: targets.each_ref(),
                albedo_srgb: false,
                hit: Some((&hit, DXGI_FORMAT_R16G16B16A16_FLOAT)),
                depth: Some((&depth, DXGI_FORMAT_R32_FLOAT)),
                water: water.as_ref(),
                finish: finish.as_ref(),
            };
            let mut kept = Vec::new();
            let read: Vec<_> = cases
                .iter()
                .map(|&extras| {
                    let made = |format| output_as(&f.device, self.size, format).unwrap();
                    let outputs = Outputs {
                        albedo: made(DXGI_FORMAT_R16G16B16A16_FLOAT),
                        normal_roughness: made(DXGI_FORMAT_R16G16B16A16_FLOAT),
                        specular: made(DXGI_FORMAT_R16G16B16A16_FLOAT),
                        hit_distance: made(DXGI_FORMAT_R16_FLOAT),
                    };
                    let words = constants(self.size, PLANES, true, self.size, HitFilter::Bilateral3, &CAMERA, extras, &reads);
                    // SAFETY: the fixture's open list; a heap of this dispatch's own, kept until it ran.
                    let heap = unsafe {
                        let heap = f.device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&D3D12_DESCRIPTOR_HEAP_DESC {
                            Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                            NumDescriptors: VIEWS,
                            Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                            NodeMask: 0,
                        });
                        let heap = heap.unwrap();
                        encode(&f.device, &f.list, &pass, &heap, &reads, &outputs, &words);
                        heap
                    };
                    let read = [&outputs.albedo, &outputs.normal_roughness, &outputs.specular].map(|o| f.read(o, 8, READ));
                    let hit = f.read(&outputs.hit_distance, 2, READ);
                    kept.push((outputs, heap));
                    (read, hit)
                })
                .collect();
            f.run();
            let values = |words: Vec<u16>| words.into_iter().map(f16_to_f32).collect::<Vec<_>>();
            read.into_iter()
                .map(|(targets, hit)| {
                    let [albedo, normal_roughness, specular] = targets
                        .map(|target| values(target.u16_words()).chunks_exact(4).map(|c| c.try_into().unwrap()).collect());
                    Decoded { albedo, normal_roughness, specular, hit: values(hit.u16_words()) }
                })
                .collect()
        }
    }

    #[test]
    fn only_a_texel_with_nothing_written_gets_the_guides_of_the_sky() {
        let mut scene = Scene::wall([8, 1], 10.0, 0.5);
        let clear = [0; 4];
        let up = gloss_normal(1.0, [0.0, 0.0, 1.0]);
        assert_eq!(up[0], 0, "no smoothness, so its first byte says nothing");
        for (at, [albedo, normals, specular]) in [
            // The sky, by its depth.
            [clear, clear, clear],
            // Something in the depth that wrote nothing.
            [clear, clear, clear],
            // Black, matt and without reflectance, yet a surface: each has one byte the title wrote.
            [clear, up, clear],
            [[1, 0, 0, 0], clear, clear],
            [clear, [1, 0, 0, 0], clear],
            [clear, [0, 0, 0, 1], clear],
            [clear, clear, [0, 0, 1, 0]],
        ]
        .into_iter()
        .enumerate()
        {
            (scene.albedo[at], scene.normals[at], scene.specular[at]) = (albedo, normals, specular);
        }
        scene.depth[0] = 0.0;
        let [off, on]: [Decoded; 2] = scene
            .decode(&[Extras::default(), Extras { unwritten: true, ..Default::default() }])
            .try_into()
            .unwrap_or_else(|_| unreachable!());

        let sky = ([0.5, 0.5, 0.5, 1.0], [0.0; 4], [0.0, 0.0, 0.0, 1.0], 65504.0);
        assert_eq!((off.pixel(0), on.pixel(0)), (sky, sky));
        // As it was: a black surface that faces straight down.
        assert_eq!(off.albedo[1], [0.0, 0.0, 0.0, 1.0]);
        assert!(off.normal_roughness[1][2] < -0.99 && off.normal_roughness[1][3] == 1.0);
        assert_eq!(on.pixel(1), sky);
        for at in 2..8 {
            assert_eq!(on.pixel(at), off.pixel(at), "pixel {at} holds a surface");
            assert_ne!(on.pixel(at), sky, "pixel {at}");
        }
        assert!(parse_on(None) && parse_on(Some("1")) && !parse_on(Some(" Off ")) && !parse_on(Some("0")));
    }

    /// Normals that lean `lean` to the left and to the right in turn, as bumps a pixel wide do.
    fn bumpy(scene: &mut Scene, roughness: f32, lean: f32) {
        for (at, texel) in scene.normals.iter_mut().enumerate() {
            let (x, y) = (at as u32 % scene.size[0], at as u32 / scene.size[0]);
            let side = if (x + y) % 2 == 0 { lean } else { -lean };
            *texel = gloss_normal(roughness, [side.sin(), 0.0, -side.cos()]);
        }
    }

    #[test]
    fn bumps_raise_the_roughness_guide_of_a_smooth_surface_and_of_no_other() {
        let on = Extras { toksvig: 1.0, ..Default::default() };
        let size = [5, 5];
        let middle = 12;
        let guides = |scene: &Scene| -> [Decoded; 2] {
            scene.decode(&[Extras::default(), on]).try_into().unwrap_or_else(|_| unreachable!())
        };

        // Flat, smooth or not: nothing at all changes.
        for roughness in [0.1, 0.4] {
            let [off, on] = guides(&Scene::wall(size, 10.0, roughness));
            for at in 0..25 {
                assert_eq!(on.pixel(at), off.pixel(at), "roughness {roughness}, pixel {at}");
            }
        }

        // Smooth and bumpy: rougher, the normal between the two leans; the rest as the material has it.
        let mut wet = Scene::wall(size, 10.0, 0.1);
        bumpy(&mut wet, 0.1, 0.3);
        let [off, on] = guides(&wet);
        let ([nx, _, nz, was], [mx, _, mz, is]) = (off.normal_roughness[middle], on.normal_roughness[middle]);
        assert!((was - 0.1).abs() < 0.01, "{was}");
        // Two of the neighbours lie in its plane and lean the other way: 0.098 becomes 0.106.
        assert!((0.104..0.108).contains(&is), "{was} to {is}");
        assert!(nx.abs() > 0.28 && mx.abs() < 0.85 * nx.abs() && mz < nz, "{nx} to {mx}");
        assert!((mx * mx + mz * mz - 1.0).abs() < 0.01);
        assert_eq!((on.albedo[middle], on.specular[middle], on.hit[middle]), (off.albedo[middle], off.specular[middle], off.hit[middle]));

        // Flatter bumps, less roughness; half the strength, less of it. As steep as an edge is no bump.
        let mut flatter = Scene::wall(size, 10.0, 0.1);
        bumpy(&mut flatter, 0.1, 0.2);
        assert!((was + 0.0005..is - 0.003).contains(&guides(&flatter)[1].normal_roughness[middle][3]));
        let half = wet.decode(&[Extras { toksvig: 0.5, ..Default::default() }]);
        assert!((was + 0.002..is - 0.002).contains(&half[0].normal_roughness[middle][3]));
        let mut edges = Scene::wall(size, 10.0, 0.1);
        bumpy(&mut edges, 0.1, 0.45);
        let [off, on] = guides(&edges);
        assert_eq!(on.pixel(middle), off.pixel(middle));

        // As rough as 0.65 or more: untouched, bumps or not.
        let mut rough = Scene::wall(size, 10.0, 0.7);
        bumpy(&mut rough, 0.7, 0.3);
        let [off, on] = guides(&rough);
        assert_eq!(on.normal_roughness, off.normal_roughness);

        // The bumps around it are another surface's, far in front of its plane: this one stays as it is.
        let mut apart = Scene::wall(size, 10.0, 0.1);
        bumpy(&mut apart, 0.1, 0.3);
        for (at, depth) in apart.depth.iter_mut().enumerate() {
            if at != middle {
                *depth = depth_at(5.0);
            }
        }
        let [off, on] = guides(&apart);
        assert_eq!(on.pixel(middle), off.pixel(middle));

        for (raw, strength) in [(None, 1.0), (Some("0"), 0.0), (Some("off"), 0.0), (Some(" 0.5 "), 0.5), (Some("7"), 1.0), (Some("nan"), 1.0)] {
            assert_eq!(parse_strength(raw), strength, "{raw:?}");
        }
    }

    /// A kept surface: the title's bytes of the normal, then the mark and the roughness in 63 steps.
    fn kept_surface(mark: u8, roughness: u8, normal: [f32; 3]) -> [u8; 4] {
        let [_, r, g, b] = gloss_normal(0.0, normal);
        [r, g, b, mark << 6 | roughness]
    }

    /// `texels` with another mark.
    fn marked(texels: &[[u8; 4]], mark: u8) -> Vec<[u8; 4]> {
        texels.iter().map(|&[r, g, b, a]| [r, g, b, a & 63 | mark << 6]).collect()
    }

    #[test]
    fn a_wet_film_or_a_lacquer_takes_the_guides_of_the_rough_material_below_it() {
        // Asphalt, too rough to have a hit distance of its own. All of it is wet but for the last three.
        let size = [6, 1];
        let mut scene = Scene::wall(size, 10.0, 0.9);
        let leaning = [0.25, 0.0, -0.968];
        let film = kept_surface(1, 6, leaning);
        let texels = vec![film, film, film, [0; 4], [0, 0, 0, film[3]], kept_surface(2, 6, leaning)];
        let [dry]: [Decoded; 1] = scene.decode(&[Extras::default()]).try_into().unwrap_or_else(|_| unreachable!());
        assert_eq!(dry.hit, vec![0.0; 6], "as rough as that, no ray says how far");
        scene.finish = Some(texels.clone());
        for wet in scene.decode(&[Extras::default(), Extras { unwritten: true, toksvig: 1.0 }]) {
            for at in 0..3 {
                let (albedo, normal, specular, hit) = wet.pixel(at);
                assert_eq!(albedo, dry.albedo[at], "the asphalt's own colour shows through");
                assert!((normal[0] - 0.25).abs() < 0.003 && (normal[2] + 0.968).abs() < 0.003, "{normal:?}");
                assert!((normal[3] - 6.0 / 63.0).abs() < 0.001, "{normal:?}");
                assert_ne!(specular, dry.specular[at], "integrated over the film's lobe");
                assert!((hit - 12.0).abs() < 0.01, "a smooth surface has its rays' distance: {hit}");
            }
            for at in 3..6 {
                assert_eq!(wet.pixel(at), dry.pixel(at), "pixel {at} is dry");
            }
        }
        // Another frame's, or that of two views.
        for mark in [0, 2, 3] {
            scene.finish = Some(marked(&texels, mark));
            let left = scene.decode(&[Extras::default()]);
            assert!((0..6).all(|at| left[0].pixel(at) == dry.pixel(at)), "mark {mark}");
        }
        // Ripples in the film make it rougher, whatever the ground below; the dry ground beside it does not count.
        let mut rippled = Scene::wall([5, 5], 10.0, 0.9);
        let ripple = |at: usize| kept_surface(1, 6, [if at % 2 == 0 { 0.3 } else { -0.3 }, 0.0, -0.954]);
        rippled.finish = Some((0..25).map(ripple).collect());
        let toksvig = [Extras { toksvig: 1.0, ..Default::default() }];
        let rough = rippled.decode(&toksvig)[0].normal_roughness[12][3];
        assert!(rough > 6.0 / 63.0 + 0.004 && rough < 0.2, "{rough}");
        rippled.finish = Some((0..25).map(|at| if at == 12 { ripple(at) } else { [0; 4] }).collect());
        let alone = rippled.decode(&toksvig)[0].normal_roughness[12][3];
        assert!((alone - 6.0 / 63.0).abs() < 0.001, "{alone}");
    }

    #[test]
    fn water_in_front_takes_the_guides_and_only_that_of_its_frame() {
        // A wet floor below, with a mirror's hit; its last pixel is sky.
        let mut scene = Scene::wall([10, 1], 10.0, 0.4);
        scene.depth[9] = 0.0;
        let tilted = [0.3, 0.2, -0.933];
        let kept = |roughness: u8, normal: [f32; 3]| kept_surface(1, roughness, normal);
        let (still, wavy) = (kept(3, [0.0, 0.0, -1.0]), kept(20, tilted));
        let (near, same, deep) = (depth_at(6.0), scene.depth[0], depth_at(14.0));
        let texels = vec![
            (still, near),
            (wavy, near),
            (still, same),
            // Behind the ground, as wide apart as two depths of one surface never are.
            (still, deep),
            // No water: nothing written, no normal, no roughness, no depth, a depth that is none.
            ([0; 4], 0.0),
            ([0, 0, 0, still[3]], near),
            (kept(0, [0.0, 0.0, -1.0]), near),
            (still, 0.0),
            (still, f32::NAN),
            // Before the sky.
            (still, deep),
        ];
        let is_water = [true, true, true, false, false, false, false, false, false, true];
        let [dry]: [Decoded; 1] = scene.decode(&[Extras::default()]).try_into().unwrap_or_else(|_| unreachable!());
        let (texels, depths): (Vec<_>, Vec<_>) = texels.into_iter().unzip();
        scene.water = Some((texels.clone(), depths.clone()));
        let both = [Extras::default(), Extras { unwritten: true, toksvig: 1.0 }];
        for wet in scene.decode(&both) {
            for at in 0..10 {
                let (is, was) = (wet.pixel(at), dry.pixel(at));
                if !is_water[at] {
                    assert_eq!(is, was, "pixel {at} has no water in front");
                    continue;
                }
                let (albedo, normal, specular, hit) = is;
                let (expected, roughness) = if at == 1 { (tilted, 20.0 / 63.0) } else { ([0.0, 0.0, -1.0], 3.0 / 63.0) };
                assert_eq!((albedo, hit), ([0.0, 0.0, 0.0, 1.0], 0.0), "pixel {at}");
                for axis in 0..3 {
                    assert!((normal[axis] - expected[axis]).abs() < 0.003, "pixel {at}: {normal:?}");
                }
                assert!((normal[3] - roughness).abs() < 0.001, "pixel {at}: {normal:?}");
                // 2 % at right angles, more as the view leans; the ground's own is far above.
                assert!((0.015..0.06).contains(&specular[0]) && specular[0] == specular[1], "pixel {at}: {specular:?}");
                assert!(was.2[0] > 0.2 || at == 9);
            }
        }
        // Another frame's, or that of two views: the ground's guides, bit for bit.
        for mark in [0, 2, 3] {
            scene.water = Some((marked(&texels, mark), depths.clone()));
            let left = scene.decode(&both[..1]);
            assert!((0..10).all(|at| left[0].pixel(at) == dry.pixel(at)), "mark {mark}");
        }
    }

    #[test]
    fn bilateral3_decode_shader_preserves_mid_roughness_excludes_misses_stops_on_normals_and_sends_sky_to_fp16_max() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;

        let mut device: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(crate::host::test_adapter().as_ref(), D3D_FEATURE_LEVEL_11_0, &mut device).unwrap() };
        let device = device.unwrap();
        let pass = make_for_device(&device).expect("rrdecode PSO");

        let w = 4u32;
        let h = 1u32;
        // Pixel layout (4x1, 1:1 hit_width=4, hit_height=1, identical depth z=10 m):
        //   px 1: rough=0.50 (gloss=0.50), normal=+Z, hit=12.0 m;
        //         left neighbor px 0 is clear/miss (10000.0),
        //         right neighbor px 2 is 90-deg normal (+X) with hit=1.0 m -> BOTH excluded -> expects ~12.0 m!
        //   px 2: rough=0.50, normal=+X, hit=200.0 m;
        //         left neighbor px 1 is 90-deg normal (+Z, excluded),
        //         right neighbor px 3 is -10000.0 miss (excluded)          -> expects ~200.0 m (not 64.0 cap)!
        //   px 3: rough=0.50, normal=+Y (90 deg from px 2), hit=-10000.0   -> sky miss on surface -> expects max_hit (1000.0 m)!
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .unwrap();
            let alloc: ID3D12CommandAllocator = device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .unwrap();
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
                .unwrap();
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: VIEWS,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .unwrap();

            let make_tex = |fmt: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES| -> ID3D12Resource {
                let mut tex: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: u64::from(w),
                            Height: h,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: fmt,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            Flags: flags,
                            ..Default::default()
                        },
                        state,
                        None,
                        &mut tex,
                    )
                    .unwrap();
                tex.unwrap()
            };
            let make_buf = |ht: D3D12_HEAP_TYPE, bytes: u64, state: D3D12_RESOURCE_STATES| -> ID3D12Resource {
                let mut buf: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: ht, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                            Width: bytes,
                            Height: 1,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: DXGI_FORMAT_UNKNOWN,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                            ..Default::default()
                        },
                        state,
                        None,
                        &mut buf,
                    )
                    .unwrap();
                buf.unwrap()
            };

            let albedo = make_tex(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let normals = make_tex(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let specular = make_tex(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let hit_in = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let depth_in = make_tex(DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);

            let out_albedo = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let out_norm = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let out_spec = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let out_hit = make_tex(DXGI_FORMAT_R16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);

            let upload = make_buf(D3D12_HEAP_TYPE_UPLOAD, 2560, D3D12_RESOURCE_STATE_GENERIC_READ);
            let readback = make_buf(D3D12_HEAP_TYPE_READBACK, 512, D3D12_RESOURCE_STATE_COPY_DEST);

            let to_u8 = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let pack_norm = |gloss: f32, n: [f32; 3]| -> [u8; 4] {
                let t = title_oct24(n);
                [to_u8(gloss), to_u8(t[1]), to_u8(t[2]), to_u8(t[3])]
            };
            let mut ptr = std::ptr::null_mut();
            upload.Map(0, None, Some(&mut ptr)).unwrap();
            let buf = std::slice::from_raw_parts_mut(ptr.cast::<u8>(), 2560);
            buf.fill(0);
            // Offset 0: albedo (px 0 clear, px 1..3 non-zero)
            buf[0..16].copy_from_slice(&[
                0, 0, 0, 0,
                128, 128, 128, 255,
                128, 128, 128, 255,
                128, 128, 128, 255,
            ]);
            // Offset 512: normals + gloss (rough = 1 - gloss = 0.50 -> gloss ~ 0.50)
            let n1 = pack_norm(0.50, [0.0, 0.0, 1.0]);
            let n2 = pack_norm(0.50, [1.0, 0.0, 0.0]);
            let n3 = pack_norm(0.50, [0.0, 1.0, 0.0]);
            buf[512..528].copy_from_slice(&[
                0, 0, 0, 0,
                n1[0], n1[1], n1[2], n1[3],
                n2[0], n2[1], n2[2], n2[3],
                n3[0], n3[1], n3[2], n3[3],
            ]);
            // Offset 1024: specular
            buf[1024..1040].copy_from_slice(&[
                0, 0, 0, 0,
                128, 128, 128, 255,
                128, 128, 128, 255,
                128, 128, 128, 255,
            ]);
            // Offset 1536: hit_in RGBA16F (4 pixels * 8 bytes = 32 bytes): [10000.0, 12.0, 200.0, -10000.0]
            for (i, &val) in [10000.0_f32, 12.0, 200.0, -10000.0].iter().enumerate() {
                let hbits = f32_to_f16(val).to_le_bytes();
                buf[1536 + i * 8..1536 + i * 8 + 2].copy_from_slice(&hbits);
            }
            // Offset 2048: depth_in R32F (reversed-Z, near=0.1, far=1000.0 -> z=10m -> rz ~ 0.009901)
            let rz_10m = (0.1_f32 * 1000.0 / 10.0 - 0.1) / (1000.0 - 0.1);
            for (i, &z) in [0.0_f32, rz_10m, rz_10m, rz_10m].iter().enumerate() {
                buf[2048 + i * 4..2048 + i * 4 + 4].copy_from_slice(&z.to_le_bytes());
            }
            upload.Unmap(0, None);

            let copy_in = |dst: &ID3D12Resource, fmt: DXGI_FORMAT, offset: u64| {
                let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(dst),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let src_loc = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&upload),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: offset,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: fmt,
                                Width: w,
                                Height: h,
                                Depth: 1,
                                RowPitch: 256,
                            },
                        },
                    },
                };
                list.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
            };
            copy_in(&albedo, DXGI_FORMAT_R8G8B8A8_UNORM, 0);
            copy_in(&normals, DXGI_FORMAT_R8G8B8A8_UNORM, 512);
            copy_in(&specular, DXGI_FORMAT_R8G8B8A8_UNORM, 1024);
            copy_in(&hit_in, DXGI_FORMAT_R16G16B16A16_FLOAT, 1536);
            copy_in(&depth_in, DXGI_FORMAT_R32_FLOAT, 2048);
            list.ResourceBarrier(&[
                crate::host::transition(&albedo, D3D12_RESOURCE_STATE_COPY_DEST, READ),
                crate::host::transition(&normals, D3D12_RESOURCE_STATE_COPY_DEST, READ),
                crate::host::transition(&specular, D3D12_RESOURCE_STATE_COPY_DEST, READ),
                crate::host::transition(&hit_in, D3D12_RESOURCE_STATE_COPY_DEST, READ),
                crate::host::transition(&depth_in, D3D12_RESOURCE_STATE_COPY_DEST, READ),
            ]);

            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();
            let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * step };
            let srv = |fmt: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: fmt,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() },
                },
            };
            device.CreateShaderResourceView(Some(&albedo), Some(&srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(0));
            device.CreateShaderResourceView(Some(&normals), Some(&srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(1));
            device.CreateShaderResourceView(Some(&specular), Some(&srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(2));
            device.CreateShaderResourceView(Some(&hit_in), Some(&srv(DXGI_FORMAT_R16G16B16A16_FLOAT)), at(3));
            device.CreateShaderResourceView(Some(&depth_in), Some(&srv(DXGI_FORMAT_R32_FLOAT)), at(4));
            device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(kept_water::SURFACE)), at(5));
            device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(kept_water::DEPTH)), at(6));
            device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(kept_water::SURFACE)), at(7));
            for (i, (tex, fmt)) in [
                (&out_albedo, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&out_norm, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&out_spec, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&out_hit, DXGI_FORMAT_R16_FLOAT),
            ]
            .into_iter()
            .enumerate()
            {
                let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: fmt,
                    ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 },
                    },
                };
                device.CreateUnorderedAccessView(Some(tex), None::<&ID3D12Resource>, Some(&uav), at(SRVS + i));
            }

            let id_cam = [
                [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ],
                [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ],
            ];
            let flags = 1u32 | (1u32 << 1) | (1u32 << 2) | ((HitFilter::Bilateral3 as u32) << 3);
            let mut words = [0u32; 20];
            words[..7].copy_from_slice(&[w, h, flags, 0.1_f32.to_bits(), 1000.0_f32.to_bits(), w, h]);
            words[8..].copy_from_slice(&camera_constants(&id_cam));

            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(&pass.pso);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.Dispatch(1, 1, 1);

            list.ResourceBarrier(&[crate::host::transition(
                &out_hit,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&readback),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: DXGI_FORMAT_R16_FLOAT,
                            Width: w,
                            Height: h,
                            Depth: 1,
                            RowPitch: 256,
                        },
                    },
                },
            };
            let src_loc = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&out_hit),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            list.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
            list.Close().unwrap();

            let cmd: ID3D12CommandList = windows::core::Interface::cast(&list).unwrap();
            queue.ExecuteCommandLists(&[Some(cmd)]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            queue.Signal(&fence, 1).unwrap();
            while fence.GetCompletedValue() < 1 {
                std::thread::yield_now();
            }

            let mut rb_ptr = std::ptr::null_mut();
            readback.Map(0, None, Some(&mut rb_ptr)).unwrap();
            let raw = std::slice::from_raw_parts(rb_ptr.cast::<u16>(), 4);
            let got: [f32; 4] = std::array::from_fn(|i| f16_to_f32(raw[i]));
            readback.Unmap(0, None);

            assert_eq!(got[0], 65504.0, "a sky texel by depth must write FP16 max, got {got:?}");
            assert!(
                (got[1] - 12.0).abs() < 0.25,
                "rough=0.50 must preserve 12.0 m hit and block 90-deg neighbor & 10000 miss, got {got:?}"
            );
            assert!(
                (got[2] - 200.0).abs() < 2.0,
                "200.0 m hit must not cap at 64.0 m and must block 90-deg neighbor & -10000 miss, got {got:?}"
            );
            assert!(
                (got[3] - 1000.0).abs() < 1.0,
                "surface pixel with -10000.0 sky miss must output max_hit (1000.0 m), never 0.0, got {got:?}"
            );
        }
    }

    #[test]
    fn sky_miss_hit_distance_maps_to_max_hit_and_a_depth_sky_texel_to_fp16_max_on_d3d12() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;

        let mut device: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(crate::host::test_adapter().as_ref(), D3D_FEATURE_LEVEL_11_0, &mut device).unwrap() };
        let device = device.unwrap();
        let pass = make_for_device(&device).expect("rrdecode PSO");

        // 5x1 layout (depth z=20 m on surface pixels, roughness=0.05 / smoothness=0.95):
        //   px 1: surface normal=+Z, rough=0.05, hit=+10000.0 (sky miss)        -> max_hit (1000.0 >= 500.0)
        //   px 2: surface normal=+X, rough=0.05, hit=-10000.0 (sky miss)        -> max_hit (1000.0 >= 500.0)
        //   px 3: surface normal=+Y, rough=0.05, hit=100.0 m (adj px4 miss)     -> 100.0 m (miss never smears real hit!)
        //   px 4: surface normal=+Y, rough=0.05, hit=-10000.0 (adj px3 hit)     -> max_hit 1000.0 m (center miss never 0.0!)
        // Verified under BOTH Bilateral3 (far=1000.0) and Nearest (far=0.0 infinite reverse-Z -> 1000.0).
        let w = 5u32;
        let h = 1u32;
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .unwrap();
            let alloc: ID3D12CommandAllocator = device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .unwrap();
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
                .unwrap();
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: VIEWS,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .unwrap();

            let make_tex = |fmt: DXGI_FORMAT, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES| -> ID3D12Resource {
                let mut tex: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: u64::from(w),
                            Height: h,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: fmt,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            Flags: flags,
                            ..Default::default()
                        },
                        state,
                        None,
                        &mut tex,
                    )
                    .unwrap();
                tex.unwrap()
            };
            let make_buf = |ht: D3D12_HEAP_TYPE, bytes: u64, state: D3D12_RESOURCE_STATES| -> ID3D12Resource {
                let mut buf: Option<ID3D12Resource> = None;
                device
                    .CreateCommittedResource(
                        &D3D12_HEAP_PROPERTIES { Type: ht, ..Default::default() },
                        D3D12_HEAP_FLAG_NONE,
                        &D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                            Width: bytes,
                            Height: 1,
                            DepthOrArraySize: 1,
                            MipLevels: 1,
                            Format: DXGI_FORMAT_UNKNOWN,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                            ..Default::default()
                        },
                        state,
                        None,
                        &mut buf,
                    )
                    .unwrap();
                buf.unwrap()
            };

            let albedo = make_tex(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let normals = make_tex(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let specular = make_tex(DXGI_FORMAT_R8G8B8A8_UNORM, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let hit_in = make_tex(DXGI_FORMAT_R16_FLOAT, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
            let depth_in = make_tex(DXGI_FORMAT_R32_FLOAT, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);

            let out_albedo = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let out_norm = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let out_spec = make_tex(DXGI_FORMAT_R16G16B16A16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let out_hit = make_tex(DXGI_FORMAT_R16_FLOAT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);

            let upload = make_buf(D3D12_HEAP_TYPE_UPLOAD, 4096, D3D12_RESOURCE_STATE_GENERIC_READ);
            let readback = make_buf(D3D12_HEAP_TYPE_READBACK, 2048, D3D12_RESOURCE_STATE_COPY_DEST);

            let encode_norm = |smooth: f32, n: [f32; 3]| -> [u8; 4] {
                let t = title_oct24(n);
                [
                    (smooth.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (t[1] * 255.0).round() as u8,
                    (t[2] * 255.0).round() as u8,
                    (t[3] * 255.0).round() as u8,
                ]
            };
            let n_z = encode_norm(0.95, [0.0, 0.0, 1.0]);
            let n_x = encode_norm(0.95, [1.0, 0.0, 0.0]);
            let n_y = encode_norm(0.95, [0.0, 1.0, 0.0]);

            // Reverse-Z depth for z=20 m with near=0.1, far=1000.0: rz = (0.1*(1000-20))/(20*(1000-0.1))
            let rz_20 = (0.1_f32 * (1000.0 - 20.0)) / (20.0 * (1000.0 - 0.1));
            let depths: [f32; 5] = [0.0, rz_20, rz_20, rz_20, rz_20];
            let hits: [u16; 5] = [
                f32_to_f16(10000.0),
                f32_to_f16(10000.0),
                f32_to_f16(-10000.0),
                f32_to_f16(100.0),
                f32_to_f16(-10000.0),
            ];

            let mut ptr = std::ptr::null_mut();
            upload.Map(0, None, Some(&mut ptr)).unwrap();
            let buf = std::slice::from_raw_parts_mut(ptr.cast::<u8>(), 4096);
            buf.fill(0);
            // Offsets: albedo@0, normals@512, specular@1024, hit@1536, depth@2048
            let albedos: [[u8; 4]; 5] = [[0, 0, 0, 0], [30, 35, 45, 255], [30, 35, 45, 255], [30, 35, 45, 255], [30, 35, 45, 255]];
            let norms: [[u8; 4]; 5] = [[0, 0, 0, 0], n_z, n_x, n_y, n_y];
            let specs: [[u8; 4]; 5] = [[0, 0, 0, 0], [180, 180, 180, 255], [180, 180, 180, 255], [180, 180, 180, 255], [180, 180, 180, 255]];
            for i in 0..5 {
                buf[i * 4..i * 4 + 4].copy_from_slice(&albedos[i]);
                buf[512 + i * 4..512 + i * 4 + 4].copy_from_slice(&norms[i]);
                buf[1024 + i * 4..1024 + i * 4 + 4].copy_from_slice(&specs[i]);
                buf[1536 + i * 2..1536 + i * 2 + 2].copy_from_slice(&hits[i].to_le_bytes());
                buf[2048 + i * 4..2048 + i * 4 + 4].copy_from_slice(&depths[i].to_le_bytes());
            }
            upload.Unmap(0, None);

            let copy_in = |dst: &ID3D12Resource, fmt: DXGI_FORMAT, off: u64| {
                let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(dst),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                let src_loc = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&upload),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: off,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: fmt,
                                Width: w,
                                Height: h,
                                Depth: 1,
                                RowPitch: 256,
                            },
                        },
                    },
                };
                list.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
            };
            copy_in(&albedo, DXGI_FORMAT_R8G8B8A8_UNORM, 0);
            copy_in(&normals, DXGI_FORMAT_R8G8B8A8_UNORM, 512);
            copy_in(&specular, DXGI_FORMAT_R8G8B8A8_UNORM, 1024);
            copy_in(&hit_in, DXGI_FORMAT_R16_FLOAT, 1536);
            copy_in(&depth_in, DXGI_FORMAT_R32_FLOAT, 2048);

            let to_srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            list.ResourceBarrier(&[
                crate::host::transition(&albedo, D3D12_RESOURCE_STATE_COPY_DEST, to_srv),
                crate::host::transition(&normals, D3D12_RESOURCE_STATE_COPY_DEST, to_srv),
                crate::host::transition(&specular, D3D12_RESOURCE_STATE_COPY_DEST, to_srv),
                crate::host::transition(&hit_in, D3D12_RESOURCE_STATE_COPY_DEST, to_srv),
                crate::host::transition(&depth_in, D3D12_RESOURCE_STATE_COPY_DEST, to_srv),
            ]);

            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let base = heap.GetCPUDescriptorHandleForHeapStart().ptr;
            let at = |i: usize| D3D12_CPU_DESCRIPTOR_HANDLE { ptr: base + i * step };
            let srv = |fmt: DXGI_FORMAT| D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: fmt,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() },
                },
            };
            device.CreateShaderResourceView(Some(&albedo), Some(&srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(0));
            device.CreateShaderResourceView(Some(&normals), Some(&srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(1));
            device.CreateShaderResourceView(Some(&specular), Some(&srv(DXGI_FORMAT_R8G8B8A8_UNORM)), at(2));
            device.CreateShaderResourceView(Some(&hit_in), Some(&srv(DXGI_FORMAT_R16_FLOAT)), at(3));
            device.CreateShaderResourceView(Some(&depth_in), Some(&srv(DXGI_FORMAT_R32_FLOAT)), at(4));
            device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(kept_water::SURFACE)), at(5));
            device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(kept_water::DEPTH)), at(6));
            device.CreateShaderResourceView(None::<&ID3D12Resource>, Some(&srv(kept_water::SURFACE)), at(7));
            for (i, (tex, fmt)) in [
                (&out_albedo, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&out_norm, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&out_spec, DXGI_FORMAT_R16G16B16A16_FLOAT),
                (&out_hit, DXGI_FORMAT_R16_FLOAT),
            ]
            .into_iter()
            .enumerate()
            {
                let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: fmt,
                    ViewDimension: D3D12_UAV_DIMENSION_TEXTURE2D,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Texture2D: D3D12_TEX2D_UAV { MipSlice: 0, PlaneSlice: 0 },
                    },
                };
                device.CreateUnorderedAccessView(Some(tex), None::<&ID3D12Resource>, Some(&uav), at(SRVS + i));
            }

            let id_cam = [
                [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ],
                [
                    [1.0, 0.0, 0.0, 0.0],
                    [0.0, 1.0, 0.0, 0.0],
                    [0.0, 0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.0, 1.0],
                ],
            ];
            let copy_hit_to = |offset: u64| {
                let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&readback),
                    Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                        PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                            Offset: offset,
                            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                Format: DXGI_FORMAT_R16_FLOAT,
                                Width: w,
                                Height: h,
                                Depth: 1,
                                RowPitch: 256,
                            },
                        },
                    },
                };
                let src_loc = D3D12_TEXTURE_COPY_LOCATION {
                    pResource: std::mem::transmute_copy(&out_hit),
                    Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                    Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
                };
                list.CopyTextureRegion(&dst_loc, 0, 0, 0, &src_loc, None);
            };

            // Pass 0: Bilateral3 with far_plane = 1000.0
            let flags_bilat = 1u32 | (1u32 << 1) | (1u32 << 2) | ((HitFilter::Bilateral3 as u32) << 3);
            let mut words = [0u32; 20];
            words[..7].copy_from_slice(&[w, h, flags_bilat, 0.1_f32.to_bits(), 1000.0_f32.to_bits(), w, h]);
            words[8..].copy_from_slice(&camera_constants(&id_cam));

            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&pass.root);
            list.SetPipelineState(&pass.pso);
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.SetComputeRootDescriptorTable(1, heap.GetGPUDescriptorHandleForHeapStart());
            list.Dispatch(1, 1, 1);

            list.ResourceBarrier(&[crate::host::transition(
                &out_hit,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            copy_hit_to(0);

            // Pass 1: Nearest with far_plane = 0.0 (infinite reverse-Z -> fallback 1000.0 m)
            list.ResourceBarrier(&[crate::host::transition(
                &out_hit,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )]);
            let flags_near = 1u32 | (1u32 << 1) | (1u32 << 2) | ((HitFilter::Nearest as u32) << 3);
            words[2] = flags_near;
            words[4] = 0.0_f32.to_bits();
            list.SetComputeRoot32BitConstants(0, words.len() as u32, words.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);

            list.ResourceBarrier(&[crate::host::transition(
                &out_hit,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            copy_hit_to(512);
            list.Close().unwrap();

            let cmd: ID3D12CommandList = windows::core::Interface::cast(&list).unwrap();
            queue.ExecuteCommandLists(&[Some(cmd)]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            queue.Signal(&fence, 1).unwrap();
            while fence.GetCompletedValue() < 1 {
                std::thread::yield_now();
            }

            let mut rb_ptr = std::ptr::null_mut();
            readback.Map(0, None, Some(&mut rb_ptr)).unwrap();
            let rb = std::slice::from_raw_parts(rb_ptr.cast::<u8>(), 1024);
            let read_row = |base: usize| -> [f32; 5] {
                std::array::from_fn(|i| {
                    let o = base + i * 2;
                    f16_to_f32(u16::from_le_bytes([rb[o], rb[o + 1]]))
                })
            };
            let bilat = read_row(0);
            let near = read_row(512);
            readback.Unmap(0, None);

            // Bilateral3 invariants
            assert_eq!(bilat[0], 65504.0, "a sky texel by depth must write FP16 max, got {bilat:?}");
            assert!(bilat[1] >= 500.0 && (bilat[1] - 1000.0).abs() < 1.0, "surface +10000 miss -> max_hit, got {bilat:?}");
            assert!(bilat[2] >= 500.0 && (bilat[2] - 1000.0).abs() < 1.0, "surface -10000 miss -> max_hit, got {bilat:?}");
            assert!((bilat[3] - 100.0).abs() < 1.0, "real 100m hit adjacent to sky miss must stay 100.0m (no miss smear), got {bilat:?}");
            assert!(bilat[4] >= 500.0 && (bilat[4] - 1000.0).abs() < 1.0, "center sky miss adjacent to 100m hit must output max_hit (1000.0m), got {bilat:?}");

            // Nearest + infinite reverse-Z (far_plane=0.0 -> 1000.0 m) invariants
            assert_eq!(near[0], 65504.0, "a nearest sky texel by depth must write FP16 max, got {near:?}");
            assert!(near[1] >= 500.0 && (near[1] - 1000.0).abs() < 1.0, "nearest +10000 miss -> 1000.0, got {near:?}");
            assert!(near[2] >= 500.0 && (near[2] - 1000.0).abs() < 1.0, "nearest -10000 miss -> 1000.0, got {near:?}");
            assert!((near[3] - 100.0).abs() < 1.0, "nearest valid 100m hit preserved, got {near:?}");
            assert!(near[4] >= 500.0 && (near[4] - 1000.0).abs() < 1.0, "nearest -10000 miss -> 1000.0, got {near:?}");
        }
    }

    #[test]
    fn ring_depth_gates_on_vram_and_4k_render_size() {
        // <= 12 GiB: always 1 slot (even below 4K).
        assert_eq!(ring_depth_for(8_192, [1920, 1080]), 1);
        assert_eq!(ring_depth_for(12_282, [2560, 1440]), 1);
        assert_eq!(ring_depth_for(13_312, [3840, 2160]), 1);
        // <= 16 GiB: 2 slots below 4K, 1 slot at 4K (DLAA).
        assert_eq!(ring_depth_for(16_303, [2560, 1440]), 2);
        assert_eq!(ring_depth_for(17_408, [2560, 1440]), 2);
        assert_eq!(ring_depth_for(16_303, [3840, 2160]), 1);
        assert_eq!(ring_depth_for(17_408, [3840, 2160]), 1);
        // > 16 GiB (and unknown VRAM 0): 3 slots below 4K, 2 slots at 4K.
        assert_eq!(ring_depth_for(24_576, [2560, 1440]), 3);
        assert_eq!(ring_depth_for(32_607, [2560, 1440]), 3);
        assert_eq!(ring_depth_for(32_607, [3840, 2160]), 2);
        assert_eq!(ring_depth_for(0, [2560, 1440]), 3);
        assert_eq!(ring_depth_for(0, [3840, 2160]), 2);
    }

    #[test]
    fn output_ring_grows_lazily_and_reuses_existing_slots_on_transient_oom() {
        let lock: Mutex<Option<OutputRing<usize>>> = Mutex::new(None);
        let mut allocs = 0usize;

        // First call allocates slot 0 only (not all 3 upfront).
        let (s0, retired, disc) =
            acquire_output_slot(&lock, [2560, 1440], 3, 2, || -> Result<usize, &'static str> {
                let id = allocs;
                allocs += 1;
                Ok(id)
            })
            .unwrap();
        assert_eq!((s0, allocs, retired.len(), disc), (0, 1, 0, None));

        // Second call hits transient OOM: reuses slot 0 cleanly instead of failing!
        let (s_oom, _, _) =
            acquire_output_slot(&lock, [2560, 1440], 3, 2, || -> Result<usize, &'static str> {
                Err("oom")
            })
            .unwrap();
        assert_eq!((s_oom, allocs), (0, 1));

        // Cooldown suppresses 2 retries (reusing slot 0 without calling allocator).
        for _ in 0..2 {
            let (s, _, _) = acquire_output_slot(&lock, [2560, 1440], 3, 2, || -> Result<usize, &'static str> {
                panic!("allocator must not run during growth cooldown");
            })
            .unwrap();
            assert_eq!(s, 0);
        }

        // After cooldown expires, lazy growth resumes up to cap=3, then rotates 0, 1, 2 without back-to-back reuse.
        let mut seq = Vec::new();
        for _ in 0..8 {
            let (s, _, _) =
                acquire_output_slot(&lock, [2560, 1440], 3, 2, || -> Result<usize, &'static str> {
                    let id = allocs;
                    allocs += 1;
                    Ok(id)
                })
                .unwrap();
            seq.push(s);
        }
        assert_eq!(allocs, 3, "must allocate at most cap=3 slots lazily");
        assert_eq!(seq, vec![1, 2, 0, 1, 2, 0, 1, 2]);

        // Resize to 4K (cap=1): retires old 1440p ring even if slot 0 fails transiently, returning Err.
        let err = acquire_output_slot(&lock, [3840, 2160], 1, 2, || -> Result<usize, &'static str> {
            Err("oom at 4k")
        })
        .unwrap_err();
        assert_eq!(err.0, "oom at 4k");
        assert_eq!(err.1.len(), 1, "mismatched old ring must be retired on resize OOM");
        assert_eq!(err.1[0].size, [2560, 1440]);
    }
}
