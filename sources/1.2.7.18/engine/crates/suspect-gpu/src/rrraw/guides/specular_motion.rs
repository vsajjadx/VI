use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::Win32::Graphics::Dxgi::Common::*;

use crate::host::HostList;

use super::super::distance::depth_view;
use super::super::energy::{
    ComputePass, OutputState, Prepared, ReadView, WriteView, cached_pass, check_extent,
    check_texture, groups, texture_desc,
};
use super::super::hit::Camera;
use super::{ROOM, Target, glass::REFLECTOR_FORMAT, texture};

/// Half floats, as the title's own motion vectors are.
const FORMAT: DXGI_FORMAT = DXGI_FORMAT_R16G16_FLOAT;
/// The guides' distance of a ray that left the scene, unless the caller names a nearer one.
pub(crate) const FAR: f32 = 65504.0;
const NORMALS: DXGI_FORMAT = DXGI_FORMAT_R16G16B16A16_FLOAT;
const ROOT: &str =
    "RootConstants(num32BitConstants=40, b0), DescriptorTable(SRV(t0, numDescriptors=5), UAV(u0))";
static PASS: OnceLock<Result<ComputePass, &'static str>> = OnceLock::new();
static MOTION: Target = Target::new();

type Matrix = [[f32; 4]; 4];

#[derive(Clone, Copy, Default)]
pub(crate) enum HitBinding {
    #[default]
    Keep,
    Null,
}

pub(crate) struct Inputs<'a> {
    pub scene_depth: &'a ID3D12Resource,
    pub reflector: Option<&'a ID3D12Resource>,
    pub primary_motion: &'a ID3D12Resource,
    pub hit_distance: &'a ID3D12Resource,
    pub normals: &'a ID3D12Resource,
}

pub(crate) struct Params<'a> {
    pub current: &'a Camera,
    pub previous: &'a Camera,
    pub motion_scale_uv: [f32; 2],
    /// From this distance on a ray has left the scene ([`FAR`] at most).
    pub far_distance: f32,
    pub hit_binding: HitBinding,
}

pub(crate) struct Bindings<'a> {
    pub motion: ID3D12Resource,
    pub hit_distance: Option<&'a ID3D12Resource>,
}

pub(crate) fn prepare() -> Result<(), &'static str> {
    pass().map(|_| ())
}

fn pass() -> Result<&'static ComputePass, &'static str> {
    cached_pass(&PASS, ROOT, "", SOURCE)
}

/// Whether [`prepare`] made it. Asks for nothing, so that no frame waits for the compiler.
pub(crate) fn ready() -> bool {
    PASS.get().is_some_and(Result::is_ok)
}

pub(crate) fn clear() {
    MOTION.clear();
}

/// The format to read the title's motion vectors with.
fn motion_view(format: DXGI_FORMAT) -> Option<DXGI_FORMAT> {
    match format {
        DXGI_FORMAT_R16G16_FLOAT | DXGI_FORMAT_R16G16_TYPELESS => Some(DXGI_FORMAT_R16G16_FLOAT),
        DXGI_FORMAT_R32G32_FLOAT | DXGI_FORMAT_R32G32_TYPELESS => Some(DXGI_FORMAT_R32G32_FLOAT),
        _ => None,
    }
}

/// Records camera reprojection and selects which hit guide the RR evaluation binds alongside it.
pub(crate) fn record<'a>(
    list: &HostList,
    inputs: Inputs<'a>,
    render: [u32; 2],
    params: Params<'_>,
) -> Result<Bindings<'a>, &'static str> {
    let hit_distance =
        matches!(params.hit_binding, HitBinding::Keep).then_some(inputs.hit_distance);
    let (reads, words) = bindings(inputs, render, params)?;
    let motion = MOTION.acquire_with(render, || ROOM.ask(crate::frame::current(), || texture(render, FORMAT)))?;
    plan_bindings(reads, words, render, &motion)?.record(list);
    Ok(Bindings {
        motion,
        hit_distance,
    })
}

pub(crate) fn output(render: [u32; 2]) -> Result<ID3D12Resource, &'static str> {
    MOTION.acquire(render, FORMAT)
}

pub(crate) fn plan_into<'a>(
    inputs: Inputs<'a>,
    render: [u32; 2],
    params: Params<'_>,
    motion: &'a ID3D12Resource,
) -> Result<Prepared<'a, 5, 1, 40>, &'static str> {
    let (reads, words) = bindings(inputs, render, params)?;
    plan_bindings(reads, words, render, motion)
}

fn bindings<'a>(
    inputs: Inputs<'a>,
    render: [u32; 2],
    params: Params<'_>,
) -> Result<([ReadView<'a>; 5], [u32; 40]), &'static str> {
    check_extent(render)?;
    let scene_depth = depth_view(inputs.scene_depth, render)?;
    let reflector = if let Some(reflector) = inputs.reflector {
        check_texture(reflector, render, REFLECTOR_FORMAT)?;
        ReadView::texture(reflector, REFLECTOR_FORMAT)
    } else {
        depth_view(inputs.scene_depth, render)?
    };
    let primary_format = motion_view(texture_desc(inputs.primary_motion, render)?.Format)
        .ok_or("raw reflection primary motion format is invalid")?;
    check_texture(inputs.hit_distance, render, DXGI_FORMAT_R16_FLOAT)?;
    check_texture(inputs.normals, render, NORMALS)?;
    let words = constants(
        render,
        params.current,
        params.previous,
        params.motion_scale_uv,
        params.far_distance,
    )?;
    let reads = [
        reflector,
        ReadView::texture(inputs.primary_motion, primary_format),
        ReadView::texture(inputs.hit_distance, DXGI_FORMAT_R16_FLOAT),
        ReadView::texture(inputs.normals, NORMALS),
        scene_depth,
    ];
    Ok((reads, words))
}

fn plan_bindings<'a>(
    reads: [ReadView<'a>; 5],
    words: [u32; 40],
    render: [u32; 2],
    motion: &'a ID3D12Resource,
) -> Result<Prepared<'a, 5, 1, 40>, &'static str> {
    let writes = [WriteView::texture(motion, render, FORMAT)?];
    pass()?.plan(reads, writes, words, groups(render, 8), OutputState::Read)
}

fn constants(
    render: [u32; 2],
    current: &Camera,
    previous: &Camera,
    motion_scale_uv: [f32; 2],
    far_distance: f32,
) -> Result<[u32; 40], &'static str> {
    let clip_to_previous =
        reprojection(current, previous).ok_or("raw reflection camera reprojection is invalid")?;
    let scale = [current.projection[0][0], current.projection[1][1]];
    let bias = current.projection[2][2];
    let depth_scale = current.projection[3][2];
    if !motion_scale_uv.iter().all(|x| x.is_finite() && *x != 0.0)
        || !scale.iter().all(|x| x.is_finite() && *x > 0.0)
        || !current.jitter.iter().all(|x| x.is_finite())
        || !bias.is_finite()
        || !depth_scale.is_finite()
        || depth_scale <= 0.0
        || !(far_distance > 0.0 && far_distance <= FAR)
    {
        return Err("raw reflection motion camera scale or jitter is invalid");
    }
    let mut words = [0; 40];
    words[..2].copy_from_slice(&render);
    words[2..4].copy_from_slice(&motion_scale_uv.map(f32::to_bits));
    words[4..6].copy_from_slice(&current.jitter.map(f32::to_bits));
    words[6..12]
        .copy_from_slice(&[bias, depth_scale, scale[0], scale[1], far_distance, 0.0].map(f32::to_bits));
    for (out, value) in words[12..28]
        .iter_mut()
        .zip(clip_to_previous.iter().flatten())
    {
        *out = value.to_bits();
    }
    for (out, value) in words[28..40]
        .iter_mut()
        .zip(current.world_to_view[..3].iter().flatten())
    {
        *out = value.to_bits();
    }
    Ok(words)
}

fn reprojection(current: &Camera, previous: &Camera) -> Option<Matrix> {
    let multiply = |a: &Matrix, b: &Matrix| -> Matrix {
        std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
    };
    let mut relative = multiply(&current.view_to_world, &previous.world_to_view);
    // A point seen from the eye is as far from the last frame's as the eye moved, and the point on top of it.
    let eye_delta: [f32; 3] = std::array::from_fn(|i| current.position[i] - previous.position[i]);
    for (axis, out) in relative[3][..3].iter_mut().enumerate() {
        *out = (0..3)
            .map(|i| eye_delta[i] * previous.world_to_view[i][axis])
            .sum();
    }
    let inverse = invert(current.projection)?;
    let clip = multiply(&multiply(&inverse, &relative), &previous.projection);
    clip.iter().flatten().all(|x| x.is_finite()).then_some(clip)
}

fn invert(matrix: Matrix) -> Option<Matrix> {
    let mut rows: [[f64; 8]; 4] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            if c < 4 {
                f64::from(matrix[r][c])
            } else {
                f64::from(u8::from(c - 4 == r))
            }
        })
    });
    for column in 0..4 {
        let pivot =
            (column..4).max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()))?;
        rows.swap(column, pivot);
        let divisor = rows[column][column];
        if !divisor.is_finite() || divisor.abs() <= f64::EPSILON {
            return None;
        }
        for value in &mut rows[column] {
            *value /= divisor;
        }
        let pivot = rows[column];
        for (r, row) in rows.iter_mut().enumerate() {
            if r != column {
                let scale = row[column];
                for (value, pivot) in row.iter_mut().zip(pivot) {
                    *value -= scale * pivot;
                }
            }
        }
    }
    Some(std::array::from_fn(|r| {
        std::array::from_fn(|c| rows[r][c + 4] as f32)
    }))
}

// The rigid check and the mean of inverse depths are VODKA v0.9.2's (crates/larp-gpu/src/rr/motion.hlsl,
// skuzadev), GPL-3.0-or-later.
const SOURCE: &str = r#"
#define finite(x) ((asuint(x) & 0x7f800000u) != 0x7f800000u)
cbuffer Constants : register(b0) {
    uint2 size;
    float2 motion_scale;
    float2 jitter;
    float depth_bias;
    float depth_scale;
    float2 projection_scale;
    float far_distance;
    float unused;
    row_major float4x4 clip_to_previous;
    row_major float3x4 world_to_view;

};
Texture2D<float> depth_in : register(t0);
Texture2D<float2> motion_in : register(t1);
Texture2D<float> hit_distance_in : register(t2);
Texture2D<float4> normal_in : register(t3);
Texture2D<float> scene_depth_in : register(t4);
RWTexture2D<float2> motion_out : register(u0);
static const float2 ndc_to_uv = float2(0.5, -0.5);
// Reflections of a surface as rough as the first move with their own depth, from the second on with the surface.
static const float2 rough_range = float2(0.45, 0.65);
// Pixels between where the title says a surface was and where a thing at rest would have been: from the
// first on the surface moves by itself in part, from the second on wholly.
static const float2 rigid_range = float2(0.75, 1.25);

// The distance along the view, zero without a surface.
float view_z(float hardware_depth) {
    float z = depth_scale / (hardware_depth + depth_bias);
    return hardware_depth > 0.0 && hardware_depth <= 1.0 && finite(z) && z > 0.0 ? z : 0.0;
}

float2 pixel_ndc(uint2 texel) {
    return ((float2(texel) + 0.5) / size - 0.5) / ndc_to_uv + jitter;
}

// The motion, in the title's units, of a point at rest behind this pixel at the inverse distance k along the
// view. Zero is infinitely far. False where the last frame's camera had it behind.
bool project(float2 ndc, float k, out float2 motion) {
    float4 previous = mul(float4(ndc, depth_scale * k - depth_bias, 1.0), clip_to_previous);
    motion = 0.0;
    if (!all(finite(previous)) || previous.w <= 1e-6) {
        return false;
    }
    motion = (previous.xy / previous.w - ndc) * ndc_to_uv / motion_scale;
    return all(finite(motion)) && all(abs(motion) <= 65504.0);
}

groupshared uint tile_has_specular;
groupshared float sm_d[144];
groupshared float sm_z[144];
groupshared float3 sm_n[144];

// The inverse distance along the view of the mirror image, from the rays around the pixel on its surface:
// the image is as far behind the mirror as its ray went. The inverses are what the projection takes in
// equal parts, so a ray that left the scene counts as zero instead of outweighing all others. Below zero
// where no ray is known.
float image_inverse_z(float2 ndc, uint2 local, float z, float3 n) {
    float nn = dot(n, n);
    float3 view_n = mul(n, (float3x3)world_to_view);
    float3 view_ray = normalize(float3(ndc * z / projection_scale, -z));
    float n_dot_v = abs(dot(view_n, view_ray)) * rsqrt(max(dot(view_n, view_n), 1e-6));
    float depth_tol = (0.02 / max(n_dot_v, 0.15)) * z;
    float inv_length = rcp(length(float3(ndc / projection_scale, 1.0)));
    float sum = 0.0;
    uint count = 0;
    for (int dy = -2; dy <= 2; ++dy) {
        for (int dx = -2; dx <= 2; ++dx) {
            uint at = uint(int(local.y) + dy) * 12u + uint(int(local.x) + dx);
            float d = sm_d[at];
            if (!(d > 0.05) || !finite(d)) {
                continue;
            }
            float zq = sm_z[at];
            float3 nq = sm_n[at];
            if (!(zq > 0.0) || abs(zq - z) > depth_tol || dot(n, nq) < 0.9 * sqrt(nn * dot(nq, nq))) {
                continue;
            }
            sum += d >= far_distance ? 0.0 : rcp(z + d * inv_length);
            ++count;
        }
    }
    return count > 0 ? sum / count : -1.0;
}

[RootSignature(RS)]
[numthreads(8, 8, 1)]
void main(uint3 gid : SV_GroupID, uint3 gtid : SV_GroupThreadID, uint3 id : SV_DispatchThreadID) {
    uint flat = gtid.y * 8u + gtid.x;
    if (flat == 0u) {
        tile_has_specular = 0u;
    }
    GroupMemoryBarrierWithGroupSync();

    bool in_bounds = all(id.xy < size);
    float2 ndc = pixel_ndc(id.xy);
    float2 surface_mv = 0.0;
    float z = 0.0;
    float4 normal = 0.0;
    float surface = 1.0;
    if (in_bounds) {
        float2 primary = motion_in.Load(int3(id.xy, 0));
        primary = all(finite(primary)) ? primary : 0.0;
        float depth = depth_in.Load(int3(id.xy, 0));
        float scene_depth = scene_depth_in.Load(int3(id.xy, 0));
        bool is_glass = scene_depth != depth;
        z = view_z(depth);
        normal = normal_in.Load(int3(id.xy, 0));

        // Where a thing at rest would have been.
        float2 rigid = 0.0;
        bool projects = false;
        if (z > 0.0) {
            projects = project(ndc, rcp(z), rigid);
        }
        surface_mv = is_glass && projects ? rigid : primary;
        // The sky and what wrote no surface have no normal: they move as the title says.
        if (projects && all(finite(normal)) && dot(normal.xyz, normal.xyz) >= 0.5) {
            surface = saturate((normal.w - rough_range.x) / (rough_range.y - rough_range.x));
            // A reflector that moves by itself (a car) is not where the camera's motion alone puts it, and no
            // more is what it shows. The same if this frame's camera were another's.
            if (!is_glass) {
                float error = length((rigid - primary) * motion_scale * size);
                surface = max(surface, smoothstep(rigid_range.x, rigid_range.y, error));
            }
        }
        if (surface < 1.0) {
            InterlockedOr(tile_has_specular, 1u);
        }
    }
    GroupMemoryBarrierWithGroupSync();

    if (tile_has_specular == 0u) {
        if (in_bounds) {
            motion_out[id.xy] = surface_mv;
        }
        return;
    }

    int2 tile_base = int2(gid.xy) * 8 - 2;
    for (uint idx = flat; idx < 144u; idx += 64u) {
        uint ty = idx / 12u;
        uint tx = idx - ty * 12u;
        int2 at = tile_base + int2(tx, ty);
        float d = 0.0;
        if (at.x >= 0 && at.y >= 0 && at.x < int(size.x) && at.y < int(size.y)) {
            d = hit_distance_in.Load(int3(at, 0));
        }
        sm_d[idx] = d;
        if (d > 0.05) {
            sm_z[idx] = view_z(depth_in.Load(int3(at, 0)));
            sm_n[idx] = normal_in.Load(int3(at, 0)).xyz;
        } else {
            sm_z[idx] = 0.0;
            sm_n[idx] = 0.0;
        }
    }
    GroupMemoryBarrierWithGroupSync();

    if (!in_bounds) {
        return;
    }
    float2 motion = surface_mv;
    if (surface < 1.0) {
        float k = image_inverse_z(ndc, gtid.xy + uint2(2, 2), z, normal.xyz);
        float2 image;
        if (k >= 0.0 && project(ndc, k, image)) {
            motion = lerp(image, surface_mv, surface);
        }
    }
    motion_out[id.xy] = motion;
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rrraw::energy::{
        GUIDES_READ,
        tests::{Fixture, READ, bytes_u16, bytes_u32, from_half, to_half},
    };
    use crate::rrraw::guides::tests::camera;

    /// Wide enough for a parallax of many pixels, and two tiles high.
    const SIZE: [u32; 2] = [200, 16];
    /// The title's motion vectors in pixels.
    const PIXELS: [f32; 2] = [1.0 / SIZE[0] as f32, 1.0 / SIZE[1] as f32];

    /// A camera at `eye` that looks along -Z, turned by `yaw` about +Y.
    fn at(eye: [f32; 3], yaw: f32) -> Camera {
        let (sin, cos) = yaw.sin_cos();
        let view_to_world = [[cos, 0.0, -sin, 0.0], [0.0, 1.0, 0.0, 0.0], [sin, 0.0, cos, 0.0], [0.0, 0.0, 0.0, 1.0]];
        let world_to_view = std::array::from_fn(|r| std::array::from_fn(|c| view_to_world[c][r]));
        Camera { world_to_view, view_to_world, position: eye, ..camera() }
    }

    fn ndc_of(pixel: [u32; 2], camera: &Camera) -> [f64; 2] {
        [
            f64::from(pixel[0] * 2 + 1) / f64::from(SIZE[0]) - 1.0 + f64::from(camera.jitter[0]),
            1.0 - f64::from(pixel[1] * 2 + 1) / f64::from(SIZE[1]) + f64::from(camera.jitter[1]),
        ]
    }

    /// How many pixels a thing at rest moved, seen at `pixel` and `z` along the view: through the world, a
    /// point at a time, unlike the pass.
    fn moved(pixel: [u32; 2], z: f64, now: &Camera, before: &Camera) -> [f32; 2] {
        let ndc = ndc_of(pixel, now);
        let seen = [ndc[0] * z / f64::from(now.projection[0][0]), ndc[1] * z / f64::from(now.projection[1][1]), -z];
        let from_last_eye: [f64; 3] = std::array::from_fn(|axis| {
            let world: f64 = (0..3).map(|i| seen[i] * f64::from(now.view_to_world[i][axis])).sum();
            world + f64::from(now.position[axis]) - f64::from(before.position[axis])
        });
        let last: [f64; 3] = std::array::from_fn(|i| {
            (0..3).map(|axis| from_last_eye[axis] * f64::from(before.view_to_world[i][axis])).sum()
        });
        let last_ndc = [0, 1].map(|i| last[i] * f64::from(before.projection[i][i]) / -last[2]);
        [
            ((last_ndc[0] - ndc[0]) * 0.5 * f64::from(SIZE[0])) as f32,
            ((last_ndc[1] - ndc[1]) * -0.5 * f64::from(SIZE[1])) as f32,
        ]
    }

    /// The image of what is `distance` beyond a mirror `z` away along the view lies on the pixel's own ray.
    fn image_z(pixel: [u32; 2], z: f64, distance: f64, camera: &Camera) -> f64 {
        let [x, y] = ndc_of(pixel, camera);
        z + distance / (x * x + y * y + 1.0).sqrt()
    }

    /// A wall across the view with what the guides say of each pixel.
    struct Wall {
        z: Vec<f32>,
        primary: Vec<[f32; 2]>,
        hit: Vec<f32>,
        normals: Vec<[f32; 4]>,
    }

    fn pixel_of(at: usize) -> [u32; 2] {
        [at as u32 % SIZE[0], at as u32 / SIZE[0]]
    }

    fn index_of(pixel: [u32; 2]) -> usize {
        (pixel[1] * SIZE[0] + pixel[0]) as usize
    }

    impl Wall {
        /// At rest, `z` away and flat to the camera of `now`, each of its rays `hit` long.
        fn at_rest(z: f32, hit: f32, roughness: f32, now: &Camera, before: &Camera) -> Self {
            let pixels = (SIZE[0] * SIZE[1]) as usize;
            let [_, _, [x, y, back, _], _] = now.view_to_world;
            Self {
                z: vec![z; pixels],
                primary: (0..pixels).map(|i| moved(pixel_of(i), f64::from(z), now, before)).collect(),
                hit: vec![hit; pixels],
                normals: vec![[x, y, back, roughness]; pixels],
            }
        }

        /// What the pass gives for it, in pixels.
        fn motion(&self, now: &Camera, before: &Camera, far_distance: f32) -> Vec<[f32; 2]> {
            let mut f = Fixture::new();
            let pass = f.pass(ROOT, "", SOURCE);
            // The camera's depth is the inverse of the distance; none at all is the sky.
            let depth = bytes_u32(self.z.iter().map(|&z| if z > 0.0 { (1.0 / z).to_bits() } else { 0 }));
            let depth = f.texture(SIZE, DXGI_FORMAT_R32_FLOAT, 4, &depth, READ, false);
            let primary = bytes_u32(self.primary.iter().flatten().map(|v| v.to_bits()));
            let primary = f.texture(SIZE, DXGI_FORMAT_R32G32_FLOAT, 8, &primary, READ, false);
            let hit = f.texture(SIZE, DXGI_FORMAT_R16_FLOAT, 2, &bytes_u16(self.hit.iter().map(|&d| to_half(d))), READ, false);
            let normals = bytes_u16(self.normals.iter().flatten().map(|&v| to_half(v)));
            let normals = f.texture(SIZE, NORMALS, 8, &normals, READ, false);
            let output = f.texture(SIZE, FORMAT, 4, &vec![0xff; (SIZE[0] * SIZE[1] * 4) as usize], GUIDES_READ, true);
            let inputs = Inputs {
                scene_depth: &depth,
                reflector: None,
                primary_motion: &primary,
                hit_distance: &hit,
                normals: &normals,
            };
            let params = Params {
                current: now,
                previous: before,
                motion_scale_uv: PIXELS,
                far_distance,
                hit_binding: HitBinding::Null,
            };
            let (reads, words) = bindings(inputs, SIZE, params).unwrap();
            let writes = [WriteView::texture(&output, SIZE, FORMAT).unwrap()];
            f.dispatch(&pass, &reads, &writes, &words, groups(SIZE, 8), OutputState::Read);
            let read = f.read(&output, 4, GUIDES_READ);
            f.run();
            read.u16_words().chunks_exact(2).map(|v| [from_half(v[0]), from_half(v[1])]).collect()
        }
    }

    fn assert_near(got: [f32; 2], expected: [f32; 2], what: &str) {
        assert!((got[0] - expected[0]).abs() < 0.03 && (got[1] - expected[1]).abs() < 0.03, "{what}: {got:?}, expected {expected:?}");
    }

    /// Pixels in the middle, at the edges and in both rows of tiles.
    const PROBES: [[u32; 2]; 5] = [[100, 8], [3, 3], [196, 12], [57, 7], [140, 0]];

    /// A walk to the right, a little forward and a turn, with the title's jitter in the picture.
    fn walk() -> (Camera, Camera) {
        let now = Camera { jitter: [0.003, -0.02], ..at([-1204.25, 31.5, 2210.5], 0.35) };
        (now, at([-1204.45, 31.52, 2210.55], 0.337))
    }

    #[test]
    fn a_mirror_at_rest_moves_its_image_by_the_images_own_depth() {
        let (now, before) = walk();
        let wall = Wall::at_rest(2.0, 6.0, 0.1, &now, &before);
        let got = wall.motion(&now, &before, FAR);
        for pixel in PROBES {
            let expected = moved(pixel, image_z(pixel, 2.0, 6.0, &now), &now, &before);
            assert_near(got[index_of(pixel)], expected, &format!("{pixel:?}"));
            // The surface itself, four times nearer, moved pixels further.
            let surface = wall.primary[index_of(pixel)];
            assert!((surface[0] - expected[0]).abs() > 2.0, "{surface:?} and {expected:?} tell nothing apart");
        }
        // A camera at rest.
        let still = Wall::at_rest(2.0, 6.0, 0.1, &now, &now).motion(&now, &now, FAR);
        assert!(still.iter().flatten().all(|v| v.abs() < 0.01));
    }

    #[test]
    fn rays_that_left_the_scene_only_turn_and_count_as_infinitely_far_among_others() {
        let (now, before) = walk();
        for (hit, far) in [(FAR, FAR), (1000.0, 999.0)] {
            let got = Wall::at_rest(2.0, hit, 0.1, &now, &before).motion(&now, &before, far);
            for pixel in PROBES {
                assert_near(got[index_of(pixel)], moved(pixel, 1e9, &now, &before), &format!("{hit} at {pixel:?}"));
            }
        }
        // Every other ray: thirteen of twenty-five of the middle's own kind.
        let mut mixed = Wall::at_rest(2.0, 6.0, 0.1, &now, &before);
        for (at, hit) in mixed.hit.iter_mut().enumerate() {
            let [x, y] = pixel_of(at);
            if (x + y) % 2 == 1 {
                *hit = FAR;
            }
        }
        let pixel = [100, 8];
        let k = 13.0 / 25.0 / image_z(pixel, 2.0, 6.0, &now);
        assert_near(mixed.motion(&now, &before, FAR)[index_of(pixel)], moved(pixel, 1.0 / k, &now, &before), "mixed");
    }

    #[test]
    fn a_reflector_that_moves_by_itself_or_is_rough_moves_its_reflection_with_it() {
        let (now, before) = walk();
        let mirror = Wall::at_rest(2.0, 6.0, 0.1, &now, &before).motion(&now, &before, FAR);
        // The title says that this part of the wall drove by, as a car does.
        let mut car = Wall::at_rest(2.0, 6.0, 0.1, &now, &before);
        for (at, primary) in car.primary.iter_mut().enumerate() {
            if pixel_of(at)[0] < 100 {
                primary[0] += 1.5;
            }
        }
        let got = car.motion(&now, &before, FAR);
        for pixel in [[20, 4], [90, 12]] {
            assert_near(got[index_of(pixel)], car.primary[index_of(pixel)], "the car");
        }
        assert_near(got[index_of([150, 12])], mirror[index_of([150, 12])], "beside it");
        // Half a pixel is the title's rounding, not a car.
        for primary in &mut car.primary {
            primary[0] += 0.5;
        }
        assert_near(car.motion(&now, &before, FAR)[index_of([150, 12])], mirror[index_of([150, 12])], "half a pixel");

        for (roughness, part) in [(0.45, 0.0), (0.55, 0.5), (0.65, 1.0), (0.9, 1.0)] {
            let wall = Wall::at_rest(2.0, 6.0, roughness, &now, &before);
            let got = wall.motion(&now, &before, FAR);
            for pixel in PROBES {
                let at = index_of(pixel);
                let expected = [0, 1].map(|i| mirror[at][i] + (wall.primary[at][i] - mirror[at][i]) * part);
                assert!((got[at][0] - expected[0]).abs() < 0.06, "{roughness} at {pixel:?}: {:?}, expected {expected:?}", got[at]);
            }
        }
    }

    #[test]
    fn a_pixel_without_a_ray_a_surface_or_a_number_keeps_the_titles_motion() {
        let (now, before) = walk();
        let mut wall = Wall::at_rest(2.0, 6.0, 0.1, &now, &before);
        // No ray anywhere near; no surface in the guides; no surface in the depth.
        let [no_ray, no_normal, sky, broken] = [[20, 8], [60, 8], [100, 8], [140, 8]];
        for (at, hit) in wall.hit.iter_mut().enumerate() {
            if pixel_of(at)[0].abs_diff(no_ray[0]) <= 2 {
                *hit = 0.0;
            }
        }
        wall.normals[index_of(no_normal)] = [0.0; 4];
        wall.z[index_of(sky)] = 0.0;
        wall.primary[index_of(broken)] = [f32::NAN, 1.0];
        let got = wall.motion(&now, &before, FAR);
        for pixel in [no_ray, no_normal, sky] {
            assert_near(got[index_of(pixel)], wall.primary[index_of(pixel)], &format!("{pixel:?}"));
        }
        assert_eq!(got[index_of(broken)], [0.0; 2]);
        // One missing ray among its neighbours takes theirs.
        let mut hole = Wall::at_rest(2.0, 6.0, 0.1, &now, &before);
        hole.hit[index_of(no_ray)] = 0.0;
        let expected = moved(no_ray, image_z(no_ray, 2.0, 6.0, &now), &now, &before);
        assert_near(hole.motion(&now, &before, FAR)[index_of(no_ray)], expected, "a hole");
    }

    #[test]
    fn unusable_scales_and_distances_are_refused_and_the_titles_typeless_vectors_are_read() {
        let (now, before) = walk();
        assert!(constants(SIZE, &now, &before, PIXELS, FAR).is_ok());
        for scale in [[0.0, 1.0], [1.0, f32::NAN]] {
            assert!(constants(SIZE, &now, &before, scale, FAR).is_err());
        }
        for far in [0.0, f32::NAN, f32::INFINITY] {
            assert!(constants(SIZE, &now, &before, PIXELS, far).is_err());
        }
        assert_eq!(motion_view(DXGI_FORMAT_R16G16_TYPELESS), Some(DXGI_FORMAT_R16G16_FLOAT));
        assert_eq!(motion_view(DXGI_FORMAT_R32G32_TYPELESS), Some(DXGI_FORMAT_R32G32_FLOAT));
        assert_eq!(motion_view(DXGI_FORMAT_R16G16B16A16_FLOAT), None);
    }
}
