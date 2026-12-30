use std::ptr::{from_ref, null};
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_R16G16B16A16_TYPELESS,
    DXGI_SAMPLE_DESC,
};
use windows::core::{IUnknown, Interface, PCSTR};

use super::{
    ACCESS_COPY_DEST, ACCESS_COPY_SOURCE, ACCESS_NO_ACCESS, ACCESS_RENDER_TARGET,
    ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS, GROUP_TEXTURE, Group, LAYOUT_COPY_DEST,
    LAYOUT_COPY_SOURCE, LAYOUT_RENDER_TARGET, LAYOUT_SHADER_RESOURCE, LAYOUT_UNDEFINED,
    LAYOUT_UNORDERED_ACCESS, SYNC_ALL_SHADING, SYNC_COMPUTE_SHADING, SYNC_COPY, SYNC_NONE,
    SYNC_RENDER_TARGET, TextureRecord, WHOLE, title_groups,
};
use crate::host::{Host, HostList, host, wait_test_support};
use crate::object::{S_OK, This};
use crate::resource::{self, HostTexture};

struct TitleTexture(IUnknown, Arc<HostTexture>);

impl TitleTexture {
    fn new(
        format: DXGI_FORMAT,
        flags: D3D12_RESOURCE_FLAGS,
        mips: u16,
        initial: D3D12_RESOURCE_STATES,
    ) -> Self {
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 4,
            DepthOrArraySize: 1,
            MipLevels: mips,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Flags: flags,
            ..Default::default()
        };
        let mut raw = null();
        assert_eq!(
            resource::create_committed(
                null(),
                from_ref(&heap).cast(),
                0,
                from_ref(&desc).cast(),
                initial.0 as u32,
                null(),
                &resource::PAGEABLE_IIDS[0],
                &mut raw
            ),
            S_OK
        );
        assert!(!raw.is_null());
        // The returned guest interface owns one reference and has the IUnknown release slot.
        let owner = unsafe { IUnknown::from_raw(raw.cast_mut().cast()) };
        Self(owner, resource::host_copy(raw).expect("host texture"))
    }

    fn guest(&self) -> This {
        self.0.as_raw().cast()
    }

    /// The title's objects of `descs` at `addresses` of its alias pool, in
    /// no layout: all made before the first has a host copy, as the title
    /// does.
    fn in_pool<const N: usize>(members: [(usize, &D3D12_RESOURCE_DESC1); N]) -> [Self; N] {
        members
            .map(|(address, desc)| Self::made_in_pool(address, desc))
            .map(|owner| {
                let copy = resource::host_copy(owner.as_raw().cast()).expect("host texture");
                Self(owner, copy)
            })
    }

    /// The title's object of `desc` at `address` of its alias pool, with no
    /// host copy.
    fn made_in_pool(address: usize, desc: &D3D12_RESOURCE_DESC1) -> IUnknown {
        let mut raw = null();
        let device = std::ptr::without_provenance::<u8>(8); // Only compared with null.
        let made = resource::create_at_address(
            device.cast(),
            address as u64,
            from_ref(desc).cast(),
            LAYOUT_UNDEFINED,
            null(),
            &resource::PAGEABLE_IIDS[0],
            &mut raw,
        );
        assert_eq!(made, S_OK);
        // As in `new`.
        unsafe { IUnknown::from_raw(raw.cast_mut().cast()) }
    }

    fn entry(&self, from: (u32, u32, u32), to: (u32, u32, u32), flags: u32) -> TextureRecord {
        TextureRecord {
            sync: [from.0, to.0],
            access: [from.1, to.1],
            layout: [from.2, to.2],
            resource: self.guest() as usize,
            sub: WHOLE,
            flags,
            _pad: 0,
        }
    }
}

fn title_barrier(list: &HostList, entry: TextureRecord) {
    title_barriers(list, &[entry]);
}

fn title_barriers(list: &HostList, entries: &[TextureRecord]) {
    let group = Group {
        kind: GROUP_TEXTURE,
        count: entries.len() as u32,
        records: entries.as_ptr().cast(),
    };
    title_groups(list, 1, from_ref(&group).cast());
}

// Host::execute drains its info queue before returning; observe messages as emitted.
unsafe extern "system" fn message(
    _: D3D12_MESSAGE_CATEGORY,
    severity: D3D12_MESSAGE_SEVERITY,
    id: D3D12_MESSAGE_ID,
    description: PCSTR,
    context: *mut std::ffi::c_void,
) {
    if severity.0 <= D3D12_MESSAGE_SEVERITY_ERROR.0 || id == D3D12_MESSAGE_ID_INVALID_BARRIER_ACCESS
    {
        // Each registration passes its own static AtomicI32, valid even during teardown.
        let error = unsafe { &*context.cast::<AtomicI32>() };
        if error.compare_exchange(-1, id.0, Relaxed, Relaxed).is_ok() && !description.is_null() {
            use std::io::Write;
            // The info queue supplies a NUL-terminated description for this callback.
            let text = unsafe { std::ffi::CStr::from_ptr(description.as_ptr().cast()) };
            let _ = writeln!(
                std::io::stderr().lock(),
                "D3D12 ID {}: {}",
                id.0,
                text.to_string_lossy()
            );
        }
    }
}

struct Callback(ID3D12InfoQueue1, u32, &'static AtomicI32);
impl Callback {
    fn listen(host: &Host, error: &'static AtomicI32) -> Option<Self> {
        let queue = host.device.cast::<ID3D12InfoQueue1>().ok()?;
        error.store(-1, Relaxed);
        let mut cookie = 0;
        unsafe {
            queue.RegisterMessageCallback(
                Some(message),
                D3D12_MESSAGE_CALLBACK_FLAG_NONE,
                from_ref(error).cast_mut().cast(),
                &mut cookie,
            )
        }
        .unwrap();
        Some(Self(queue, cookie, error))
    }

    fn assert_clean(&self) {
        assert_eq!(self.2.load(Relaxed), -1, "D3D12 validation message ID");
    }
}
impl Drop for Callback {
    fn drop(&mut self) {
        let _ = unsafe { self.0.UnregisterMessageCallback(self.1) };
    }
}

/// A pool of parts of `POOL_PART` bytes that show the same pages.
static POOL_PART: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static POOL_AT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn parts_share(from: usize, to: usize, out: &mut Vec<(usize, [usize; 2])>) -> bool {
    let (base, part) = (POOL_AT.load(Relaxed), POOL_PART.load(Relaxed));
    out.extend(
        (from..to)
            .step_by(64 << 10)
            .map(|at| (at, [1, (at - base) % part])),
    );
    true
}

/// The title places its pool at `base`, of `parts` parts.
fn place_pool(base: usize, parts: usize) {
    let (kind, flags, protect) = crate::regions::POOL;
    let len = parts * POOL_PART.load(Relaxed);
    crate::regions::reserved(base, len, kind, flags, protect, false);
}

/// Whether a pool shares by what it needs is decided once for a placement
/// of it, before a host copy of any member is made; a placement after one
/// that shares does too.
#[test]
#[ignore = "requires a discrete NVIDIA card with a budget of 10 GiB to under 16 GiB on Windows; run in isolation without SUSPECT_ALIAS_SHARE"]
fn a_placement_of_the_pool_shares_by_its_need_on_hardware() {
    if host().is_none() {
        eprintln!("skipped: no D3D12 host with enhanced barriers here");
        return;
    }
    let Some(budget) = crate::cardmem::figures().map(|f| f.budget) else {
        eprintln!("skipped: the card gives no memory figures");
        return;
    };
    if !crate::cardmem::may_share_by_need() || !(10 << 30..16 << 30).contains(&budget) {
        eprintln!(
            "skipped: needs a discrete NVIDIA card with a budget of 10 GiB to under 16 GiB on Windows,              without SUSPECT_ALIAS_SHARE (budget here: {} MB)",
            budget >> 20
        );
        return;
    }
    const PART: usize = 1 << 30;
    let member = |side: u32| D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(side),
        Height: side,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
        ..Default::default()
    };
    let (small, large) = (member(64), member(8192));
    let many = (budget / 3).div_ceil(512 << 20) as usize;
    let base = 0x7000_0000_0000usize;
    POOL_AT.store(base, Relaxed);
    POOL_PART.store(PART, Relaxed);
    crate::regions::mapped_pages_from(parts_share);

    place_pool(base, many + 2);
    let [first] = TitleTexture::in_pool([(base, &small)]);
    assert!(!first.1.pooled() && !crate::cardmem::share_pool());
    let late: Vec<_> = (2..many + 2)
        .map(|part| TitleTexture::made_in_pool(base + part * PART, &large))
        .collect();
    let [second] = TitleTexture::in_pool([(base + PART, &small)]);
    assert!(!second.1.pooled() && !crate::cardmem::share_pool());
    drop((first, second));

    place_pool(base, many + 2);
    let [first] = TitleTexture::in_pool([(base, &small)]);
    assert!(first.1.pooled() && crate::cardmem::share_pool());
    drop((first, late));

    place_pool(base, many + 2);
    let [first] = TitleTexture::in_pool([(base, &small)]);
    assert!(first.1.pooled() && crate::cardmem::share_pool());
}

/// The title's members of a pool that shares memory, through the calls the
/// title makes: one is filled, another of the same pages is discarded into
/// a layout shaders read, part of it is written, and the rest must be zero.
/// With no discard it holds the first one's texels, which shows the two do
/// share memory here.
#[test]
#[ignore = "requires hardware D3D12 enhanced barriers and SUSPECT_D3D12_DEBUG=1; run in isolation"]
fn a_pooled_texture_discarded_for_shaders_reads_zero_on_hardware() {
    // Read once, at the first host copy in a pool. (Run in isolation.)
    unsafe { std::env::set_var("SUSPECT_ALIAS_SHARE", "1") };
    let host = host().expect("D3D12 host with enhanced barriers");
    eprintln!("D3D12 adapter: {}", wait_test_support::adapter_name(host));
    static ERROR: AtomicI32 = AtomicI32::new(-1);
    let callback = Callback::listen(host, &ERROR)
        .expect("enable SUSPECT_D3D12_DEBUG=1 with Windows Graphics Tools installed");
    const HALF: usize = 64 << 20;
    // Never given back: the title's memory outlives its resources.
    let room = std::alloc::Layout::from_size_align(2 * HALF, 64 << 10).unwrap();
    let base = unsafe { std::alloc::alloc_zeroed(room) } as usize;
    assert_ne!(base, 0);
    POOL_AT.store(base, Relaxed);
    POOL_PART.store(HALF, Relaxed);
    crate::regions::mapped_pages_from(parts_share);

    const NOTHING: (u32, u32, u32) = (SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED);
    const TARGET: (u32, u32, u32) = (
        SYNC_RENDER_TARGET,
        ACCESS_RENDER_TARGET,
        LAYOUT_RENDER_TARGET,
    );
    const UNORDERED: (u32, u32, u32) = (
        SYNC_COMPUTE_SHADING,
        ACCESS_UNORDERED_ACCESS,
        LAYOUT_UNORDERED_ACCESS,
    );
    const READ: (u32, u32, u32) = (
        SYNC_ALL_SHADING,
        ACCESS_SHADER_RESOURCE,
        LAYOUT_SHADER_RESOURCE,
    );
    const COPY_TO: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_DEST, LAYOUT_COPY_DEST);
    const COPY_FROM: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_SOURCE, LAYOUT_COPY_SOURCE);
    let (rt, ua) = (
        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    );
    let (typed, typeless) = (
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_TYPELESS,
    );
    // 8 bytes a texel: 16 MiB flat, past one copy of zeros; 16 MiB deep.
    let shaped = |deep: bool, format, flags| D3D12_RESOURCE_DESC1 {
        Dimension: if deep {
            D3D12_RESOURCE_DIMENSION_TEXTURE3D
        } else {
            D3D12_RESOURCE_DIMENSION_TEXTURE2D
        },
        Width: if deep { 256 } else { 2048 },
        Height: if deep { 256 } else { 1024 },
        DepthOrArraySize: if deep { 32 } else { 1 },
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: flags,
        ..Default::default()
    };
    let filler = D3D12_RESOURCE_DESC1 {
        Height: 3072,
        ..shaped(false, typed, rt | ua)
    };
    const DISCARD: u32 = 1;
    const WRITTEN: usize = 512;
    for (what, desc, to, flags, zero) in [
        ("no discard", shaped(false, typed, ua), UNORDERED, 0, false),
        (
            "target, unordered",
            shaped(false, typed, rt | ua),
            UNORDERED,
            DISCARD,
            true,
        ),
        (
            "target, read",
            shaped(false, typed, rt | ua),
            READ,
            DISCARD,
            true,
        ),
        (
            "unordered only",
            shaped(false, typed, ua),
            UNORDERED,
            DISCARD,
            true,
        ),
        (
            "volume, unordered only",
            shaped(true, typed, ua),
            UNORDERED,
            DISCARD,
            true,
        ),
        (
            "typeless, unordered only",
            shaped(false, typeless, ua),
            UNORDERED,
            DISCARD,
            true,
        ),
    ] {
        // The title's pool is placed anew, and its members made, before one is used.
        place_pool(base, 2);
        let [first, second] = TitleTexture::in_pool([(base, &filler), (base + HALF, &desc)]);
        assert!(
            first.1.pooled() && second.1.pooled(),
            "placed in the pool's heap"
        );

        let list = host.new_list().unwrap();
        list.mark_work();
        title_barrier(&list, first.entry(NOTHING, TARGET, DISCARD));
        let rtv = host.rtv(0, Some(&first.1.texture), None);
        unsafe { list.list.ClearRenderTargetView(rtv, &[0.75; 4], None) };
        // One is let go and the other taken into use in one call, with no
        // wait for the first's draws but its own.
        title_barriers(
            &list,
            &[
                first.entry(TARGET, NOTHING, 0),
                second.entry(NOTHING, to, flags),
            ],
        );
        callback.assert_clean();
        // What the title writes then stands: a run of texels of the first's.
        title_barriers(&list, &[second.entry(to, COPY_TO, 0)]);
        let written = [0x3Cu8; WRITTEN];
        let (source, bytes) = list.upload(host, WRITTEN as u64).unwrap();
        unsafe { bytes.copy_from(written.as_ptr(), WRITTEN) };
        let at = D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(&second.1.texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: unsafe { std::mem::transmute_copy(&source) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: desc.Format,
                        Width: (WRITTEN / 8) as u32,
                        Height: 1,
                        Depth: 1,
                        RowPitch: WRITTEN as u32,
                    },
                },
            },
        };
        // Both are borrowed, and outlive the synchronous submission.
        super::flush(&list);
        unsafe { list.list.CopyTextureRegion(&at, 0, 0, 0, &from, None) };
        title_barrier(&list, second.entry(COPY_TO, COPY_FROM, 0));
        super::flush(&list);
        let (buffer, placed) =
            crate::capture::read_back(&host.device, &list.list, &second.1.texture).unwrap();
        let shape = placed.Footprint;
        let rows = (shape.Height * shape.Depth) as usize;
        let (row, pitch) = (shape.Width as usize * 8, shape.RowPitch as usize);
        let mut texels = vec![0xAAu8; row * rows];
        list.defer_read_back(buffer, texels.as_mut_ptr(), [row, rows, pitch]);
        list.close();
        host.execute(&[&list]);
        callback.assert_clean();
        assert_eq!(texels[..WRITTEN], written, "{what}: what the title wrote");
        let stale = texels[WRITTEN..].iter().filter(|&&b| b != 0).count();
        eprintln!("{what}: {stale} of {} bytes not zero", texels.len());
        if zero {
            assert_eq!(stale, 0, "{what}: bytes that hold another member's texels");
        } else {
            assert_ne!(stale, 0, "{what}: the two members do not share memory");
        }
    }
}

/// The title places its pool again while view slots still show members of
/// the one before: a slot whose view has ended lets go of its resource, one
/// whose view is live goes on showing it, and the old heap goes with the
/// last of them. Slots that show anything else are left as they are.
#[test]
#[ignore = "requires hardware D3D12 enhanced barriers and SUSPECT_D3D12_DEBUG=1; run in isolation"]
fn a_replaced_pool_goes_once_no_live_view_shows_it_on_hardware() {
    use crate::{descriptor, hostmem};
    // Read once, at the first host copy in a pool. (Run in isolation.)
    unsafe { std::env::set_var("SUSPECT_ALIAS_SHARE", "1") };
    let host = host().expect("D3D12 host with enhanced barriers");
    const HALF: usize = 64 << 20;
    // Never given back: the title's memory outlives its resources.
    let room = std::alloc::Layout::from_size_align(2 * HALF, 64 << 10).unwrap();
    let base = unsafe { std::alloc::alloc_zeroed(room) } as usize;
    assert_ne!(base, 0);
    POOL_AT.store(base, Relaxed);
    POOL_PART.store(HALF, Relaxed);
    crate::regions::mapped_pages_from(parts_share);
    let member = D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 256,
        Height: 256,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    // Two members with pages of their own, in either placement.
    let members = [(base, &member), (base + (16 << 20), &member)];

    // The title's description is followed by words of its own (zeros here).
    let desc = [descriptor::HeapDesc::views(8); 2];
    let mut views = null();
    let made = descriptor::create_heap(
        null(),
        desc.as_ptr(),
        &resource::PAGEABLE_IIDS[0],
        &mut views,
    );
    assert_eq!(made, S_OK);
    // As in `TitleTexture::new`.
    let _views = unsafe { IUnknown::from_raw(views.cast_mut().cast()) };
    let views = descriptor::heap(views);
    let slots = views.host().expect("a host view heap");
    // Listened to from here: the layer reports the size of the host's view
    // heap, past what D3D12 promises and taken by the driver.
    static ERROR: AtomicI32 = AtomicI32::new(-1);
    let callback = Callback::listen(host, &ERROR)
        .expect("enable SUSPECT_D3D12_DEBUG=1 with Windows Graphics Tools installed");
    let show = |slot: u32, texture: &TitleTexture| {
        descriptor::create_srv(null(), texture.guest(), null(), views.handle(slot).unwrap());
        assert_eq!(
            slots.kept_by(slot).as_ref(),
            Some(&texture.1.texture),
            "slot {slot}"
        );
    };
    const ENDED: u32 = 1;
    const LIVE: u32 = 2;
    const ALONE: u32 = 3;
    const NEXT: u32 = 4;

    place_pool(base, 2);
    let [ended, live] = TitleTexture::in_pool(members);
    let alone = TitleTexture::new(
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        D3D12_RESOURCE_FLAG_NONE,
        1,
        D3D12_RESOURCE_STATE_COMMON,
    );
    show(ENDED, &ended);
    show(LIVE, &live);
    show(ALONE, &alone);
    let at = crate::poolheap::heap_of(&live.1.texture).expect("placed in the pool's heap");
    assert_eq!(crate::poolheap::heap_of(&ended.1.texture), Some(at));
    assert_eq!(crate::poolheap::heap_of(&alone.1.texture), None);
    // The memory report's figure for the pool's heaps: one counts until the
    // host destroys it.
    let shared = || {
        let held = hostmem::now().largest(hostmem::Place::Card);
        let pool = |p: &&(hostmem::Pool, u64)| matches!(p.0, hostmem::Pool::AliasPool);
        held.iter().find(pool).map_or(0, |p| p.1)
    };
    let one = shared();
    assert_ne!(one, 0);

    // The live one has texels to be found after the pool is placed again.
    const NOTHING: (u32, u32, u32) = (SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED);
    const TARGET: (u32, u32, u32) = (
        SYNC_RENDER_TARGET,
        ACCESS_RENDER_TARGET,
        LAYOUT_RENDER_TARGET,
    );
    const COPY_FROM: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_SOURCE, LAYOUT_COPY_SOURCE);
    let list = host.new_list().unwrap();
    list.mark_work();
    title_barrier(&list, live.entry(NOTHING, TARGET, 1));
    let rtv = host.rtv(0, Some(&live.1.texture), None);
    unsafe { list.list.ClearRenderTargetView(rtv, &[1.0; 4], None) };
    title_barrier(&list, live.entry(TARGET, COPY_FROM, 0));
    list.close();
    host.execute(&[&list]);
    drop(list);
    callback.assert_clean();

    drop(ended);
    place_pool(base, 2);
    let [next, _other] = TitleTexture::in_pool(members);
    show(NEXT, &next);
    assert_ne!(crate::poolheap::heap_of(&next.1.texture), Some(at));
    assert_eq!(shared(), 2 * one);

    // A submission looks at the slots.
    let list = host.new_list().unwrap();
    list.mark_work();
    let (buffer, placed) =
        crate::capture::read_back(&host.device, &list.list, &live.1.texture).unwrap();
    let shape = placed.Footprint;
    let (row, rows) = (shape.Width as usize * 8, shape.Height as usize);
    let mut texels = vec![0u16; row / 2 * rows];
    list.defer_read_back(
        buffer,
        texels.as_mut_ptr().cast(),
        [row, rows, shape.RowPitch as usize],
    );
    list.close();
    host.execute(&[&list]);
    drop(list);
    callback.assert_clean();
    let white = 0x3C00;
    assert!(
        texels.iter().all(|&t| t == white),
        "the live member's texels"
    );
    assert_eq!(slots.kept_by(ENDED), None);
    let still = |slot: u32, texture: &TitleTexture| {
        assert_eq!(
            slots.kept_by(slot).as_ref(),
            Some(&texture.1.texture),
            "slot {slot}"
        );
    };
    still(LIVE, &live);
    still(ALONE, &alone);
    still(NEXT, &next);

    // The next look changes nothing while the live one is there.
    let later = crate::host::now_ms() + 10_000;
    host.let_replaced_pools_go_at(later);
    still(LIVE, &live);
    assert_eq!(shared(), 2 * one);

    // The title releases it: its view ends, and the heap goes.
    drop(live);
    host.let_replaced_pools_go_at(later + 10_000);
    assert_eq!(slots.kept_by(LIVE), None);
    host.let_replaced_pools_go_at(later + 20_000);
    assert_eq!(shared(), one);
    still(ALONE, &alone);
    still(NEXT, &next);
    assert!(next.1.pooled());
    callback.assert_clean();
}


/// What a member of a pool holds, read by the title with no discard before.
fn texels_of(host: &'static Host, texture: &TitleTexture, from: (u32, u32, u32)) -> Vec<u16> {
    let list = host.new_list().unwrap();
    list.mark_work();
    title_barrier(&list, texture.entry(from, (SYNC_COPY, ACCESS_COPY_SOURCE, LAYOUT_COPY_SOURCE), 0));
    super::flush(&list);
    let (buffer, placed) = crate::capture::read_back(&host.device, &list.list, &texture.1.texture).unwrap();
    let shape = placed.Footprint;
    let (row, rows) = (shape.Width as usize * 8, shape.Height as usize);
    let mut texels = vec![0xAAAAu16; row / 2 * rows];
    list.defer_read_back(buffer, texels.as_mut_ptr().cast(), [row, rows, shape.RowPitch as usize]);
    list.close();
    host.execute(&[&list]);
    texels
}

/// A list that takes `texture` into use as a target and clears it to `value`.
fn painted(host: &'static Host, texture: &TitleTexture, value: f32) -> HostList {
    let list = host.new_list().unwrap();
    list.mark_work();
    title_barrier(
        &list,
        texture.entry(
            (SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED),
            (SYNC_RENDER_TARGET, ACCESS_RENDER_TARGET, LAYOUT_RENDER_TARGET),
            1,
        ),
    );
    let rtv = host.rtv(0, Some(&texture.1.texture), None);
    unsafe { list.list.ClearRenderTargetView(rtv, &[value; 4], None) };
    list
}

/// The title places its pool again as at a change of render scale or
/// upscaler: everything of the one before is released, and then every object
/// of the next is made and used on the same thread. A list that the title
/// recorded and did not send still holds something of the old pool until that
/// thread comes to reset it, so the old heap cannot go in between, however
/// long the title waits. The next pool has that heap then, with zeros in it,
/// and there are never two: an 8 GB card has no room for both.
/// A pool that does not fit there gets a heap of its own.
#[test]
#[ignore = "requires hardware D3D12 enhanced barriers; run in isolation"]
fn a_released_pools_heap_goes_to_the_next_placement_on_hardware() {
    use crate::{descriptor, hostmem};
    // As in the test above.
    unsafe { std::env::set_var("SUSPECT_ALIAS_SHARE", "1") };
    suspect_core::logging::init();
    let host = host().expect("D3D12 host with enhanced barriers");
    const HALF: usize = 128 << 20;
    let room = std::alloc::Layout::from_size_align(2 * HALF, 64 << 10).unwrap();
    let base = unsafe { std::alloc::alloc_zeroed(room) } as usize;
    assert_ne!(base, 0);
    POOL_AT.store(base, Relaxed);
    POOL_PART.store(HALF, Relaxed);
    crate::regions::mapped_pages_from(parts_share);
    // 8 bytes a texel: 14, 32 and 1 MiB.
    let member = |width: u64, height: u32| D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: width,
        Height: height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let (same, large, small) = (member(2048, 896), member(2048, 2048), member(512, 256));
    let pool = |desc| [(base, desc), (base + (48 << 20), desc)];
    let desc = [descriptor::HeapDesc::views(8); 2];
    let mut views = null();
    let made = descriptor::create_heap(null(), desc.as_ptr(), &resource::PAGEABLE_IIDS[0], &mut views);
    assert_eq!(made, S_OK);
    let _views = unsafe { IUnknown::from_raw(views.cast_mut().cast()) };
    let views = descriptor::heap(views);
    let slots = views.host().expect("a host view heap");
    let shared = || {
        let held = hostmem::now().largest(hostmem::Place::Card);
        let pool = |p: &&(hostmem::Pool, u64)| matches!(p.0, hostmem::Pool::AliasPool);
        held.iter().find(pool).map_or(0, |p| p.1)
    };
    const NOTHING: (u32, u32, u32) = (SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED);
    // The title makes every object before any is used. How long that takes.
    let place = |desc| {
        place_pool(base, 2);
        let began = std::time::Instant::now();
        let made = pool(desc).map(|(address, desc)| TitleTexture::made_in_pool(address, desc));
        let took = began.elapsed();
        let used = made.map(|owner| {
            let copy = resource::host_copy(owner.as_raw().cast()).expect("host texture");
            TitleTexture(owner, copy)
        });
        assert!(used.iter().all(|t| t.1.pooled()));
        (used, took)
    };

    let ranked = crate::residency::counts();
    let (mut last, _) = place(&same);
    let one = shared();
    assert_ne!(one, 0);
    // The heap of the start as well as those made later, on every card.
    assert!(crate::residency::counts()[0] > ranked[0], "the first heap is ranked high");
    assert_eq!(crate::residency::counts()[3], ranked[3], "the driver takes the rank");
    let first = crate::poolheap::heap_of(&last[0].1.texture).expect("placed in the pool's heap");
    // Several changes one behind the other, as the search for a setting makes.
    for change in 1..=3 {
        for (slot, texture) in last.iter().enumerate() {
            descriptor::create_srv(null(), texture.guest(), null(), views.handle(slot as u32).unwrap());
            assert_eq!(slots.kept_by(slot as u32).as_ref(), Some(&texture.1.texture));
        }
        for texture in &last {
            let sent = painted(host, texture, 1.0);
            sent.close();
            assert_ne!(host.execute_own(&sent), 0, "sent and not waited for");
        }
        let unsent = painted(host, &last[0], 0.5);
        let old = last[0].1.texture.clone();
        drop(last);
        assert!(crate::host::references(&old) > 1, "the list still holds it");
        drop(old);

        let (next, took) = place(&same);
        assert!(took.as_millis() < 250, "change {change}: the title's thread stood for {took:?}");
        assert_eq!(shared(), one, "change {change}: one heap, never two");
        assert_eq!(crate::poolheap::heap_of(&next[0].1.texture), Some(first), "change {change}");
        for texture in &next {
            let stale = texels_of(host, texture, NOTHING).iter().filter(|&&t| t != 0).count();
            assert_eq!(stale, 0, "change {change}: texels of the placement before");
        }
        // Now the title's thread comes to the list.
        drop(unsent);
        last = next;
    }

    // One of the old objects is let go only once the next ones are made, as
    // where the title makes an object in place of another: its heap goes to
    // the next placement all the same.
    let unsent = painted(host, &last[0], 0.5);
    let [early, late] = last;
    let sent = painted(host, &late, 1.0);
    sent.close();
    assert_ne!(host.execute_own(&sent), 0, "sent and not waited for");
    drop((sent, early));
    place_pool(base, 2);
    let owners = pool(&same).map(|(address, desc)| TitleTexture::made_in_pool(address, desc));
    drop(late);
    let last = owners.map(|owner| {
        let copy = resource::host_copy(owner.as_raw().cast()).expect("host texture");
        TitleTexture(owner, copy)
    });
    assert_eq!(shared(), one, "one heap, never two, though an object went late");
    assert_eq!(crate::poolheap::heap_of(&last[0].1.texture), Some(first));
    for texture in &last {
        assert!(texels_of(host, texture, NOTHING).iter().all(|&t| t == 0), "texels of the placement before");
    }
    drop(unsent);
    let mut last = last;

    // A pool that does not fit gets a heap of its own, and so does one that
    // would leave most of it unused. The one before goes once the list does.
    for desc in [&large, &small] {
        let before = shared();
        let unsent = painted(host, &last[0], 0.5);
        drop(last);
        let (next, took) = place(desc);
        assert!(took.as_millis() < 250, "the title's thread stood for {took:?}");
        let both = shared();
        assert!(both > before, "{} MB, {} MB before", both >> 20, before >> 20);
        drop(unsent);
        // (Where one lies in the heap is told to the card by a submission,
        // which holds it until then.)
        for texture in &next {
            let sent = painted(host, texture, 1.0);
            sent.close();
            host.execute(&[&sent]);
        }
        for later in 1..=2 {
            host.let_replaced_pools_go_at(crate::host::now_ms() + later * 20_000);
        }
        assert_eq!(shared(), both - before);
        last = next;
    }

    // What the title still has an object in stays as it is.
    let [kept, other] = last;
    let sent = painted(host, &kept, 1.0);
    sent.close();
    host.execute(&[&sent]);
    drop((sent, other));
    let before = shared();
    let (next, _) = place(&small);
    assert_eq!(shared(), 2 * before);
    assert_ne!(crate::poolheap::heap_of(&next[0].1.texture), crate::poolheap::heap_of(&kept.1.texture));
    let sent = painted(host, &next[0], 0.0);
    sent.close();
    host.execute(&[&sent]);
    let target = (SYNC_RENDER_TARGET, ACCESS_RENDER_TARGET, LAYOUT_RENDER_TARGET);
    assert!(texels_of(host, &kept, target).iter().all(|&t| t == 0x3C00), "the texels of an object the title kept");
}

/// The same change on a card as full as the game has it: what the next
/// placement has is in the card's memory at once. With a heap of its own
/// beside the old one it was not, whatever Windows says of its use: copies in
/// it took some twenty times as long, for seconds, which is the 2 frames a
/// second of the game.
#[test]
#[ignore = "fills the card's memory for some seconds; requires a card with a budget under 10 GiB and enhanced barriers; run in isolation"]
fn a_change_on_a_full_card_keeps_the_pool_in_its_memory_on_hardware() {
    unsafe { std::env::set_var("SUSPECT_ALIAS_SHARE", "1") };
    suspect_core::logging::init();
    let host = host().expect("D3D12 host with enhanced barriers");
    let figures = || crate::cardmem::figures_readonly(true).expect("the card's memory figures");
    let start = figures();
    if start.system >= 10 << 30 || start.system < 4 << 30 {
        eprintln!("skipped: needs a card with a budget of 4 to 10 GiB (here: {} MB)", start.system >> 20);
        return;
    }
    // Addresses alone: the card owns this memory, no byte of it is the title's.
    const PART: usize = 1 << 30;
    let base = 0x7000_0000_0000usize;
    POOL_AT.store(base, Relaxed);
    POOL_PART.store(PART, Relaxed);
    crate::regions::mapped_pages_from(parts_share);
    // 384 MiB each, as large together as the game's pool.
    let member = D3D12_RESOURCE_DESC1 {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: 8192,
        Height: 6144,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R16G16B16A16_FLOAT,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let members = [(base, &member), (base + (PART / 2), &member)];
    const NOTHING: (u32, u32, u32) = (SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED);
    const FROM: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_SOURCE, LAYOUT_COPY_SOURCE);
    const TO: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_DEST, LAYOUT_COPY_DEST);

    place_pool(base, 1);
    let mut last = TitleTexture::in_pool(members);
    assert!(last.iter().all(|t| t.1.pooled()));
    // The rest of the game: the card is full but for less than another pool.
    const PIECE: u64 = 64 << 20;
    let mut rest = Vec::new();
    while figures().used + (700 << 20) < start.system {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: PIECE,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let own = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut made = None::<ID3D12Resource>;
        unsafe {
            host.device
                .CreateCommittedResource(&own, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made)
        }
        .expect("a piece of the rest");
        rest.extend(made);
        assert!(rest.len() < 200);
    }
    // A frame: the pool copied within itself, and a little of all the rest.
    let frame = |pool: &[TitleTexture; 2], new: bool| {
        let list = host.new_list().unwrap();
        list.mark_work();
        let from = if new { [NOTHING; 2] } else { [FROM, TO] };
        title_barriers(&list, &[pool[0].entry(from[0], FROM, u32::from(new)), pool[1].entry(from[1], TO, u32::from(new))]);
        super::flush(&list);
        unsafe {
            list.list.CopyResource(&pool[1].1.texture, &pool[0].1.texture);
            for piece in &rest {
                list.list.CopyBufferRegion(piece, PIECE / 2, piece, 0, 1 << 20);
            }
        }
        list.close();
        let began = std::time::Instant::now();
        host.execute(&[&list]);
        began.elapsed().as_secs_f64() * 1e3
    };
    let median = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    frame(&last, true);
    // (Long enough each time that the card has its full clocks.)
    let usual = median((0..400).map(|_| frame(&last, false)).collect());
    let mut after = Vec::new();
    for _ in 0..4 {
        let unsent = painted(host, &last[0], 0.5);
        drop(last);
        place_pool(base, 1);
        last = TitleTexture::in_pool(members);
        assert!(last.iter().all(|t| t.1.pooled()));
        frame(&last, true);
        // The title's thread has gone on.
        drop(unsent);
        after.push(median((0..60).map(|_| frame(&last, false)).collect()));
        // Until all is quick again, or for five seconds.
        let began = std::time::Instant::now();
        while frame(&last, false) > usual * 2.0 && began.elapsed().as_secs() < 5 {}
        eprintln!("a frame took {usual:.1} ms before, {:.1} ms after; quick {:?} later", after[after.len() - 1], began.elapsed());
    }
    assert!(after.iter().all(|&after| after < usual * 5.0), "{usual:.1} ms a frame before, after each change {after:.1?}");
}
/// End-to-end hardware verification of `W5B-1a` (`HostTexture` cached
/// `ZeroCopyPlan`, persistent CPU RTV arena handles, `HostList::stated_all`,
/// and `DZ-1` `(SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED)` + companion
/// `Global::FULL`) across both cold first-use initialization and warm cached
/// second-pass reuse on 16 MiB 2D/3D/typeless pooled textures.
#[test]
#[ignore = "requires hardware D3D12 enhanced barriers; run in isolation"]
fn w5b_cached_discard_zero_rtv_and_copy_plan_zeroes_on_hardware() {
    unsafe { std::env::set_var("SUSPECT_ALIAS_SHARE", "1") };
    let host = host().expect("D3D12 host with enhanced barriers");
    eprintln!("D3D12 adapter: {}", wait_test_support::adapter_name(host));
    static ERROR: AtomicI32 = AtomicI32::new(-1);
    let callback = Callback::listen(host, &ERROR);
    let check_cb = || {
        if let Some(cb) = &callback {
            cb.assert_clean();
        }
        unsafe { host.device.GetDeviceRemovedReason() }.expect("device removed");
    };

    const HALF: usize = 64 << 20;
    let room = std::alloc::Layout::from_size_align(2 * HALF, 64 << 10).unwrap();
    let base = unsafe { std::alloc::alloc_zeroed(room) } as usize;
    assert_ne!(base, 0);
    POOL_AT.store(base, Relaxed);
    POOL_PART.store(HALF, Relaxed);
    crate::regions::mapped_pages_from(parts_share);

    const NOTHING: (u32, u32, u32) = (SYNC_NONE, ACCESS_NO_ACCESS, LAYOUT_UNDEFINED);
    const TARGET: (u32, u32, u32) = (SYNC_RENDER_TARGET, ACCESS_RENDER_TARGET, LAYOUT_RENDER_TARGET);
    const UNORDERED: (u32, u32, u32) = (SYNC_COMPUTE_SHADING, ACCESS_UNORDERED_ACCESS, LAYOUT_UNORDERED_ACCESS);
    const READ: (u32, u32, u32) = (SYNC_ALL_SHADING, ACCESS_SHADER_RESOURCE, LAYOUT_SHADER_RESOURCE);
    const COPY_TO: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_DEST, LAYOUT_COPY_DEST);
    const COPY_FROM: (u32, u32, u32) = (SYNC_COPY, ACCESS_COPY_SOURCE, LAYOUT_COPY_SOURCE);
    let (rt, ua) = (
        D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    );
    let (typed, typeless) = (
        DXGI_FORMAT_R16G16B16A16_FLOAT,
        DXGI_FORMAT_R16G16B16A16_TYPELESS,
    );
    let shaped = |deep: bool, format, flags| D3D12_RESOURCE_DESC1 {
        Dimension: if deep {
            D3D12_RESOURCE_DIMENSION_TEXTURE3D
        } else {
            D3D12_RESOURCE_DIMENSION_TEXTURE2D
        },
        Width: if deep { 256 } else { 2048 },
        Height: if deep { 256 } else { 1024 },
        DepthOrArraySize: if deep { 32 } else { 1 },
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Flags: flags,
        ..Default::default()
    };
    let filler = D3D12_RESOURCE_DESC1 {
        Height: 3072,
        ..shaped(false, typed, rt | ua)
    };
    const DISCARD: u32 = 1;
    const WRITTEN: usize = 512;

    for (what, desc, to, is_rtv) in [
        ("target, unordered", shaped(false, typed, rt | ua), UNORDERED, true),
        ("target, read", shaped(false, typed, rt | ua), READ, true),
        ("unordered only (16 MiB > 8 MiB zero_boxes)", shaped(false, typed, ua), UNORDERED, false),
        ("volume 3D, unordered only", shaped(true, typed, ua), UNORDERED, false),
        ("typeless, unordered only", shaped(false, typeless, ua), UNORDERED, false),
    ] {
        place_pool(base, 2);
        let [first, second] = TitleTexture::in_pool([(base, &filler), (base + HALF, &desc)]);
        assert!(first.1.pooled() && second.1.pooled(), "{what}: placed in pool heap");

        // Run TWICE on the exact same `HostTexture` instance (`second`):
        // pass 0 exercises cold cache initialization, pass 1 exercises warm cached RTV / ZeroCopyPlan!
        for pass in 0..2 {
            let list = host.new_list().unwrap();
            list.mark_work();
            title_barrier(&list, first.entry(NOTHING, TARGET, DISCARD));
            super::flush(&list);
            let rtv = host.rtv(0, Some(&first.1.texture), None);
            unsafe { list.list.ClearRenderTargetView(rtv, &[0.75; 4], None) };
            title_barriers(
                &list,
                &[
                    first.entry(TARGET, NOTHING, 0),
                    second.entry(NOTHING, to, DISCARD),
                ],
            );
            check_cb();
            if is_rtv || second.1.s3_upgraded_rtv() {
                assert!(second.1.ensure_clear_rtvs().is_some(), "{what} pass {pass}: cached RTVs ready");
            } else {
                assert!(second.1.cached_zero_copy_plan().is_some(), "{what} pass {pass}: cached ZeroCopyPlan ready");
            }
            assert!(list.layout_of_now(&second.1, 0).is_some(), "{what} pass {pass}: stated_all recorded layout");

            title_barriers(&list, &[second.entry(to, COPY_TO, 0)]);
            super::flush(&list);
            let written = [if pass == 0 { 0x3Cu8 } else { 0x5Au8 }; WRITTEN];
            let (source, bytes) = list.upload(host, WRITTEN as u64).unwrap();
            unsafe { bytes.copy_from(written.as_ptr(), WRITTEN) };
            let at = D3D12_TEXTURE_COPY_LOCATION {
                pResource: unsafe { std::mem::transmute_copy(&second.1.texture) },
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: unsafe { std::mem::transmute_copy(&source) },
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: desc.Format,
                            Width: (WRITTEN / 8) as u32,
                            Height: 1,
                            Depth: 1,
                            RowPitch: WRITTEN as u32,
                        },
                    },
                },
            };
            unsafe { list.list.CopyTextureRegion(&at, 0, 0, 0, &from, None) };
            title_barrier(&list, second.entry(COPY_TO, COPY_FROM, 0));
            super::flush(&list);
            let (buffer, placed) =
                crate::capture::read_back(&host.device, &list.list, &second.1.texture).unwrap();
            let shape = placed.Footprint;
            let rows = (shape.Height * shape.Depth) as usize;
            let (row, pitch) = (shape.Width as usize * 8, shape.RowPitch as usize);
            let mut texels = vec![0xAAu8; row * rows];
            list.defer_read_back(buffer, texels.as_mut_ptr(), [row, rows, pitch]);
            list.close();
            host.execute(&[&list]);
            check_cb();
            assert_eq!(texels[..WRITTEN], written, "{what} pass {pass}: written prefix");
            let stale = texels[WRITTEN..].iter().filter(|&&b| b != 0).count();
            eprintln!("{what} pass {pass}: {stale} of {} bytes not zero", texels.len());
            assert_eq!(stale, 0, "{what} pass {pass}: all remaining 16 MiB texels zeroed");
        }
    }
}
