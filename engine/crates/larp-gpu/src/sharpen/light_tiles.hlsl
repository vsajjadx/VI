// Native lighting has 8x8 work tiles. Correct boundary steps and isolated
// one-frame loss of illumination before reconstruction.
cbuffer Params : register(b0) {
    uint g_width;
    uint g_height;
    uint g_inverted;
    uint g_useHistory;
    float2 g_scale;
    float g_exposureRatio;
    uint g_unused;
};
Texture2D<float4> g_src : register(t0);
Texture2D<float> g_depth : register(t1);
Texture2D<float2> g_motion : register(t2);
Texture2D<float4> g_history : register(t3);
RWTexture2D<float4> g_dst : register(u0);
RWTexture2D<float4> g_next : register(u1);

float3 rgb(int2 p) { return max(0.0, g_src.Load(int3(p, 0)).rgb); }
float z(int2 p) {
    float v = g_depth.Load(int3(p, 0));
    return g_inverted ? v : 1.0 - v;
}
float peak(float3 c) { return max(c.r, max(c.g, c.b)); }
float work(float3 c) {
    float y = dot(c, float3(0.2126, 0.7152, 0.0722));
    return sqrt(y / (1.0 + y));
}

// Each lane represents the inner edge of one row/column and looks outwards.
// Opposite tiles make the same decision with opposite signs.
void estimate(int2 p, int2 n, out float4 result) {
    result = 0.0;
    int2 q = p + n;
    int2 size = int2(g_width, g_height);
    if (any(p < 0) || any(p >= size) || any(p - 2*n < 0) || any(p - 2*n >= size)
        || any(q + 2*n < 0) || any(q + 2*n >= size)) return;
    float3 a = rgb(p), b = rgb(q);
    float l = work(a), r = work(b);
    float d = r - l;
    float edge = abs(d);
    const float noise = 4.0 / 255.0;
    if (edge <= noise || min(l, r) < 0.012 || max(l, r) > 0.985) return;

    float zl = z(p), zr = z(q);
    if (min(zl,zr) <= 0.0 || abs(zl-zr) > 0.012 * min(zl,zr)) return;
    float3 chroma = abs(a / max(peak(a), 1e-6) - b / max(peak(b), 1e-6));
    float gain = saturate((0.42 - peak(chroma)) / 0.20);
    float l1 = work(rgb(p-n)), r1 = work(rgb(q+n));
    float h = max(max(abs(l-l1), abs(r-r1)),
                  max(abs(l1-work(rgb(p-2*n))), abs(r1-work(rgb(q+2*n)))));
    gain *= saturate((edge - 2.0*h - noise) / noise);
    if (gain <= 0.0) return;

    // A real two-tone marking has flat shoulders. A light footprint varies
    // across or along the seam. Also require a matching step on both sides
    // along the tangent, so isolated detail cannot spread into the tile.
    int2 t = abs(n.yx);
    if (any(p-t < 0) || any(p+t >= size)) return;
    float dm = work(rgb(q-t)) - work(rgb(p-t));
    float dp = work(rgb(q+t)) - work(rgb(p+t));
    float support = min(sign(d)*dm, sign(d)*dp);
    gain *= saturate((support / edge - 0.12) * 4.0);
    float variation = max(h, max(abs(dm-d), abs(dp-d)));
    gain *= saturate((variation / edge - 0.008) * 40.0);
    result = float4(sign(d) * (edge-h) * gain, zl, l, r);
}

groupshared float4 edges[32];
groupshared uint dimmed;
groupshared uint stableRing;

// Only the same stationary surface can lend a brightness estimate. Never
// import RGB or alpha or follow a moving silhouette across the frame.
bool stationary(int2 p, float depth, float lastDepth) {
    float2 v = g_motion.Load(int3(p, 0)) * g_scale;
    return all(abs(v) < 0.20) && min(depth, lastDepth) > 0.0
        && abs(depth - lastDepth) < 0.005 * min(depth, lastDepth);
}

float previousY(float y) {
    return y * sqrt(g_exposureRatio / max(1e-5, 1.0 + y*y*(g_exposureRatio-1.0)));
}

bool stableProbe(int2 p) {
    bool valid = all(p >= 0) && all(p < int2(g_width, g_height));
    p = clamp(p, int2(0,0), int2(g_width, g_height)-1);
    float4 h = g_history.Load(int3(p, 0));
    return valid && stationary(p, z(p), h.y) && abs(work(rgb(p))-previousY(h.x)) < 0.032;
}

float ramp(float4 e, uint distance, float depth, float y) {
    bool active = e.x != 0.0 && abs(depth-e.y) <= 0.012 * (distance+1) * e.y;
    // Don't carry an estimate over another detail within its four-pixel support.
    float trust = saturate(2.0 - abs(y-e.z) / max(0.012, 0.3*abs(e.w-e.z)));
    return active ? e.x * trust * (0.4375 - 0.125*distance) : 0.0;
}

[numthreads(8, 8, 1)]
void main(uint3 tid : SV_DispatchThreadID, uint3 local : SV_GroupThreadID, uint lane : SV_GroupIndex) {
    if (lane == 0) {
        dimmed = 0;
        stableRing = 0;
    }
    if (lane < 32) {
        int2 origin = int2(tid.xy - local.xy);
        int2 edge = int2((lane & 8) ? 7 : 0, lane & 7);
        int2 n = int2((lane & 8) ? 1 : -1, 0);
        float4 result;
        estimate(origin + ((lane < 16) ? edge : edge.yx), (lane < 16) ? n : n.yx, result);
        edges[lane] = result;
    }
    GroupMemoryBarrierWithGroupSync();
    int2 p = int2(tid.xy);
    bool inside = tid.x < g_width && tid.y < g_height;
    float4 c = inside ? g_src.Load(int3(p, 0)) : 0.0;
    float depth = inside ? z(p) : 0.0;
    float raw = work(max(0.0, c.rgb));
    // Two 5-bit chromaticities fit exactly in half precision. Object colour
    // changes can occur at zero velocity, even on a surface of equal depth.
    float3 posRGB = max(0.0, c.rgb);
    uint2 chroma = uint2(round(31.0 * posRGB.rg / max(1e-6, dot(posRGB, 1.0.xxx))));
    float last = 0.0;
    bool candidate = false;
    if (g_useHistory && inside) {
        float4 h = g_history.Load(int3(p, 0));
        last = previousY(h.x);
        float drop = last-raw;
        uint2 prevChroma = uint2(uint(h.w) & 31, uint(h.w) >> 5);
        bool sameHue = all(abs(int2(chroma) - int2(prevChroma)) <= 5);
        candidate = h.z == 0 && sameHue && raw > 0.012 && last < 0.985 && stationary(p, depth, h.y)
            && drop > max(0.012, last*0.045) && drop < 0.56;
        if (candidate) InterlockedAdd(dimmed, 1);
    }
    GroupMemoryBarrierWithGroupSync();
    // At least half the tile must dim together. Require a stable surround
    // outside the local tile cluster, excluding global fades and cuts.
    if (dimmed >= 32 && lane < 8) {
        int2 axis = int2(1, (int(lane & 3) - 1));
        if ((lane & 3) == 3) axis = int2(0,1);
        int2 center = p - int2(local.xy) + 4;
        if (stableProbe(center + axis * ((lane < 4) ? 24 : -24))) InterlockedAdd(stableRing, 1);
    }
    GroupMemoryBarrierWithGroupSync();
    if (!inside) return;
    float4 ex = edges[local.y + ((local.x < 4) ? 0 : 8)];
    float4 ey = edges[local.x + ((local.y < 4) ? 16 : 24)];
    float y = raw;
    bool held = candidate && stableRing >= 3;
    if (held) {
        y = last;
    } else if (ex.x != 0.0 || ey.x != 0.0) {
        float dx = ramp(ex, min(local.x, 7-local.x), depth, y);
        float dy = ramp(ey, min(local.y, 7-local.y), depth, y);
        // Never apply two full corrections at a corner or overshoot the
        // opposite shoulder. Preserve hue, alpha and all untouched samples.
        float delta = clamp(dx+dy, min(0.0,min(dx,dy)), max(0.0,max(dx,dy)));
        y = clamp(y+delta, min(y, min(ex.w,ey.w)), max(y, max(ex.w,ey.w)));
    }
    if (y != raw && raw > 0.0) {
        float ratio = (y*y * (1.0-raw*raw)) / max(raw*raw * (1.0-y*y), 1e-8);
        c.rgb *= clamp(ratio, 0.25, held ? 16.0 : 6.0);
    }
    // A persistent lighting change is accepted on the very next frame.
    g_next[p] = float4(y, depth, held ? 1.0 : 0.0, chroma.x + 32*chroma.y);
    g_dst[p] = c;
}
