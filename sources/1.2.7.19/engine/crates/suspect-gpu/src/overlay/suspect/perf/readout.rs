//! What the monitor shows, gathered on its own thread from the engine's one
//! source of figures (`crate::metrics`, `crate::sensors`, `crate::cpuload`,
//! the memory accounts). What is not there is `None` and is shown as such.

use std::time::Instant;

use super::super::scene::Rgb;
use super::super::theme;
use super::Mode;
use super::alerts::{Alerts, Causes, Kind};
use crate::hostmem::{Place, Pool};
use crate::metrics::{self, Limit, Second, Stats};

/// The frames the graph shows.
pub(super) const GRAPH: usize = 240;
/// The seconds the memory's history shows.
pub(super) const HISTORY: usize = metrics::MOMENTS;

/// What reaches the screen beside the title's own frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) enum Presented {
    /// Nothing is generated.
    #[default]
    Off,
    /// Frame generation runs: the title's frames and what reached the screen,
    /// counted over the same second ([`metrics::generation`]); the generated
    /// ones are `None` where the generator does not say how many it shows.
    On(metrics::Generation),
    /// It runs, and no second is counted yet.
    Waiting,
}

/// The driver's own times of the last second's frames (Reflex's latency
/// reports, [`crate::drivertimes`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) enum Driver {
    /// Not asked (the compact view does not show them).
    #[default]
    Unasked,
    Times(crate::drivertimes::DriverTimes),
    /// None: the catalog key of why (`monitor.driver_times_*`).
    Missing(&'static str),
}

/// What generates the frames and how many it shows to each of the title's, in
/// short ("DLSS-G 2x", "FSR FG 2x"), while frames are generated: the compact
/// view names it so that generated frames never pass for the title's own.
fn generator((name, shown): (&'static str, u32)) -> String {
    let name = match name {
        "DLSS" => "DLSS-G",
        "FSR" => "FSR FG",
        "XeSS" => "XeSS FG",
        other => other,
    };
    format!("{name} {shown}x")
}

/// A pool's name and its colour in the memory bar.
fn look_of(pool: Pool) -> (&'static str, Rgb) {
    let (key, colour) = match pool {
        Pool::Streamed => ("pool.streamed", theme::POOL_STREAMED),
        Pool::Textures => ("pool.textures", theme::POOL_TEXTURES),
        Pool::Copies => ("pool.copies", theme::POOL_COPIES),
        Pool::FedHeap => ("pool.fed_heap", theme::POOL_FED_HEAP),
        Pool::Geometry => ("pool.geometry", theme::POOL_GEOMETRY),
        Pool::RayTracing => ("pool.ray_tracing", theme::POOL_RAY_TRACING),
        Pool::Bind => ("pool.bind", theme::POOL_BIND),
        Pool::FrameGen => ("pool.frame_gen", theme::POOL_FRAME_GEN),
        Pool::Sharpen => ("pool.sharpen", theme::POOL_SHARPEN),
        Pool::Upload => ("pool.upload", theme::POOL_UPLOAD),
        Pool::ReadBack => ("pool.read_back", theme::POOL_READ_BACK),
        Pool::Diagnostics => ("pool.diagnostics", theme::POOL_DIAGNOSTICS),
        Pool::AliasPool => ("pool.alias_pool", theme::POOL_ALIAS),
    };
    (super::tr(key, pool.name()), colour)
}

fn part(pool: Pool, bytes: u64) -> PoolPart {
    let (name, colour) = look_of(pool);
    (name, bytes, colour)
}

/// A pool's name, bytes and colour.
pub(super) type PoolPart = (&'static str, u64, Rgb);

/// A pool with less than this on the card has no entry of its own.
const ROW_LEAST: u64 = 64 << 20;
/// Entries of the pool legend (two to a line).
const MOST_POOLS: usize = 8;

/// The pools of `used` bytes: the named ones of [`ROW_LEAST`] or more (with
/// the heaps' free space), what no pool names, and the rest as one.
fn pool_parts(mut parts: Vec<PoolPart>, used: u64) -> Vec<PoolPart> {
    let named: u64 = parts.iter().map(|p| p.1).sum();
    let unnamed = used.saturating_sub(named);
    if unnamed > 0 {
        parts.push((super::tr("perf.unnamed", "other"), unnamed, theme::POOL_OTHER));
    }
    parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
    let mut small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
    parts.retain(|p| p.1 >= ROW_LEAST);
    if parts.len() >= MOST_POOLS {
        small += parts.split_off(MOST_POOLS - 1).iter().map(|p| p.1).sum::<u64>();
    }
    if small > 0 {
        parts.push((super::tr("perf.smaller", "smaller ones"), small, theme::POOL_SMALLER));
    }
    parts
}

fn pools(used: u64) -> Vec<PoolPart> {
    let a = crate::hostmem::now();
    let mut parts: Vec<PoolPart> = a.largest(Place::Card).into_iter().map(|(p, bytes)| part(p, bytes)).collect();
    if a.free[Place::Card as usize] > 0 {
        parts.push((super::tr("perf.free", "free in heaps"), a.free[Place::Card as usize], theme::POOL_FREE));
    }
    pool_parts(parts, used)
}

/// What the developer's view adds.
#[derive(Debug, Clone, Default)]
pub(super) struct Inside {
    pub(super) pools: Vec<PoolPart>,
    /// What the layer aims to stay under.
    pub(super) target: Option<u64>,
    /// The title's streaming pool: used and its budget.
    pub(super) streaming: Option<(u64, u64)>,
    /// How far the far textures are thinned (0: as the title chooses).
    pub(super) thinned: u32,
    /// The memory zone's name, and whether its steps are taken.
    pub(super) zone: (&'static str, bool),
    /// Pipelines ready, being made, and queued behind those.
    pub(super) pipelines: [u64; 3],
    /// Made since play began, and those a title thread waited for.
    pub(super) in_play: Option<(u64, u64)>,
    /// Label, value and colour (Reflex 2 Frame Warp).
    pub(super) warp: Vec<(&'static str, String, Rgb)>,
}

fn zone_name(zone: crate::vramzones::Zone) -> &'static str {
    use crate::vramzones::Zone;
    let key = match zone {
        Zone::Normal => "vram.normal",
        Zone::Watch => "vram.watch",
        Zone::Reduce => "vram.reduce",
        Zone::Recycle => "vram.recycle",
        Zone::Critical => "vram.critical",
        Zone::Blind => "vram.blind",
    };
    super::tr(key, zone.name())
}

/// Everything one drawing of the monitor shows.
#[derive(Debug, Clone, Default)]
pub(super) struct Readout {
    pub(super) mode: Mode,
    /// The groups the player leaves on ([`super::SHOW_GPU`] and the rest).
    pub(super) show: u32,
    /// The title's rate and frame time over the last second.
    pub(super) rate: Option<(f32, f32)>,
    pub(super) presented: Presented,
    /// What generates the frames and the count it was asked for ("DLSS-G
    /// 2x"), while frames are generated.
    pub(super) generator: Option<String>,
    /// The last minute's frames of play ([`metrics::Play`]).
    pub(super) stats: Option<Stats>,
    /// The seconds the last minute's frames cover, all of them, and those of
    /// them not of play (loads, menus, the two seconds after).
    pub(super) minute_s: f64,
    pub(super) left_out_s: f64,
    /// The last frames' times, milliseconds, oldest first.
    pub(super) graph: Vec<f32>,
    pub(super) second: Option<Second>,
    pub(super) cpu: Option<crate::cpuload::CpuPercentages>,
    pub(super) driver: Driver,
    pub(super) limit: Option<(Limit, bool)>,
    pub(super) ram: u64,
    /// The card's own memory this process uses, and what Windows lets it use.
    pub(super) vram: Option<(u64, u64)>,
    /// The PC's memory the card works in: used and its budget.
    pub(super) shared: Option<(u64, u64)>,
    /// The share of the budget used, a second each, oldest first; `None` for
    /// a second without a figure.
    pub(super) history: Vec<Option<f32>>,
    pub(super) sensors: Option<crate::sensors::Reading>,
    /// Render width and height, then output width and height.
    pub(super) sizes: Option<[u32; 4]>,
    /// The card is NVIDIA's: only theirs answer for the sensors.
    pub(super) nvidia: bool,
    /// The technologies and how they stand: what runs, not what was chosen.
    pub(super) techs: Vec<(crate::running::Which, crate::running::State)>,
    /// The title's own options in force, in words.
    pub(super) modes: Vec<String>,
    pub(super) inside: Option<Inside>,
    pub(super) alerts: Vec<Kind>,
}

/// What the monitor's thread keeps between two readings.
#[derive(Default)]
pub(super) struct Keeper {
    minute: Vec<f32>,
    /// Those of `minute` of play.
    play: Vec<f32>,
    alerts: Alerts,
    /// The process's memory and when it was asked for: the system may walk the
    /// whole working set to say it, so once a second.
    ram: Option<(Instant, u64)>,
}

impl Keeper {
    /// A reading for `mode`: what it does not show is not asked for.
    pub(super) fn read(&mut self, mode: Mode) -> Readout {
        let now = Instant::now();
        metrics::copy_minute(&mut self.minute, &mut self.play);
        // Counted only while frames are generated: with none, the title's
        // rate above is all there is.
        let generating = crate::dlssfg::generating();
        let presented = match generating {
            None => Presented::Off,
            Some(_) => metrics::generation().map_or(Presented::Waiting, Presented::On),
        };
        let ms = |times: &[f32]| times.iter().map(|&t| f64::from(t)).sum::<f64>() / 1000.0;
        let minute_s = ms(&self.minute);
        let second = metrics::last_second();
        let rate = metrics::last_rate(&self.minute);
        let cpu = crate::cpuload::percent();
        let vram = metrics::vram();
        let waiting = crate::pipeline::making();
        let sensors = (mode >= Mode::Advanced).then(crate::sensors::latest).flatten();
        let ram = match self.ram {
            Some((at, ram)) if now.duration_since(at).as_secs() < 1 => ram,
            _ => self.ram.insert((now, crate::host::private_resident())).1,
        };
        let mut r = Readout {
            mode,
            show: super::shown(),
            rate,
            presented,
            generator: generating.map(generator),
            stats: Stats::of(&self.play),
            minute_s,
            left_out_s: (minute_s - ms(&self.play)).max(0.0),
            second,
            cpu,
            ram,
            vram,
            sensors,
            alerts: if alerts_enabled() { self.alerts.step(
                Causes {
                    vram,
                    playing: second.is_some(),
                    heat: sensors.is_some_and(|s| s.held.heat),
                    // Another of the layer's may answer in its place: then the list of what runs says it.
                    no_upscaler: crate::dlss::asked_and_missing()
                        .filter(|_| crate::dlss::answering() == crate::dlss::OWN),
                    waiting,
                },
                now,
            ) } else { Vec::new() },
            ..Readout::default()
        };
        if mode < Mode::Advanced {
            return r;
        }
        r.graph = self.minute[self.minute.len().saturating_sub(GRAPH)..].to_vec();
        r.driver = match crate::drivertimes::last() {
            Some(times) => Driver::Times(times),
            None => crate::drivertimes::why_none().map_or(Driver::Unasked, Driver::Missing),
        };
        // By the load the panel shows for the card.
        let load = match r.driver {
            Driver::Times(t) => Some(t.card_load * 100.0),
            Driver::Unasked | Driver::Missing(_) => second.and_then(|s| s.busy_pct),
        };
        r.limit = rate.map(|(fps, _)| metrics::limit(load, cpu.and_then(|c| c.2), f64::from(fps), crate::frame::limit_fps()));
        r.history = metrics::moments().iter().map(|m| m.vram.map(|(used, budget)| used as f32 / budget.max(1) as f32)).collect();
        r.sizes = crate::dlss::dispatched_sizes();
        r.nvidia = crate::hardware::nvidia();
        if r.show & super::SHOW_MODES != 0 {
            r.techs = crate::running::list();
            r.modes = super::MODES.get().map(|modes| modes()).unwrap_or_default();
        }
        if mode == Mode::Developer {
            let [made, loaded, making, waiting] = crate::pipeline::host_counts();
            let (zone, acts) = metrics::zone_of(vram);
            r.shared = crate::host::host_if_initialized().and_then(|h| h.video_memory_groups()).map(|g| (g[1][1], g[1][0]));
            r.inside = Some(Inside {
                pools: vram.map(|(used, _)| pools(used)).unwrap_or_default(),
                // (As `metrics::vram`: the system is asked while another thread holds the last look.)
                target: crate::cardmem::figures_readonly(false).or_else(|| crate::cardmem::figures_readonly(true)).map(|f| f.target()),
                streaming: crate::pager::vram_snapshot().stream,
                thinned: crate::cardmem::pressure_level(),
                zone: (zone_name(zone), acts),
                pipelines: [made + loaded, making, waiting.saturating_sub(making)],
                in_play: crate::pipeline::make::made_in_play(),
                warp: crate::framewarp::overlay_stats().map(warp_rows).unwrap_or_default(),
            });
        }
        r
    }
}

/// The Reflex 2 Frame Warp lines.
fn warp_rows(fw: crate::framewarp::OverlayStats) -> Vec<(&'static str, String, Rgb)> {
    use super::tr;
    let label = tr("perf.frame_warp", "Reflex 2 Frame Warp");
    if !fw.active {
        return vec![(label, tr("perf.warp_ready", "ready").to_owned(), theme::DIM)];
    }
    vec![
        (label, tr("perf.warp_on", "on").to_owned(), theme::ACCENT),
        (tr("perf.input_age", "Input age"), format!("{:.1} ms", fw.age_ms), theme::WHITE),
        (tr("perf.warp_turned", "Picture turned by"), format!("{:.1}\u{00B0}", fw.degrees), theme::WHITE),
    ]
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::framewarp::OverlayStats;

    /// Made-up figures of a hard moment on an 8 GB card, for the drawings.
    pub(in crate::overlay::suspect::perf) fn simulated(mode: Mode) -> Readout {
        let graph: Vec<f32> = (0..GRAPH)
            .map(|i| if i % 83 == 60 { 61.0 } else { 23.0 + (i * 13 % 17) as f32 * 0.35 + (i as f32 / 22.0).sin() * 2.5 })
            .collect();
        let mut minute: Vec<f32> = graph.iter().copied().cycle().take(2400).collect();
        // A hitch, and a freeze of 1.4 s while driving (between frames of the
        // world, so of play).
        minute.extend([104.0, 25.0, 1400.0, 25.0]);
        let gb = |v: f64| (v * f64::from(1u32 << 30)) as u64;
        let stats = Stats::of(&minute);
        let spread = |p50: f64, p95: f64| crate::drivertimes::Spread { p50_us: (p50 * 1e3) as u64, p95_us: (p95 * 1e3) as u64 };
        Readout {
            mode,
            show: super::super::SHOW_ALL,
            rate: Some((41.3, 24.2)),
            presented: Presented::On(metrics::Generation {
                seconds: 1.0,
                real_fps: 41.0,
                shown_fps: Some(81.0),
                generated_fps: Some(40.0),
                multiplier: Some(81.0 / 41.0),
            }),
            generator: Some("DLSS-G 2x".to_owned()),
            minute_s: stats.as_ref().map_or(0.0, |s| s.seconds) + 6.4,
            left_out_s: 6.4,
            stats,
            graph,
            second: Some(Second { fps: 41.3, ms: 24.2, prepare_ms: 9.8, wait_ms: 6.1, busy_pct: Some(93.0), copied_mb: 12.0, draws: 6120.0 }),
            cpu: Some((41.0, 55.0, Some(88.0))),
            driver: Driver::Times(crate::drivertimes::DriverTimes {
                frames: 41,
                card: spread(21.8, 24.9),
                card_interval: spread(24.2, 27.0),
                card_load: 0.93,
                simulation: Some(spread(6.2, 8.1)),
                submit: Some(spread(9.4, 11.0)),
                present: Some(spread(0.4, 0.9)),
                driver: Some(spread(0.3, 0.6)),
                os_queue: Some(spread(0.8, 2.1)),
                latency: Some(spread(38.0, 44.0)),
            }),
            limit: Some((Limit::Card, false)),
            ram: gb(9.2),
            vram: Some((gb(6.62), gb(7.03))),
            shared: Some((gb(0.4), gb(7.9))),
            history: (0..HISTORY).map(|i| (i != 40).then_some(0.72 + i as f32 * 0.0018)).collect(),
            sensors: Some(crate::sensors::Reading {
                at: Instant::now(),
                temperature_c: Some(71),
                power_w: Some(204.0),
                power_limit_w: Some(220.0),
                core_mhz: Some(1890),
                memory_mhz: Some(7001),
                busy_pct: Some(97),
                held: crate::sensors::Held { heat: false, power: true },
            }),
            sizes: Some([1114, 626, 1920, 1080]),
            nvidia: true,
            techs: {
                use crate::running::{State, Which};
                let on = |words: &str| State::On(words.to_owned());
                vec![
                    (Which::Upscaler, on("DLSS Balanced  \u{00B7}  preset K")),
                    (Which::RayReconstruction, State::Held(suspect_core::i18n::own::text("running.why.rr_waiting").to_owned())),
                    (Which::FrameGeneration, on("DLSS  \u{00B7}  2x")),
                    (Which::Reflex, on("On")),
                    (Which::FrameWarp, State::Off),
                    (Which::NeuralRendering, State::Off),
                    (Which::Sharpening, on("RCAS  \u{00B7}  0.3")),
                    (Which::Hdr, State::Off),
                    (Which::HostRayTracing, on("Hardware")),
                ]
            },
            modes: ["Ray tracing preset: Full", "Textures: Game's own", "Sound: 6 channels (5.1)"].map(str::to_owned).to_vec(),
            inside: (mode == Mode::Developer).then(|| Inside {
                pools: pool_parts(
                    [Pool::Streamed, Pool::Textures, Pool::Geometry, Pool::RayTracing, Pool::Copies, Pool::FrameGen]
                        .into_iter()
                        .enumerate()
                        .map(|(i, p)| part(p, gb(2.9) >> i.min(4)))
                        .collect(),
                    gb(6.62),
                ),
                target: Some(gb(6.18)),
                streaming: Some((gb(1.9), gb(2.4))),
                thinned: 1,
                zone: (zone_name(crate::vramzones::Zone::Recycle), true),
                pipelines: [4821, 3, 41],
                in_play: Some((62, 4)),
                warp: warp_rows(OverlayStats { active: true, age_ms: 21.6, degrees: 1.4 }),
            }),
            alerts: vec![Kind::Budget(94), Kind::Shaders(41)],
        }
    }

    #[test]
    fn pool_parts_keep_the_large_ones_and_add_up_the_rest() {
        let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
        let mut parts: Vec<PoolPart> = names.iter().map(|&n| (n, 1u64 << 30, theme::ACCENT)).collect();
        parts.push(("tiny", 1 << 20, theme::ACCENT));
        let used = (10u64 << 30) + (1 << 20);
        let out = pool_parts(parts, used);
        assert_eq!(out.len(), MOST_POOLS);
        assert_eq!(out.iter().map(|p| p.1).sum::<u64>(), used);
    }

    #[test]
    fn frame_warp_gives_figures_only_for_a_picture_it_turned() {
        let stats = |active| OverlayStats { active, age_ms: 21.6, degrees: 1.4 };
        assert_eq!(warp_rows(stats(false)).iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["ready"]);
        assert_eq!(warp_rows(stats(true)).iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["on", "21.6 ms", "1.4\u{00B0}"]);
    }

    #[test]
    fn every_generator_has_its_name_and_multiplier() {
        let named = [("DLSS", 4), ("FSR", 2), ("XeSS", 2), ("MVFG", 3), ("DittoSR", 2)].map(generator);
        assert_eq!(named, ["DLSS-G 4x", "FSR FG 2x", "XeSS FG 2x", "MVFG 3x", "DittoSR 2x"]);
    }

    #[test]
    fn every_pool_has_a_name_and_a_colour_of_its_own() {
        let mut seen = Vec::new();
        for pool in crate::hostmem::POOLS {
            let (name, colour) = look_of(pool);
            assert!(!name.is_empty() && !name.contains('.'), "{pool:?}: {name}");
            assert!(!seen.contains(&(name, colour)) && !seen.iter().any(|s: &(&str, Rgb)| s.1 == colour), "{pool:?}");
            seen.push((name, colour));
        }
    }

    /// The line under the card's load goes by that load: the driver's times,
    /// or its own count where Reflex gives none.
    #[test]
    fn what_holds_the_rate_back_is_told_by_the_load_shown() {
        if crate::overlay::ingame::tests::run_in_child_of(
            "overlay::suspect::perf::readout::tests",
            "what_holds_the_rate_back_is_told_by_the_load_shown",
        ) {
            return;
        }
        metrics::want(metrics::MONITOR, true);
        crate::sensors::want(metrics::MONITOR, true);
        for _ in 0..61 {
            metrics::frame(20_000, 3000);
        }
        // Nothing watches the fences, as it is unless a switch asks for it.
        let limit = || {
            metrics::second(Second { fps: 50.0, ms: 20.0, ..Second::default() });
            Keeper::default().read(Mode::Advanced).limit
        };
        assert_eq!(limit(), Some((Limit::Unclear, false)), "no load known");
        crate::sensors::read_for_test(Some(97));
        assert_eq!(limit(), Some((Limit::Card, true)));
        // The driver's times come first: here the card is half idle.
        crate::drivertimes::want(true);
        let times = |active: u32| {
            // SAFETY: plain integers and arrays, valid when all zero.
            let mut r: crate::reflex::FrameReport = unsafe { std::mem::zeroed() };
            (r.frame, r.gpu_start, r.gpu_end) = (u64::from(active), 1000, 21_000);
            (r.gpu_active_us, r.gpu_frame_us) = (active, 20_000);
            crate::drivertimes::reported(Some(&[r]));
        };
        times(10_000);
        assert!(!matches!(limit(), None | Some((Limit::Card, _))));
        times(19_800);
        assert_eq!(limit(), Some((Limit::Card, true)));
    }

    /// With no game there is nothing to show, and nothing is made up.
    #[test]
    fn should_read_nothing_where_there_is_nothing() {
        // The figures are the process's: another test may be feeding them.
        if crate::overlay::ingame::tests::run_in_child_of(
            "overlay::suspect::perf::readout::tests",
            "should_read_nothing_where_there_is_nothing",
        ) {
            return;
        }
        let r = Keeper::default().read(Mode::Developer);
        assert!(r.rate.is_none() && r.stats.is_none() && r.second.is_none() && r.generator.is_none());
        assert_eq!((r.presented, r.minute_s, r.left_out_s), (Presented::Off, 0.0, 0.0));
        assert!(!matches!(r.driver, Driver::Times(_)), "no driver times without a game");
        assert!(r.alerts.is_empty() && r.graph.is_empty());
    }

    /// The strip shows the memory too, and so does every other size.
    #[test]
    fn the_memory_in_use_is_read_in_every_size() {
        let mut keeper = Keeper::default();
        for mode in [Mode::Compact, Mode::Advanced, Mode::Developer] {
            assert!(keeper.read(mode).ram > 1 << 20, "{mode:?}");
        }
    }
}

fn alerts_enabled() -> bool {
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(||
        std::env::var("VI_PERF_ALERTS").as_deref() != Ok("off"));
    *ENABLED
}
