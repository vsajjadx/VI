// SPDX-FileCopyrightText: Copyright 2026 Lemon Project
// SPDX-License-Identifier: GPL-3.0-or-later
// D3D12 port of shadPS4's lemon_fg_{luma,search,median,project,still,generate}.comp
// (Lemon frame generation, shadPS4 revision 4210b85c2228412f95f18d66b972cb59fe6fe401).

// The original GLSL push constants, in order, packed as 12 DWORDs. Floating
// point entries are provided as their bits. Inputs use the original sampled
// image order (t0 through t3); Search and Generate also read the scene-cut
// flag at t4. All passes write the single UAV at u0.
cbuffer Parameters : register(b0) {
    uint4 words0;
    uint4 words1;
    uint4 words2;
};

Texture2D<float4> input0 : register(t0);
Texture2D<float4> input1 : register(t1);
Texture2D<float4> input2 : register(t2);
Texture2D<float4> input3 : register(t3);
Texture2D<float4> cut_flag : register(t4);
RWTexture2D<float4> output_image : register(u0);
SamplerState linear_clamp : register(s0);

static const int BLOCK = 8;
static const int PIXELS = BLOCK * BLOCK;
static const int SEARCH_RADIUS = 6;
static const int SEARCH_SIDE = SEARCH_RADIUS * 2 + 1;
static const int EXHAUSTIVE_CANDIDATES = SEARCH_SIDE * SEARCH_SIDE + 1;
static const int CANDIDATES_PER_INVOCATION = (EXHAUSTIVE_CANDIDATES + PIXELS - 1) / PIXELS;
static const int PROJECT_ITERATIONS = 4;
static const float STILL_MAX = 2.0 / 255.0;

bool IsSceneCut() {
    return cut_flag.Load(int3(0, 0, 0)).r >= 0.5;
}

float3 LumaTap(float2 position, int2 size) {
    return input0.SampleLevel(linear_clamp, position / float2(size), 0).rgb;
}

[numthreads(8, 8, 1)]
void Luma(uint3 id : SV_DispatchThreadID) {
    const int2 source_size = int2(words0.xy);
    const int2 destination_size = int2(words0.zw);
    const int2 texel = int2(id.xy);
    if (any(texel >= destination_size)) {
        return;
    }
    const float2 scale = float2(source_size) / float2(destination_size);
    const float2 centre = (float2(texel) + 0.5) * scale;
    float luma;
    if (words1.x == 0) {
        // Four bilinear taps form a 4x4 box at the default 4x reduction.
        const float2 offset = scale * 0.25;
        const float3 sum = LumaTap(centre + float2(-offset.x, -offset.y), source_size) +
                           LumaTap(centre + float2( offset.x, -offset.y), source_size) +
                           LumaTap(centre + float2(-offset.x,  offset.y), source_size) +
                           LumaTap(centre + float2( offset.x,  offset.y), source_size);
        luma = dot(sum * 0.25, float3(0.299, 0.587, 0.114));
    } else {
        luma = LumaTap(centre, source_size).r;
    }
    output_image[texel] = float4(luma, 0.0, 0.0, 0.0);
}

// The shadPS4 scene signature (see vi_fg.hlsl), compared directly on the GPU
// for the two frames already in Lemon's history. Dispatch 1x1x1.
static const uint SIGNATURE_MAX_SIDE = 48;
static const uint OFFSET_SIDE = 7;
static const float SIGNATURE_OFFSETS[OFFSET_SIDE] = {-1.0, -0.5, -0.25, 0.0, 0.25, 0.5, 1.0};
groupshared float signature_difference[PIXELS];
// Packed RGB keeps both grids within the shader model 5.1 shared-memory limit.
groupshared uint older_signature[SIGNATURE_MAX_SIDE * SIGNATURE_MAX_SIDE];
groupshared uint newer_signature[SIGNATURE_MAX_SIDE * SIGNATURE_MAX_SIDE];
groupshared uint motion_aligns_signature;

uint PackSignature(float3 color) {
    const uint3 rgb = uint3(round(saturate(color) * 255.0));
    return rgb.x | (rgb.y << 8) | (rgb.z << 16);
}

float3 UnpackSignature(uint color) {
    return float3(uint3(color, color >> 8, color >> 16) & 255) / 255.0;
}

bool SignatureAligns(uint2 size, float2 shift, float limit) {
    const int2 first = max(int2(ceil(-shift)), 0);
    const int2 end = min(int2(size), int2(floor(float2(size - 1) - shift)) + 1);
    const int2 overlap = max(end - first, 0);
    const uint cells = uint(overlap.x * overlap.y);
    // A match must cover most of the picture instead of a small region.
    if (cells * 5 < size.x * size.y * 4) {
        return false;
    }

    const float max_error = limit * (3.0 * float(cells));
    const int2 shift_floor = int2(floor(shift));
    const float2 part = frac(shift);
    float error = 0.0;
    for (int y = first.y; y < end.y; ++y) {
        const uint above = uint(y + shift_floor.y) * size.x;
        const uint below = min(uint(y + shift_floor.y + 1), size.y - 1) * size.x;
        for (int x = first.x; x < end.x; ++x) {
            const uint left = uint(x + shift_floor.x);
            const uint right = min(left + 1, size.x - 1);
            const float3 a = UnpackSignature(older_signature[uint(y) * size.x + uint(x)]);
            const float3 top = lerp(UnpackSignature(newer_signature[above + left]),
                                    UnpackSignature(newer_signature[above + right]), part.x);
            const float3 bottom = lerp(UnpackSignature(newer_signature[below + left]),
                                       UnpackSignature(newer_signature[below + right]), part.x);
            error += dot(abs(a - lerp(top, bottom, part.y)), float3(1.0, 1.0, 1.0));
            if (error > max_error) {
                return false;
            }
        }
    }
    return true;
}

[numthreads(8, 8, 1)]
void SceneCut(uint invocation : SV_GroupIndex) {
    uint2 size = max(words0.xy / 2, 1);
    while (max(size.x, size.y) > SIGNATURE_MAX_SIDE) {
        size = max(size / 2, 1);
    }
    const uint count = size.x * size.y;
    float difference = 0.0;
    for (uint index = invocation; index < count; index += PIXELS) {
        const uint2 cell = uint2(index % size.x, index / size.x);
        float3 a = 0.0;
        float3 c = 0.0;
        [unroll]
        for (uint y = 0; y < 4; ++y) {
            [unroll]
            for (uint x = 0; x < 4; ++x) {
                const float2 uv = (float2(cell) + (float2(x, y) + 0.5) * 0.25) / float2(size);
                a += input0.SampleLevel(linear_clamp, uv, 0).rgb;
                c += input1.SampleLevel(linear_clamp, uv, 0).rgb;
            }
        }
        difference += dot(abs(a - c), float3(1.0, 1.0, 1.0)) / (16.0 * 3.0);
        older_signature[index] = PackSignature(a / 16.0);
        newer_signature[index] = PackSignature(c / 16.0);
    }
    signature_difference[invocation] = difference;
    GroupMemoryBarrierWithGroupSync();
    [unroll]
    for (uint step = PIXELS / 2; step > 0; step >>= 1) {
        if (invocation < step) {
            signature_difference[invocation] += signature_difference[invocation + step];
        }
        GroupMemoryBarrierWithGroupSync();
    }
    if (signature_difference[0] <= 0.08 * float(count)) {
        if (invocation == 0) {
            output_image[uint2(0, 0)] = float4(0.0, 0.0, 0.0, 0.0);
        }
        return;
    }

    // A pan can move many high-contrast cells without replacing the scene.
    // In that case a small translation should make most cells agree again.
    if (invocation == 0) {
        motion_aligns_signature = 0;
    }
    GroupMemoryBarrierWithGroupSync();
    if (invocation < OFFSET_SIDE * OFFSET_SIDE - 1) {
        const uint centre = (OFFSET_SIDE * OFFSET_SIDE) / 2;
        const uint index = invocation + (invocation >= centre ? 1 : 0);
        const float2 shift = float2(SIGNATURE_OFFSETS[index % OFFSET_SIDE],
                                    SIGNATURE_OFFSETS[index / OFFSET_SIDE]);
        const float limit = min(0.07, 0.65 * signature_difference[0] / float(count));
        if (SignatureAligns(size, shift, limit)) {
            InterlockedOr(motion_aligns_signature, 1);
        }
    }
    GroupMemoryBarrierWithGroupSync();
    if (invocation == 0) {
        const float cut = motion_aligns_signature == 0 ? 1.0 : 0.0;
        output_image[uint2(0, 0)] = float4(cut, 0.0, 0.0, 0.0);
    }
}

struct SearchParameters {
    int2 block;
    int2 grid;
    int2 in_grid;
    float2 position;
    float2 inv_size;
    uint mode;
    uint use_temporal;
    float temporal_scale;
    float zero_bias;
    float smooth_bias;
};

groupshared float exhaustive_costs[PIXELS * CANDIDATES_PER_INVOCATION];
groupshared float pixel_sums[PIXELS];
groupshared float column_sums[BLOCK];
groupshared float block_sum;
#if defined(__SHADER_TARGET_MAJOR) && __SHADER_TARGET_MAJOR >= 6
groupshared uint wave_count;
#endif

float2 ReadField(SearchParameters p, int2 at) {
    int2 texel = clamp(at, 0, p.in_grid - 1);
    float scale = 1.0;
    if (p.mode == 1) {
        // The post-division clamp in the source makes negative coordinates
        // equivalent to zero, so the division can be a shift.
        texel = min(int2(uint2(max(at, 0)) >> 1), p.in_grid - 1);
        scale = 2.0;
    }
    return input2.Load(int3(texel, 0)).xy * scale;
}

float2 TemporalField(SearchParameters p) {
    const float2 uv = (float2(p.block) + 0.5) / float2(p.grid);
    return input3.SampleLevel(linear_clamp, uv, 0).xy * p.temporal_scale;
}

float PixelDiff(float2 at, float2 v, float2 inv_size) {
    const float a = input0.SampleLevel(linear_clamp, at * inv_size, 0).r;
    const float c = input1.SampleLevel(linear_clamp, (at + v) * inv_size, 0).r;
    return abs(a - c);
}

float Penalty(SearchParameters p, float2 v, float2 median, bool with_median) {
    float penalty = p.zero_bias * BLOCK * (abs(v.x) + abs(v.y));
    if (with_median) {
        const float2 d = abs(v - median);
        penalty += p.smooth_bias * BLOCK * (d.x + d.y);
    }
    return penalty;
}

float BlockSad(SearchParameters p, float2 v, uint invocation, uint wave_index) {
    const float diff = PixelDiff(p.position, v, p.inv_size);
#if defined(__SHADER_TARGET_MAJOR) && __SHADER_TARGET_MAJOR >= 6
    const float sum = WaveActiveSum(diff);
    if (wave_count == 1) {
        return sum * 255.0;
    }
    // Wave assignment is implementation dependent. Leaders have unique
    // indices assigned once per workgroup, independent of SV_GroupIndex.
    if (WaveIsFirstLane()) {
        pixel_sums[wave_index] = sum;
    }
    GroupMemoryBarrierWithGroupSync();
    float total = 0.0;
    for (uint wave = 0; wave < wave_count; ++wave) {
        total += pixel_sums[wave];
    }
    GroupMemoryBarrierWithGroupSync();
    return total * 255.0;
#else
    // Shader model 5.1 has no wave intrinsics. Reduce the same 64 SAD terms
    // in the workgroup and wait until all lanes have read the previous sum.
    pixel_sums[invocation] = diff;
    GroupMemoryBarrierWithGroupSync();
    if (invocation < uint(BLOCK)) {
        float column = 0.0;
        [unroll]
        for (uint row = 0; row < uint(BLOCK); ++row) {
            column += pixel_sums[invocation + row * uint(BLOCK)];
        }
        column_sums[invocation] = column;
    }
    GroupMemoryBarrierWithGroupSync();
    if (invocation == 0) {
        float total = 0.0;
        [unroll]
        for (uint column = 0; column < uint(BLOCK); ++column) {
            total += column_sums[column];
        }
        block_sum = total;
    }
    GroupMemoryBarrierWithGroupSync();
    // The following call's first and second barriers prevent a new write
    // to block_sum before any lane has consumed this call's result.
    return block_sum * 255.0;
#endif
}

void TryVector(SearchParameters p, float2 v, float2 median, uint invocation, uint wave_index,
               inout float2 best, inout float best_cost) {
    const float cost = BlockSad(p, v, invocation, wave_index) + Penalty(p, v, median, true);
    if (cost < best_cost) {
        best_cost = cost;
        best = v;
    }
}

float2 ExhaustiveCandidate(SearchParameters p, uint index) {
    const uint side = SEARCH_SIDE;
    float2 candidate = float2(int(index % side) - SEARCH_RADIUS, int(index / side) - SEARCH_RADIUS);
    if (index == uint(EXHAUSTIVE_CANDIDATES - 1)) {
        candidate = TemporalField(p);
    }
    return candidate;
}

void Sort2(inout float4 a, inout float4 b) {
    const float4 low = min(a, b);
    b = max(a, b);
    a = low;
}

// The original component-wise 19-exchange median network. It also gives
// the same median as the selection sort used by the standalone median pass.
float4 Median9(float4 p0, float4 p1, float4 p2, float4 p3, float4 p4,
               float4 p5, float4 p6, float4 p7, float4 p8) {
    Sort2(p1, p2); Sort2(p4, p5); Sort2(p7, p8);
    Sort2(p0, p1); Sort2(p3, p4); Sort2(p6, p7);
    Sort2(p1, p2); Sort2(p4, p5); Sort2(p7, p8);
    Sort2(p0, p3); Sort2(p5, p8); Sort2(p4, p7);
    Sort2(p3, p6); Sort2(p1, p4); Sort2(p2, p5);
    Sort2(p4, p7); Sort2(p4, p2); Sort2(p6, p4);
    Sort2(p4, p2);
    return p4;
}

float4 SearchNeighbor(SearchParameters p, int2 offset) {
    return float4(ReadField(p, p.block + offset), 0.0, 0.0);
}

[numthreads(8, 8, 1)]
void Search(uint3 group : SV_GroupID, uint3 lane : SV_GroupThreadID, uint invocation : SV_GroupIndex) {
    SearchParameters p;
    p.block = int2(group.xy);
    p.grid = int2(words0.zw);
    if (any(p.block >= p.grid)) {
        return;
    }
    // A cut resets the flow used as the next pair's temporal predictor.
    // The same texel is read by every lane, so all lanes take this branch.
    [branch]
    if (IsSceneCut()) {
        if (invocation == 0) {
            output_image[p.block] = 0.0;
        }
        return;
    }
    p.in_grid = int2(words1.xy);
    p.position = float2(p.block * BLOCK + int2(lane.xy)) + 0.5;
    p.inv_size = 1.0 / float2(words0.xy);
    p.mode = words1.z;
    p.use_temporal = words1.w;
    p.temporal_scale = asfloat(words2.x);
    p.zero_bias = asfloat(words2.y);
    p.smooth_bias = asfloat(words2.z);

    if (p.mode == 0) {
        // Spread the 13x13 exhaustive candidates across lanes at the coarsest level.
        const float2 origin = float2(p.block * BLOCK) + 0.5;
        for (int k = 0; k < CANDIDATES_PER_INVOCATION; ++k) {
            const int index = int(invocation) + k * PIXELS;
            float cost = 3.4e38;
            if (index < EXHAUSTIVE_CANDIDATES &&
                (index < EXHAUSTIVE_CANDIDATES - 1 || p.use_temporal != 0)) {
                const float2 v = ExhaustiveCandidate(p, uint(index));
                float sad = 0.0;
                for (int y = 0; y < BLOCK; ++y) {
                    for (int x = 0; x < BLOCK; ++x) {
                        sad += PixelDiff(origin + float2(x, y), v, p.inv_size);
                    }
                }
                cost = sad * 255.0 + Penalty(p, v, float2(0.0, 0.0), false);
            }
            exhaustive_costs[index] = cost;
        }
        GroupMemoryBarrierWithGroupSync();
        if (invocation == 0) {
            int winner = 0;
            for (int i = 1; i < EXHAUSTIVE_CANDIDATES; ++i) {
                if (exhaustive_costs[i] < exhaustive_costs[winner]) {
                    winner = i;
                }
            }
            output_image[p.block] = float4(ExhaustiveCandidate(p, uint(winner)), 0.0, 0.0);
        }
        return;
    }

    uint wave_index = 0;
#if defined(__SHADER_TARGET_MAJOR) && __SHADER_TARGET_MAJOR >= 6
    if (invocation == 0) {
        wave_count = 0;
    }
    GroupMemoryBarrierWithGroupSync();
    if (WaveIsFirstLane()) {
        InterlockedAdd(wave_count, 1, wave_index);
    }
    wave_index = WaveReadLaneFirst(wave_index);
    GroupMemoryBarrierWithGroupSync();
#endif

    const float2 own = ReadField(p, p.block);
    const float2 median = Median9(SearchNeighbor(p, int2(-1, -1)), SearchNeighbor(p, int2(0, -1)),
                                  SearchNeighbor(p, int2( 1, -1)), SearchNeighbor(p, int2(-1, 0)),
                                  float4(own, 0.0, 0.0),         SearchNeighbor(p, int2( 1, 0)),
                                  SearchNeighbor(p, int2(-1,  1)), SearchNeighbor(p, int2(0,  1)),
                                  SearchNeighbor(p, int2( 1,  1))).xy;
    float2 best = own;
    float best_cost = BlockSad(p, own, invocation, wave_index) + Penalty(p, own, median, true);
    TryVector(p, median, median, invocation, wave_index, best, best_cost);
    for (int step = 1; step <= 3; step += 2) {
        TryVector(p, ReadField(p, p.block + int2( step, 0)), median, invocation, wave_index, best, best_cost);
        TryVector(p, ReadField(p, p.block + int2(-step, 0)), median, invocation, wave_index, best, best_cost);
        TryVector(p, ReadField(p, p.block + int2(0,  step)), median, invocation, wave_index, best, best_cost);
        TryVector(p, ReadField(p, p.block + int2(0, -step)), median, invocation, wave_index, best, best_cost);
    }
    if (p.use_temporal != 0) {
        TryVector(p, TemporalField(p), median, invocation, wave_index, best, best_cost);
    }

    const float2 centre = best;
    for (int dy = -1; dy <= 1; ++dy) {
        for (int dx = -1; dx <= 1; ++dx) {
            if (dx != 0 || dy != 0) {
                TryVector(p, centre + float2(dx, dy), median, invocation, wave_index, best, best_cost);
            }
        }
    }
    if (invocation == 0) {
        output_image[p.block] = float4(best, 0.0, 0.0);
    }
}

float4 ClampedField(int2 at, int2 grid) {
    return input0.Load(int3(clamp(at, 0, grid - 1), 0));
}

[numthreads(8, 8, 1)]
void Median(uint3 id : SV_DispatchThreadID) {
    const int2 grid = int2(words0.xy);
    const int2 block = int2(id.xy);
    if (any(block >= grid)) {
        return;
    }
    output_image[block] = Median9(
        ClampedField(block + int2(-1, -1), grid), ClampedField(block + int2(0, -1), grid), ClampedField(block + int2(1, -1), grid),
        ClampedField(block + int2(-1,  0), grid), ClampedField(block, grid),                  ClampedField(block + int2(1,  0), grid),
        ClampedField(block + int2(-1,  1), grid), ClampedField(block + int2(0,  1), grid), ClampedField(block + int2(1,  1), grid));
}

[numthreads(8, 8, 1)]
void Project(uint3 id : SV_DispatchThreadID) {
    const int2 grid = int2(words0.xy);
    const int2 block = int2(id.xy);
    if (any(block >= grid)) {
        return;
    }
    // At t = 0.5 for 2x frame generation. The flow is anchored on A.
    const float t = asfloat(words0.z);
    const float2 centre = float2(block) + 0.5;
    float2 d = 0.0;
    [unroll]
    for (int i = 0; i < PROJECT_ITERATIONS; ++i) {
        const float2 uv = (centre - d / BLOCK) / float2(grid);
        d = t * input0.SampleLevel(linear_clamp, uv, 0).xy;
    }
    output_image[block] = float4(-d, d * ((1.0 - t) / t));
}

[numthreads(8, 8, 1)]
void Still(uint3 id : SV_DispatchThreadID) {
    const int2 size = int2(words0.xy);
    const int2 texel = int2(id.xy);
    if (any(texel >= size)) {
        return;
    }
    const uint mode = words1.x;
    if (mode == 0) {
        // Raw mask: compare the full-resolution 2x2 quad, with edge clamping.
        const int2 frame_size = int2(words0.zw);
        float difference = 0.0;
        float matching = 0.0;
        [unroll]
        for (int y = 0; y < 2; ++y) {
            [unroll]
            for (int x = 0; x < 2; ++x) {
                const int2 at = min(texel * 2 + int2(x, y), frame_size - 1);
                const float3 delta = abs(input0.Load(int3(at, 0)).rgb - input1.Load(int3(at, 0)).rgb);
                const float error = max(delta.r, max(delta.g, delta.b));
                difference = max(difference, error);
                matching += error <= 12.0 / 255.0 ? 1.0 : 0.0;
            }
        }
        output_image[texel] = float4(difference <= STILL_MAX ? 1.0 : 0.0, matching * 0.25, 0.0, 0.0);
        return;
    }
    float count = 0.0;
    float high = 0.0;
    [unroll]
    for (int y = -1; y <= 1; ++y) {
        [unroll]
        for (int x = -1; x <= 1; ++x) {
            const float value = ClampedField(texel + int2(x, y), size).r;
            count += value;
            high = max(high, value);
        }
    }
    const float centre = ClampedField(texel, size).r;
    float support = 0.0;
    [unroll]
    for (int i = -3; i <= 3; ++i) {
        const int2 offset = mode == 1 ? int2(i, 0) : int2(0, i);
        support += ClampedField(texel + offset, size).g;
    }
    support /= 7.0;
    if (mode == 1) {
        const float keep = centre > 0.5 && count >= 4.0 ? 1.0 : 0.0;
        output_image[texel] = float4(keep, support, 0.0, 0.0);
    } else {
        output_image[texel] = float4(high, centre, support, 0.0);
    }
}

float2 StillMask(float2 position, int2 size) {
    const int2 at = clamp(int2(position * 0.5), 0, size - 1);
    return input3.Load(int3(at, 0)).rg;
}

float StationarySupport(float2 position, int2 size) {
    return input3.SampleLevel(linear_clamp, position / (2.0 * float2(size)), 0).b;
}

// A flat region can produce zero block motion on a moving silhouette.
// Look for the same contrast edge in both frames, in opposite directions.
// Only move to the newer sample when its boundary is closer. A color
// change without a spatial match keeps the stable older endpoint.
bool CloserEdge(int2 p, int2 stepDir, float y0, float y1) {
    const float3 weights = float3(0.25, 0.5, 0.25);
    const float signY = y1 > y0 ? 1.0 : -1.0;
    const float pivot = 0.5 * (y0 + y1);
    const float margin = abs(y1 - y0) * 0.14;
    // First bracket a shared edge. Narrow the search only if both
    // endpoints agree that the same edge crosses this pixel.
    [loop]
    for (int r = 8; r >= 1; r /= 2) {
        const float u = dot(input0.Load(int3(p + stepDir * r, 0)).rgb, weights);
        const float v = dot(input1.Load(int3(p - stepDir * r, 0)).rgb, weights);
        if ((u - pivot) * signY <= margin) return false;
        if ((pivot - v) * signY <= margin) return r < 8 && (v - pivot) * signY > margin;
    }
    return false;
}

[numthreads(16, 8, 1)]
void Generate(uint3 id : SV_DispatchThreadID) {
    const int2 output_size = int2(words0.xy);
    const int2 level_size = int2(words0.zw);
    const int2 grid = int2(words1.xy);
    const int2 still_size = int2(words1.zw);
    const float t = asfloat(words2.x);
    const bool suppress_crossfade = words2.y != 0;
    const int2 texel = int2(id.xy);
    if (any(texel >= output_size)) {
        return;
    }
    [branch]
    if (IsSceneCut()) {
        output_image[texel] = input1.Load(int3(texel, 0));
        return;
    }
    const float2 inv_output = 1.0 / float2(output_size);
    const float2 position = float2(texel) + 0.5;

    if (StillMask(position, still_size).g > 0.5) {
        const float3 a = input0.Load(int3(texel, 0)).rgb;
        const float3 c = input1.Load(int3(texel, 0)).rgb;
        output_image[texel] = float4(lerp(a, c, t), 1.0);
        return;
    }

    const float2 to_level = float2(level_size) / float2(output_size);
    // The offsets are bilinear between block centres to hide block edges.
    const float2 block = position * to_level / BLOCK;
    const float4 offset = input2.SampleLevel(linear_clamp, block / float2(grid), 0) / float4(to_level, to_level);
    const float2 source_a = position + offset.xy;
    const float2 source_c = position + offset.zw;
    // A warped sample that leaves the frame has no source pixel. Clamping
    // it repeats a border row or column across the newly exposed area.
    const float2 last_center = float2(output_size) - 0.5;
    const bool visible_a = all(source_a >= 0.5) && all(source_a <= last_center) && StillMask(source_a, still_size).r <= 0.5;
    const bool visible_c = all(source_c >= 0.5) && all(source_c <= last_center) && StillMask(source_c, still_size).r <= 0.5;
    float confidence_a = visible_a ? 1.0 : 0.0;
    float confidence_c = visible_c ? 1.0 : 0.0;
    const float large_warp = max(dot(offset.xy, offset.xy), dot(offset.zw, offset.zw));
    const float target_support = StationarySupport(position, still_size);
    const float3 real_a = input0.Load(int3(texel, 0)).rgb;
    const float3 real_c = input1.Load(int3(texel, 0)).rgb;
    const float3 a = input0.SampleLevel(linear_clamp, source_a * inv_output, 0).rgb;
    const float3 c = input1.SampleLevel(linear_clamp, source_c * inv_output, 0).rgb;
    const float3 difference = abs(a - c);
    const float warped_disagreement = max(difference.r, max(difference.g, difference.b));
    if (large_warp > 16.0 && warped_disagreement > 0.09) {
        // Only reject a stationary source at a conflict with the other warp.
        // Leave moving background alone when the two warps agree.
        const float3 low = min(real_a, real_c);
        const float3 high = max(real_a, real_c);
        const float3 a_excess = max(low - a, a - high);
        const float3 c_excess = max(low - c, c - high);
        const float unsupported_a = smoothstep(0.05, 0.18, max(a_excess.r, max(a_excess.g, a_excess.b)));
        const float unsupported_c = smoothstep(0.05, 0.18, max(c_excess.r, max(c_excess.g, c_excess.b)));
        const float slope_a = StationarySupport(source_a, still_size) - target_support;
        const float slope_c = StationarySupport(source_c, still_size) - target_support;
        confidence_a *= 1.0 - smoothstep(0.10, 0.36, slope_a) * unsupported_a;
        confidence_c *= 1.0 - smoothstep(0.10, 0.36, slope_c) * unsupported_c;
    }

    const float weight_a = (1.0 - t) * confidence_a;
    const float weight_c = t * confidence_c;
    float3 color;
    if (weight_a + weight_c > 0.0) {
        float c_mix = weight_c / (weight_a + weight_c);
        if (suppress_crossfade && min(weight_a, weight_c) > 0.0) {
            const float best = confidence_c > confidence_a + 0.12 ? 1.0 : 0.0;
            c_mix = lerp(c_mix, best, smoothstep(0.08, 0.20, warped_disagreement));
        }
        color = lerp(a, c, c_mix);
    } else {
        color = suppress_crossfade ? real_a : lerp(real_a, real_c, t);
    }
    if (large_warp > 16.0) {
        const float3 real_delta = abs(real_a - real_c);
        const float delta = max(real_delta.r, max(real_delta.g, real_delta.b));
        const float stay = smoothstep(0.38, 0.64, target_support) *
                           (1.0 - smoothstep(18.0 / 255.0, 40.0 / 255.0, delta));
        // If two warps disagree and their result introduces a color
        // unsupported by either real pixel, favor the real picture.
        const float3 excess = max(min(real_a, real_c) - color, color - max(real_a, real_c));
        const float outside = max(excess.r, max(excess.g, excess.b));
        const float support = smoothstep(0.07, 0.20, outside) *
                              smoothstep(0.07, 0.19, warped_disagreement);
        const float stable_t = t * (1.0 - smoothstep(0.13, 0.29, delta));
        color = lerp(color, lerp(real_a, real_c, stable_t), max(stay, support));
    }
    [branch] if (words2.y == 2 && large_warp < 1.0 && warped_disagreement > 0.20 &&
                 all(texel >= 8) && all(texel + 8 < output_size)) {
        const float3 lum = float3(0.25, 0.5, 0.25);
        float y0 = dot(real_a, lum), y1 = dot(real_c, lum);
        [branch] if (abs(y1-y0) > 0.13) {
            if (CloserEdge(texel, int2(1,0), y0, y1) || CloserEdge(texel, int2(-1,0), y0, y1) ||
                CloserEdge(texel, int2(0,1), y0, y1) || CloserEdge(texel, int2(0,-1), y0, y1))
                color = real_c;
        }
    }
    output_image[texel] = float4(color, 1.0);
}
