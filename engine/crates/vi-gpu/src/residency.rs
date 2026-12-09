//! Targeted WDDM residency hints, adapted from larpcity/larp v1.3.1-rc.2.
//! Only hot render-target/depth allocations are promoted. Never change
//! resource layout, texture quality, aliasing rules, or forced residency.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESIDENCY_PRIORITY_HIGH, ID3D12Device, ID3D12Device1,
    ID3D12Heap, ID3D12Pageable, ID3D12Resource,
};
use windows::core::Interface;

fn flag_on(value: Option<&str>) -> bool {
    value.map(str::trim).is_none_or(|v| {
        !["0", "off", "false", "no"].iter().any(|x| v.eq_ignore_ascii_case(x))
    })
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = flag_on(std::env::var("VI_RESIDENCY_PRIORITY").ok().as_deref());
        tracing::info!(on, "residency: hot render target/depth allocation priority");
        on
    })
}

pub(crate) const fn hot_texture(flags: u32) -> bool {
    flags & 3 != 0
}

pub(crate) fn alias_pool(device: &ID3D12Device, heap: &ID3D12Heap, has_hot_target: bool) {
    static ON: OnceLock<bool> = OnceLock::new();
    if has_hot_target && enabled() && *ON.get_or_init(|| {
        flag_on(std::env::var("VI_RESIDENCY_ALIAS_POOL").ok().as_deref())
    }) {
        if let Ok(pageable) = heap.cast::<ID3D12Pageable>() {
            let _ = promote(device, &pageable);
        }
    }
}

/// For committed resources only. A placed texture takes its heap's priority.
pub(crate) fn committed_texture(device: &ID3D12Device, resource: &ID3D12Resource, flags: u32) {
    if hot_texture(flags) && enabled() {
        if let Ok(pageable) = resource.cast::<ID3D12Pageable>() {
            let _ = promote(device, &pageable);
        }
    }
}

fn promote(device: &ID3D12Device, pageable: &ID3D12Pageable) -> windows::core::Result<()> {
    let device1 = device.cast::<ID3D12Device1>()?;
    let objects = [Some(pageable.clone())];
    let priorities = [D3D12_RESIDENCY_PRIORITY_HIGH];
    // SAFETY: both arrays have one element and hold a live pageable.
    let result = unsafe { device1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
    static SUCCESS: AtomicBool = AtomicBool::new(false);
    static FAILED: AtomicBool = AtomicBool::new(false);
    match &result {
        Ok(()) if !SUCCESS.swap(true, Ordering::Relaxed) => {
            tracing::info!("residency: high priority applied to hot D3D12 allocation");
        }
        Err(e) if !FAILED.swap(true, Ordering::Relaxed) => {
            tracing::warn!(error = %e, "residency: hint rejected; retaining existing allocation");
        }
        _ => {}
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_render_targets_and_depth_are_promoted() {
        for flags in 0..32 {
            assert_eq!(hot_texture(flags), flags & 3 != 0);
        }
        assert!(!hot_texture(4)); // UAV-only
        assert!(flag_on(None));
        assert!(flag_on(Some("on")));
        for off in ["0", "off", "FALSE", " no "] {
            assert!(!flag_on(Some(off)));
        }
    }

    #[test]
    #[ignore = "requires a D3D12 device"]
    fn real_heap_accepts_high_residency_priority() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Direct3D12::*;
        let mut device: Option<ID3D12Device> = None;
        unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.unwrap();
        let device = device.unwrap();
        let desc = D3D12_HEAP_DESC {
            SizeInBytes: 65536,
            Properties: D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_DEFAULT, CreationNodeMask: 1, VisibleNodeMask: 1, ..Default::default()
            },
            Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_RT_DS_TEXTURES,
            ..Default::default()
        };
        let mut heap: Option<ID3D12Heap> = None;
        unsafe { device.CreateHeap(&desc, &mut heap) }.unwrap();
        promote(&device, &heap.unwrap().cast::<ID3D12Pageable>().unwrap()).unwrap();
    }
}
