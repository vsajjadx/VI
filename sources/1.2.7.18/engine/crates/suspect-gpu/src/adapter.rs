//! The graphics card asked for on a PC with several.
//!
//! `SUSPECT_ADAPTER=<index|name>` picks one card: its number in the list the
//! log prints at start (`host adapters: listed`, DXGI's own order), or a part
//! of its name (`SUSPECT_ADAPTER=RTX`, any case).
//!
//! The host device, Streamline and `suspect precompile` each take the first
//! hardware card of DXGI's high-performance order. The card asked for goes
//! ahead of that order ([`by_performance`]) in all three, so they agree, and
//! what is decided before there is a device (`crate::mfg`, `crate::sysprobe`)
//! is told of the same card ([`passes`]). A card that cannot make the device
//! the layer needs is left for the next one of the order.
//!
//! Unset, or naming no hardware card, nothing changes.

use std::sync::{Once, OnceLock};

use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

/// A card as DXGI lists it (`EnumAdapters1` order).
#[derive(Debug, Clone, PartialEq)]
struct Listed {
    name: String,
    luid: LUID,
    /// The software rasterizer (or a remote adapter): never picked.
    software: bool,
}

impl Listed {
    fn of(desc: &DXGI_ADAPTER_DESC1) -> Self {
        let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
        let flags = (DXGI_ADAPTER_FLAG_SOFTWARE.0 | DXGI_ADAPTER_FLAG_REMOTE.0) as u32;
        Listed {
            name: String::from_utf16_lossy(&desc.Description[..len]),
            luid: desc.AdapterLuid,
            // The Basic Render Driver, also when not flagged.
            software: desc.Flags & flags != 0 || (desc.VendorId == 0x1414 && desc.DeviceId == 0x8c),
        }
    }
}

/// The card `asked` names (`SUSPECT_ADAPTER`): its place in `listed`, the
/// hardware card of that very name, or the first whose name holds it (any
/// case). `None` when it names none, or a software adapter.
fn asked_card(listed: &[Listed], asked: &str) -> Option<usize> {
    let asked = asked.trim();
    if asked.is_empty() {
        return None;
    }
    if let Ok(at) = asked.parse::<usize>() {
        return listed.get(at).filter(|card| !card.software).map(|_| at);
    }
    let asked = asked.to_lowercase();
    let find = |fits: &dyn Fn(&str) -> bool| {
        listed.iter().position(|card| !card.software && fits(card.name.trim().to_lowercase().as_str()))
    };
    // The whole name first: "RTX 3060" is also the start of "RTX 3060 Ti".
    find(&|name| name == asked).or_else(|| find(&|name| name.contains(&asked)))
}

fn listed() -> Vec<Listed> {
    // SAFETY: plain factory and adapter queries.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return Vec::new() };
        (0..)
            .map_while(|at| factory.EnumAdapters1(at).ok())
            .map_while(|adapter| adapter.GetDesc1().ok())
            .map(|desc| Listed::of(&desc))
            .collect()
    }
}

/// `SUSPECT_ADAPTER`, with DXGI's cards and which of them it names.
struct Asked {
    text: String,
    listed: Vec<Listed>,
    at: Option<usize>,
}

/// Read once, on first use; `None` when nothing is asked, with no call to DXGI.
fn asked() -> Option<&'static Asked> {
    static ASKED: OnceLock<Option<Asked>> = OnceLock::new();
    ASKED
        .get_or_init(|| {
            let text = std::env::var("SUSPECT_ADAPTER").ok().filter(|text| !text.trim().is_empty())?;
            let listed = listed();
            let at = asked_card(&listed, &text);
            Some(Asked { text, listed, at })
        })
        .as_ref()
}

/// The card asked for.
pub(crate) fn asked_luid() -> Option<LUID> {
    asked().and_then(|asked| asked.at.map(|at| asked.listed[at].luid))
}

/// Whether a choice between the cards may take this one: any, unless one is
/// asked for.
pub(crate) fn passes(desc: &DXGI_ADAPTER_DESC1) -> bool {
    asked_luid().is_none_or(|luid| luid == desc.AdapterLuid)
}

fn say_once() {
    static SAID: Once = Once::new();
    let Some(asked) = asked() else { return };
    SAID.call_once(|| {
        for (at, card) in asked.listed.iter().enumerate() {
            tracing::info!(at, name = %card.name, software = card.software, "host adapters: listed");
        }
        match asked.at {
            Some(at) => {
                tracing::info!(asked = %asked.text, name = %asked.listed[at].name, "host adapter: tried first (SUSPECT_ADAPTER)");
            }
            None => tracing::warn!(
                asked = %asked.text,
                "host adapter: SUSPECT_ADAPTER names no hardware card listed; picked as without it"
            ),
        }
    });
}

/// DXGI's cards in its high-performance order, the one asked for ahead of them.
pub(crate) fn by_performance<A: Interface>(factory: &IDXGIFactory6) -> impl Iterator<Item = A> {
    say_once();
    order(factory, asked_luid())
}

fn order<A: Interface>(factory: &IDXGIFactory6, asked: Option<LUID>) -> impl Iterator<Item = A> {
    // SAFETY: plain factory and adapter queries.
    let first = asked.and_then(|luid| unsafe { factory.EnumAdapterByLuid::<A>(luid) }.ok());
    let asked = asked.filter(|_| first.is_some());
    let luid_of = |adapter: &A| {
        let adapter = adapter.cast::<IDXGIAdapter>().ok()?;
        // SAFETY: a live adapter.
        unsafe { adapter.GetDesc() }.ok().map(|desc| desc.AdapterLuid)
    };
    let all = (0..).map_while(|at| {
        // SAFETY: as above.
        unsafe { factory.EnumAdapterByGpuPreference::<A>(at, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE) }.ok()
    });
    first.into_iter().chain(all.filter(move |adapter| asked.is_none() || luid_of(adapter) != asked))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, luid: u32, software: bool) -> Listed {
        Listed { name: name.to_owned(), luid: LUID { LowPart: luid, HighPart: 0 }, software }
    }

    fn hybrid() -> Vec<Listed> {
        vec![
            card("AMD Radeon(TM) 780M", 1, false),
            card("NVIDIA GeForce RTX 4070 Ti", 2, false),
            card("Microsoft Basic Render Driver", 3, true),
        ]
    }

    #[test]
    fn a_card_is_asked_for_by_index_or_name() {
        let listed = hybrid();
        assert_eq!(asked_card(&listed, "0"), Some(0));
        assert_eq!(asked_card(&listed, " 1 "), Some(1));
        assert_eq!(asked_card(&listed, "rtx"), Some(1));
        assert_eq!(asked_card(&listed, "NVIDIA GeForce RTX 4070 Ti"), Some(1));
        assert_eq!(asked_card(&listed, "Radeon"), Some(0));
        assert_eq!(asked_card(&listed, "7"), None);
        assert_eq!(asked_card(&listed, "Arc"), None);
        assert_eq!(asked_card(&listed, "  "), None);
    }

    /// The launcher sends the whole name of the card it shows.
    #[test]
    fn a_whole_name_is_not_taken_for_the_start_of_another() {
        let listed = [card("NVIDIA GeForce RTX 3060 Ti", 1, false), card("NVIDIA GeForce RTX 3060 ", 2, false)];
        assert_eq!(asked_card(&listed, "nvidia geforce rtx 3060"), Some(1));
        assert_eq!(asked_card(&listed, "NVIDIA GeForce RTX 3060 Ti"), Some(0));
        assert_eq!(asked_card(&listed, "RTX 3060"), Some(0), "a part of a name: the first that has it");
    }

    #[test]
    fn a_software_adapter_is_never_picked() {
        assert_eq!(asked_card(&hybrid(), "2"), None);
        assert_eq!(asked_card(&hybrid(), "basic render"), None);
    }

    fn luids(factory: &IDXGIFactory6, asked: Option<LUID>) -> Vec<LUID> {
        order::<IDXGIAdapter1>(factory, asked)
            .map(|adapter| unsafe { adapter.GetDesc1() }.unwrap().AdapterLuid)
            .collect()
    }

    /// On this PC's own cards: DXGI's order as it is with nothing asked, and
    /// the card asked for ahead of the others, once.
    #[test]
    fn the_card_asked_for_goes_ahead_of_dxgis_order() {
        let Ok(factory) = (unsafe { CreateDXGIFactory2::<IDXGIFactory6>(DXGI_CREATE_FACTORY_FLAGS(0)) }) else { return };
        let dxgi: Vec<LUID> = (0..)
            .map_while(|at| unsafe {
                factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(at, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).ok()
            })
            .map(|adapter| unsafe { adapter.GetDesc1() }.unwrap().AdapterLuid)
            .collect();
        assert_eq!(luids(&factory, None), dxgi);
        for &asked in &dxgi {
            let expected: Vec<LUID> =
                std::iter::once(asked).chain(dxgi.iter().copied().filter(|&luid| luid != asked)).collect();
            assert_eq!(luids(&factory, Some(asked)), expected);
        }
        let gone = LUID { LowPart: u32::MAX, HighPart: i32::MAX };
        assert_eq!(luids(&factory, Some(gone)), dxgi, "a card that went away changes nothing");
    }

    /// The three places that look for a card agree on the one asked for, and
    /// so do the probes before there is a device: each card of this PC, asked
    /// for by its index, in a process of its own (the variable is read once).
    #[test]
    fn the_device_streamline_and_the_probes_agree_on_the_card_asked_for() {
        const CHILD: &str = "SUSPECT_TEST_ADAPTER_CHILD";
        const NAME: &str = "adapter::tests::the_device_streamline_and_the_probes_agree_on_the_card_asked_for";
        if std::env::var_os(CHILD).is_some() {
            let asked = asked_luid().expect("a hardware card was asked for");
            assert_eq!(crate::slfg::streamline_adapter().map(|adapter| adapter.luid), Some(asked));
            let factory: IDXGIFactory6 = unsafe { CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)) }.unwrap();
            let first = by_performance::<IDXGIAdapter3>(&factory).next().expect("a card");
            let desc = unsafe { first.GetDesc1() }.unwrap();
            assert_eq!(desc.AdapterLuid, asked);
            assert!(passes(&desc));
            assert_eq!(crate::sysprobe::adapter_info().map(|(vendor, _)| vendor), Some(desc.VendorId));
            if let Some((name, vendor, _)) = crate::host::probe_primary_gpu() {
                assert_eq!((name.as_str(), vendor), (Listed::of(&desc).name.trim(), desc.VendorId));
            }
            return;
        }
        for (at, _) in listed().iter().enumerate().filter(|(_, card)| !card.software) {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", NAME, "--test-threads=1"])
                .env(CHILD, "1")
                .env("SUSPECT_ADAPTER", at.to_string())
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&child.stdout);
            assert!(child.status.success() && stdout.contains("1 passed"), "{at}: {stdout}{}", String::from_utf8_lossy(&child.stderr));
        }
    }
}
