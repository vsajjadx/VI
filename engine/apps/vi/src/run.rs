// Prior modification notice in COPYING-NOTICES.txt.
use std::path::Path;

use anyhow::{Context, Result};

use crate::{Console, Unimplemented};

pub fn run(
    exe: &Path,
    unimplemented: Unimplemented,
    strict: bool,
    execute: bool,
    console: Console,
    stream_budget: Option<u64>,
    card_budget: Option<u64>,
    title_args: &[String],
) -> Result<()> {
    use std::sync::Arc;
    use vi_hle::{HleResolver, HostPolicy};
    use vi_loader::{BindReport, UnimplementedPolicy, WithTitleDlls};

    // A title that relaunched itself: the old process must be gone first.
    vi_hle::modules::lifecycle::wait_for_previous();
    let cfg = vi_core::Config::load()?;
    let original = std::fs::read(exe).with_context(|| format!("reading {}", exe.display()))?;
    let prepared = vi_loader::prepare(&original)?;
    let actual_hash = prepared.original_hash.to_hex();
    let hash = vi_game::layout_hash(actual_hash.as_str());
    let local_layout = hash != actual_hash.as_str();
    match vi_game::identify(actual_hash.as_str()) {
        Some(build) => println!("build          {} ({actual_hash})", build.label),
        None => println!("build          unknown ({actual_hash})"),
    }
    if local_layout {
        tracing::info!(actual = %actual_hash, layout = hash, "VI: 135/135 audited local layout signatures; Vi compatibility");
    }

    let images = cfg.cache_subdir("images")?;
    vi_hle::modules::d3d12x::use_shader_cache(cfg.cache_subdir("shaders")?);
    // Our replacement shaders, before the title starts.
    vi_hle::modules::d3d12x::shader_replace::open().map_err(anyhow::Error::msg)?;
    // DirectStorage's decoded results, beside the translations.
    vi_hle::modules::dstorage::use_cache(cfg.cache_subdir("dstorage")?);
    let image = vi_loader::load(&prepared, &images)?;
    // The title's watchdog is fed while a draw or dispatch waits for its
    // pipeline (`vi_gpu::pipeline`, "wait for every pipeline").
    if let Some(heartbeat) = vi_loader::watchdog_heartbeat(image.base(), &prepared.original_hash) {
        vi_hle::modules::d3d12x::feed_watchdog_at(heartbeat);
        // And from a stall watcher while a wait of ours is open
        // (`VI_FEED_ON_STALL=report|1`; unset: nothing).
        vi_hle::stallfeed::our_waits_from(vi_hle::stallfeed::layer_waits);
        vi_hle::stallfeed::start(heartbeat);
    }
    quiet_title_watchdog(image.base(), &prepared.original_hash);
    // The program is mapped from the copy `load` wrote: the file's bytes
    // and their patched copy are not read again, and were held for the
    // whole run (two blocks of 114.7 MB each for the title, in
    // physical memory: one run's memory map).
    drop(prepared);
    drop(original);
    vi_hle::runtime::set_main_image(image.base());
    vi_hle::runtime::set_image_path(image.base(), exe);
    println!(
        "mapped at      {:#x} (preferred {:#x})",
        image.base(),
        image.info().image_base
    );
    let resolver = HleResolver::new(if strict {
        HostPolicy::none()
    } else {
        HostPolicy::default()
    });
    let wanted = |dll: &str| title_dll(&resolver.host, dll);
    let title_dir = exe.parent().unwrap_or(Path::new("."));
    // A missing manifest leaves id 0 and no storage quota.
    let manifest =
        std::fs::read_to_string(title_dir.join("MicrosoftGame.config")).unwrap_or_default();
    let title = vi_hle::runtime::Title::from_manifest(&manifest);
    let storage = cfg.data_subdir(&format!("{:08X}/storage", title.id))?;
    println!(
        "title          {:08X}, storage {} ({} MB)",
        title.id,
        storage.display(),
        title.storage_bytes >> 20
    );
    // The console's fixed drives: the package as `G:`, temporary files `T:`.
    vi_hle::modules::files::mount_at('G', title_dir);
    let temp = cfg.data_subdir(&format!("{:08X}/temp", title.id))?;
    vi_hle::modules::files::mount_at('T', &temp);
    vi_hle::runtime::set_title(vi_hle::runtime::Title { storage, ..title });
    vi_hle::console::set(match console {
        Console::SeriesX => vi_hle::console::Console::SeriesX,
        Console::SeriesS => vi_hle::console::Console::SeriesS,
    });
    println!("console        {}", vi_hle::console::current().name());
    vi_hle::cardmem::ask(card_budget.map(|mb| mb << 20));
    let dlls = vi_loader::load_title_dlls(image.info(), title_dir, &images, &wanted)?;
    for (name, dll) in &dlls {
        println!("title dll      {name} at {:#x}", dll.base());
        vi_hle::runtime::set_image_path(dll.base(), &title_dir.join(name));
    }

    let policy = match unimplemented {
        Unimplemented::Trap => UnimplementedPolicy::Trap,
        Unimplemented::Zero => UnimplementedPolicy::ReturnZero,
    };
    let with_dlls = WithTitleDlls {
        inner: &resolver,
        dlls: &dlls,
    };
    let show = |name: &str, report: BindReport| {
        println!(
            "bound          {name}: {} hle, {} host, {} title, {} missing",
            report.hle,
            report.host,
            report.title,
            report.missing.len()
        );
        for m in &report.missing {
            println!("  missing      {}!{}", m.dll, m.symbol);
        }
    };
    for (name, dll) in &dlls {
        show(name, dll.bind_imports(&with_dlls, policy)?);
    }
    let exe_name = exe.file_name().unwrap_or_default().to_string_lossy();
    show(&exe_name, image.bind_imports(&with_dlls, policy)?);
    if !execute {
        println!("not executing (pass --execute to start the title)");
        return Ok(());
    }
    // Which processors title threads run on, before anything starts one.
    vi_hle::modules::placement::start();
    // The settings file before the hooks that read it.
    vi_hle::settings::load(vi_hle::runtime::title().settings_file());
    // Vi: F10 > Misc > Intro video keeps the intro the launcher would skip. After the settings,
    // which set VI_INTRO; before any title code reads its arguments.
    let intro = std::env::var("VI_INTRO").is_ok_and(|v| v.trim() == "1");
    let title_args: Vec<String> =
        title_args.iter().filter(|a| !(intro && a.eq_ignore_ascii_case("-skipToIIS"))).cloned().collect();
    vi_hle::modules::kernel::set_title_args(exe, &title_args);
    vi_loader::report_crashes();
    // `VI_PATCH_CLZERO` / `VI_PATCH_WAITS`: console instructions replaced at their first fault.
    vi_loader::patches_start(image.base());
    vi_loader::log_crashes_to(temp.with_file_name("crashes.log"));
    // Panics in hook bodies caught and counted (`VI_HOOK_CATCH=report|1`).
    // The driving camera's auto-centre (VI_VEHICLE_AUTO_CENTER).
    // SAFETY: the mapped title image, and no title thread runs yet.
    unsafe { vi_hle::vehicle::install(&hash, image.base()) };
    vi_hle::hookguard::start();
    vi_loader::crash_lines_from(vi_hle::hookguard::crash_lines);
    vi_hle::modules::kernel::report_host_aborts();
    vi_hle::runtime::use_console_timers();
    // Every thread's stack when the title stops for good (the stall observer).
    vi_hle::modules::d3d12x::stacks_at_stall(vi_loader::dump_stacks);
    vi_loader::crash_lines_from(vi_hle::stallstacks::crash_lines);
    vi_hle::stallstacks::names_from(vi_hle::modules::waits::hook_names);
    vi_hle::stallstacks::title_image(&hash, image.base());
    #[cfg(feature = "diagnostics")]
    diagnostics();
    // Before any hook: it aims the title's instructions at moved arrays, and a detour's copy of some would not follow.
    crate::subrender::recording_threads(&hash, image.base());
    bvh_builder(&image, &hash)?;
    crate::hooks::constant_uploads(&hash, image.base());
    crate::hooks::capacities(&hash, image.base());
    crate::pieces::install(&hash, image.base()).map_err(anyhow::Error::msg)?;
    crate::hooks::stream_pager(&hash, image.base(), stream_budget.map(|mb| mb << 20)).map_err(anyhow::Error::msg)?;
    crate::mips::install(&hash, image.base()).map_err(anyhow::Error::msg)?;
    crate::hooks::streamed_final(&hash, image.base());
    vi_hle::mouselook::install_for(&hash, image.base());
    crate::hooks::render_phases(&hash, image.base());
    crate::hooks::render_phases_create(&hash, image.base());
    crate::hooks::reflex(&hash, image.base());
    crate::hooks::global_tables(&hash, image.base());
    crate::hooks::descriptor_tables(&hash, image.base());
    crate::hooks::wcheap_final(&hash, image.base());
    dlss(&hash, &image)?;
    crate::hooks::view_pool_free(&hash, image.base());
    crate::hooks::stream_band_choice(&hash, image.base());
    crate::hooks::settings(&hash, image.base());
    crate::hooks::first_person(&hash, image.base());
    // An output the title does not list (21:9, 32:9) made one of its display modes.
    if matches!(console, Console::SeriesX) {
        // The layout selector does not certify stock-only display data.
        crate::display_mode::install(actual_hash.as_str(), image.base(), vi_hle::settings::output_size());
    }
    if local_layout {
        anyhow::ensure!(
            vi_hle::settings::output_size() == Some((1920,1080)),
            "VI: the audited local Vi compatibility route currently supports explicit 1920x1080"
        );
    }
    back_buffer_pool_check(image.base(), local_layout, matches!(console, Console::SeriesS));
    keyboard_and_mouse(&hash, &image);
    crate::hooks::rain_height_range(&hash, image.base());
    crate::copyback::install(&hash, image.base()).map_err(anyhow::Error::msg)?;
    #[cfg(feature = "diagnostics")]
    crate::hooks::mip_counts(&hash, image.base());
    #[cfg(feature = "diagnostics")]
    crate::hooks::speech(&hash, image.base());
    crate::hooks::video_planes(&hash, image.base());
    crate::heap_events::heap_events(&hash, image.base());
    // `VI_GRAPH_NODES=report` (unset: nothing placed): which node or child
    // job a long task-graph join waited for. Report only. Also places
    // `VI_JOIN_WAKE=report|1|all` (unset: nothing placed), which shares
    // the join's entry hook (vi-hle joinwake.rs).
    // SAFETY: the image is mapped at its base and no title code runs yet.
    unsafe { vi_hle::graphnodes::install(&hash, image.base()) };
    // The range allocator's slot resize under its own lock
    // (`VI_RANGE_LOCK=report|1`; unset: nothing placed).
    // SAFETY: the image is mapped at its base and no title code runs yet.
    unsafe { vi_hle::rangelock::install(&hash, image.base()) };
    // The stuck weather (`VI_WEATHER_FIX=report|classic`; unset: nothing
    // placed). Known build only, eleven sites compared first, all or
    // nothing (sov87/vi-weather-fix).
    // SAFETY: the image is mapped at its base and no title code runs yet.
    // A layout alias does not authorize the season-changing stock hook.
    unsafe { crate::weather::install(actual_hash.as_str(), image.base()) };
    // No vignette when aiming or moving fast, no lens flare (VI_NO_AIM_VIGNETTE, VI_NO_LENS_FLARE).
    crate::effects::install(image.base(), image.info().size_of_image as usize);
    vi_hle::modules::gameinput::install_dualsense();
    // The moving benchmark (`VI_DRIVE_BENCH=1`; unset: nothing installed or started).
    // SAFETY: the image is mapped at its base and no title code runs yet.
    unsafe { vi_hle::benchfly::install(image.base()) };
    // Last of the hooks in the title's code, so that their byte checks see
    // what every other hook left: the record-set guard
    // (`VI_RECSET_GUARD=report|1`), then its tripwire
    // (`VI_RECSET_CHECK=1|full|poison`). Unset: nothing is changed. Only
    // for the build the hook tables know; every byte relied on is compared
    // first and nothing is placed on a difference.
    {
        let known = vi_game::hooks::hooks(&hash).is_some();
        let size = image.info().size_of_image as usize;
        // SAFETY: the image is mapped at its base, `size` bytes, and no
        // title code runs yet.
        unsafe {
            vi_hle::recguard::install(image.base(), size, known);
            vi_hle::recset::install(image.base(), size, known);
        }
        // `VI_BUCKET_CANARY=report` (unset: nothing): reads the title's
        // draw-bucket table once a frame; changes nothing.
        vi_hle::titlewatch::canary_install(image.base(), known);
    }
    let late = LateDlls {
        host: resolver.host.clone(),
        title_dir: title_dir.to_owned(),
        cache_dir: images,
        policy,
        mapped: std::sync::Mutex::new(dlls.clone()),
        lock: LoaderLock::default(),
    };
    vi_hle::runtime::set_title_dll_loader(Box::new(move |file| {
        late.load(file, show).map_err(|e| format!("{e:#}"))
    }));
    // VI: arm the process-local gate before the title creates any window.
    if std::env::var_os("VI_PRESTART").is_some_and(|v| v=="1") {
        let prepare_only=std::env::var_os("VI_PREPARE_ONLY").is_some_and(|v|v=="1");
        if !prepare_only {
            let ack=std::env::var_os("VI_START_ACK").map(std::path::PathBuf::from)
                .context("missing VI window handoff path")?;
            anyhow::ensure!(!ack.exists(),"stale VI window handoff path");
        }
        vi_hle::modules::d3d12x::arm_play_startup();
    }
    // SAFETY: imports are bound; from here on we run title code.
    let main = unsafe { Arc::new(image).spawn_main(dlls, vi_hle::modules::placement::title_thread)? };
    println!("VI_TITLE_STARTED");
    let code = main
        .join()
        .map_err(|_| anyhow::anyhow!("title main thread panicked"))??;
    println!("title exited with {code}");
    vi_hle::hookguard::exit_summary();
    Ok(())
}

/// `VI_KEYBOARD=1`: mouse look, and keyboard and mouse pictures in place of
/// the title's gamepad button prompts (both ported from Vi).
fn keyboard_and_mouse(hash: &str, image: &vi_loader::LoadedImage) {
    use vi_core::pad::{PadControl, fallback_key};
    use vi_game::prompts;
    // Vi: the keyboard bindings of bindings.ini (the newer path), else the older VI_KEYBOARD=1 one.
    let bound = vi_hle::modules::gameinput::mnk::prompt_keys();
    let playstation = prompts::hook::playstation_wanted();
    if bound.is_none() && !vi_hle::modules::mouselook::enabled() && !playstation {
        return;
    }
    // The one executable whose offsets these are.
    if !hash.eq_ignore_ascii_case("b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93") {
        println!("mouse          not this build of the title: no mouse look or key prompts");
        return;
    }
    // The keys of the stand-in pad, with the mouse's buttons first where they do the same.
    let keys = bound.clone().unwrap_or_else(|| {
        PadControl::ALL
            .iter()
            .map(|&control| {
                let key = match control {
                    PadControl::RightTrigger => 0x01,
                    PadControl::LeftTrigger => 0x02,
                    other => fallback_key(other),
                };
                (control, vec![key])
            })
            .collect()
    });
    prompts::use_bound_keys(keys);
    let offsets = prompts::HookOffsets {
        movie_address_builder: prompts::PointerOffset(0x62f_3388),
        string_assign: prompts::CodeOffset(0xeb_ba60),
    };
    // SAFETY: the executable's hash matched, imports are bound and no title thread runs yet.
    match unsafe { prompts::hook::install(image, offsets, if playstation { prompts::Style::PlayStation } else { prompts::Style::KeyCaps }) } {
        Ok(()) => println!("prompts        keyboard and mouse: hook placed"),
        Err(refused) => println!("prompts        gamepad pictures: {refused}"),
    }
    // (The older mouse look only where it was asked for; the bindings' own look is `vi_hle::mouselook`.)
    if bound.is_none() && vi_hle::modules::mouselook::enabled() {
        // SAFETY: as above.
        unsafe { vi_hle::modules::mouselook::install(image.base()) };
    }
}

/// The title's calls into the console's ray-tracing structure builder
/// (`XboxBvhBuilder.dll`) go to `vi_gpu::bvh`, which answers the prebuild with the host's
/// sizes and the build, rehydrate and copy calls with host structures alone (the prebuild with
/// the DLL's own when the host has no ray tracing), and the title's structure memory is the
/// layer's buffers (`crate::hooks::bvh_memory`). Only if all four imports are there and both
/// memory functions are detoured; else no import is touched (a detour placed runs the function
/// as it was), and nothing builds the title's structures.
fn bvh_builder(image: &vi_loader::LoadedImage, hash: &str) -> Result<()> {
    use vi_hle::bvh;
    const DLL: &str = "xboxbvhbuilder";
    const PREBUILD: &str = "?GetRaytracingAccelerationStructurePrebuildInfo@XboxBvhBuilder@@";
    let imports = [
        (PREBUILD, bvh::prebuild as *const () as usize),
        ("?BuildRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@", bvh::build as *const () as usize),
        ("?RehydrateRaytracingAccelerationStructureBatched2X@XboxBvhBuilder@@", bvh::rehydrate as *const () as usize),
        ("?CopyRaytracingAccelerationStructure@XboxBvhBuilder@@", bvh::copy as *const () as usize),
    ];
    // All four first: one missing, or bound to nothing (the prebuild's is called without host
    // ray tracing), leaves every slot as it was.
    let bound = |symbol: &str| image.bound_import(DLL, symbol).is_some_and(|(_, at)| at != 0);
    if let Some((missing, _)) = imports.iter().find(|(symbol, _)| !bound(symbol)) {
        tracing::warn!("hook: none for the ray-tracing structure builder: no bound import {missing}");
        return Ok(());
    }
    if !crate::hooks::bvh_memory(hash, image.base()) {
        tracing::warn!("hook: none for the ray-tracing structure builder: its structure memory's functions are not detoured");
        return Ok(());
    }
    let mut console_prebuild = 0;
    for (symbol, entry) in imports {
        let original = image.hook_import(DLL, symbol, entry)?;
        if symbol == PREBUILD {
            console_prebuild = original.unwrap_or(0);
        }
        tracing::debug!("hook: {symbol} (host ray tracing)");
    }
    bvh::now_hooked(console_prebuild);
    Ok(())
}

/// Unless `VI_UPSCALER=off`: the title's FidelityFX upscaler is answered
/// by DLSS or FSR (`vi_gpu::dlss`, `vi_gpu::fsr`): the four
/// FidelityFX imports go to the layer and the title's upscaler pick is
/// detoured to the FidelityFX path. Everything is checked first (the build's
/// hooks, the imports, NGX and AMD's runtime on the host device); each of
/// the two missing is said, and with neither the title is left as it is.
fn dlss(hash: &str, image: &vi_loader::LoadedImage) -> Result<()> {
    use vi_hle::dlss;
    if !dlss::wanted() {
        return Ok(());
    }
    let not_used = |why: &str| {
        println!("dlss           not used: {why}");
        dlss::not_used(why);
    };
    const DLL: &str = "amd_fidelityfx_loader_xbox";
    let Some(mode) = vi_game::hooks::hooks(hash).and_then(|h| h.upscaler_mode) else {
        not_used("no hooks for this build (the upscaler's pick)");
        return Ok(());
    };
    let imports = [
        ("ffxCreateContext", dlss::create_context as *const () as usize),
        ("ffxDestroyContext", dlss::destroy_context as *const () as usize),
        ("ffxDispatch", dlss::dispatch as *const () as usize),
        ("ffxQuery", dlss::query as *const () as usize),
    ];
    if let Some((missing, _)) = imports.iter().find(|(symbol, _)| image.bound_import(DLL, symbol).is_none()) {
        not_used(&format!("no import {missing}"));
        return Ok(());
    }
    // Each upscaler readied by itself: one missing leaves the other.
    let mut ready = false;
    for (upscaler, name, prepared) in [(dlss::DLSS, "DLSS", dlss::prepare()), (dlss::FSR, "FSR", vi_hle::fsr::prepare())] {
        match prepared {
            Ok(line) => {
                println!("dlss           {name}: {line}");
                ready = true;
            }
            Err(why) => {
                println!("dlss           {name} not there: {why}");
                dlss::missing(upscaler, &why);
            }
        }
    }
    if !ready {
        not_used("neither DLSS nor FSR is there");
        return Ok(());
    }
    // The imports first: only the FidelityFX path calls them, and it is not
    // taken until the pick is detoured. The console's FidelityFX code is
    // never called.
    for (symbol, entry) in imports {
        image.hook_import(DLL, symbol, entry)?;
        tracing::debug!("hook: {symbol} (VI_UPSCALER)");
    }
    if crate::hooks::upscaler_mode(image.base(), &mode) {
        // Frame generation goes by the upscaler dispatch's inputs.
        crate::hooks::camera_source(hash, image.base());
        // Each generator's answer: DLSS's where Streamline is set up,
        // AMD's where its runtime loads (`vi_hle::ffx::prepare`).
        for line in vi_hle::dlssfg::prepare() {
            println!("dlss           {line}");
        }
    }
    Ok(())
}

/// Local change. The title's UI set-up (title+0x247ad10) makes two 3840x2160 UI surfaces (the UI is
/// authored at 4K) and two surfaces of the output's size in one pool whose size is an immediate
/// (`mov eax, 0x5200000` at +0x247ad45, `mov ecx, 0x4000000` at +0x247ad4a; a `cmovne` picks one), and
/// then stops (`int3` at +0x247af2d) when the surfaces overrun it by 2 MB or more. Those sizes fit the
/// stock 4K output only; at any other output the pool is made to fit: twice a 4K surface and twice an
/// output surface (RGBA8 in 64 KB tiles of 128x128 pixels), rounded up to 2 MB. Placed only where those
/// exact instructions are, and only when the output is not 3840x2160.
fn back_buffer_pool_check(base: usize, local: bool, series_s: bool) {
    let Some((w, h)) = vi_hle::settings::output_size().filter(|&s| s != (3840, 2160)) else {
        return;
    };
    let surface = |w: u32, h: u32| u64::from(w.div_ceil(128)) * u64::from(h.div_ceil(128)) * 0x1_0000;
    let pool = (2 * surface(3840, 2160) + 2 * surface(w, h)).div_ceil(0x20_0000) * 0x20_0000;
    let Ok(pool) = u32::try_from(pool) else { return };
    let mut ok = true;
    for (rva, op, stock) in [(0x247_ad45usize, 0xb8u8, 0x0520_0000u32), (0x247_ad4a, 0xb9, if local { 0x0120_0000 } else { 0x0400_0000 })] {
        // For the exact local variant, change only the selected console's
        // validated allocation; the other route remains untouched.
        if local && (rva == 0x247_ad45) != series_s { continue; }
        let mut old = [op, 0, 0, 0, 0];
        old[1..].copy_from_slice(&stock.to_le_bytes());
        let mut new = [op, 0, 0, 0, 0];
        new[1..].copy_from_slice(&pool.to_le_bytes());
        // SAFETY: the bytes are compared before the write (one whole instruction of the same length),
        // and the title does not run yet.
        if let Err(e) = unsafe { vi_loader::patch(base + rva, &old, &new) } {
            tracing::warn!("ui pool: title+{rva:#x} left as it is: {e}");
            ok = false;
        }
    }
    if ok {
        tracing::info!("ui pool: sized {pool:#x} bytes for a {w}x{h} output (stock 0x5200000 / 0x4000000)");
    }
}

/// The debugging aids (README): scheduled stack dumps.
#[cfg(feature = "diagnostics")]
fn diagnostics() {
    vi_loader::dump_stacks_on_schedule();
    vi_hle::modules::audio::timing_probe();
}

/// DLLs the host or our runtime provide are never taken from the title.
fn title_dll(host: &vi_hle::HostPolicy, dll: &str) -> bool {
    !host.allows(dll) && !vi_hle::registry().iter().any(|m| m.serves(dll))
}

/// Title DLLs the title loads itself (`LoadLibrary`) that nothing imports,
/// e.g. The title's upscaler behind its FidelityFX loader.
struct LateDlls {
    host: vi_hle::HostPolicy,
    title_dir: std::path::PathBuf,
    cache_dir: std::path::PathBuf,
    policy: vi_loader::UnimplementedPolicy,
    /// Every title DLL mapped so far, to bind new ones against.
    mapped: std::sync::Mutex<Vec<(String, vi_loader::LoadedImage)>>,
    lock: LoaderLock,
}

impl LateDlls {
    /// Every `LoadLibrary` of the title comes here first. Returns a title
    /// image called `file`, mapping it and the title DLLs it needs first,
    /// binding them and running their `DllMain` on the calling thread, as
    /// the Windows loader would; `None` if `file` is no title image.
    fn load(
        &self,
        file: &str,
        show: impl Fn(&str, vi_loader::BindReport),
    ) -> Result<Option<usize>> {
        use vi_hle::runtime::{forget_image, image_named, set_image_path};
        // Waits while another thread initialises a DLL; a `DllMain` that
        // loads another DLL re-enters.
        self.lock.hold(|| {
            if let Some(base) = image_named(file) {
                return Ok(Some(base));
            }
            let new = {
                let mut mapped = self.mapped.lock().unwrap_or_else(|e| e.into_inner());
                let wanted = |dll: &str| title_dll(&self.host, dll) && image_named(dll).is_none();
                let new = vi_loader::load_title_dll(
                    file,
                    &self.title_dir,
                    &self.cache_dir,
                    &wanted,
                )?;
                let hle = vi_hle::HleResolver::new(self.host.clone());
                let old = vi_loader::WithTitleDlls {
                    inner: &hle,
                    dlls: &mapped,
                };
                let resolver = vi_loader::WithTitleDlls {
                    inner: &old,
                    dlls: &new,
                };
                for (name, dll) in &new {
                    println!(
                        "title dll      {name} at {:#x} (loaded by the title)",
                        dll.base()
                    );
                    show(name, dll.bind_imports(&resolver, self.policy)?);
                    set_image_path(dll.base(), &self.title_dir.join(name));
                }
                // Visible before their `DllMain`s run, which may load more.
                mapped.extend(new.iter().cloned());
                new
            };
            let failed = new.iter().enumerate().find_map(|(i, (name, dll))| {
                // SAFETY: bound above, dependencies attached first.
                let attached = unsafe { dll.attach() };
                attached
                    .err()
                    .map(|e| (i, e.context(format!("attaching {name}"))))
            });
            let Some((i, error)) = failed else {
                return Ok(new.last().map(|(_, dll)| dll.base()));
            };
            // As `LoadLibrary` does when a `DllMain` fails: detach what this
            // load attached (the failed one too) and unmap all of it.
            let bases: Vec<_> = new.iter().map(|(_, d)| d.base()).collect();
            self.mapped
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|(_, d)| !bases.contains(&d.base()));
            for (_, done) in new[..=i].iter().rev() {
                // SAFETY: attached (or failing to) on this thread just now.
                unsafe { done.detach() };
            }
            for (_, dll) in new {
                forget_image(dll.base());
                // SAFETY: detached, and no title code holds it yet.
                unsafe { dll.unload() };
            }
            Err(error)
        })
    }
}

/// The Windows loader lock's shape: one thread at a time, re-entered by
/// the thread that holds it.
#[derive(Default)]
struct LoaderLock {
    owner: std::sync::Mutex<(Option<std::thread::ThreadId>, usize)>,
    free: std::sync::Condvar,
}

impl LoaderLock {
    fn hold<T>(&self, f: impl FnOnce() -> T) -> T {
        let me = std::thread::current().id();
        let lock = || self.owner.lock().unwrap_or_else(|e| e.into_inner());
        {
            let mut owner = lock();
            while owner.0.is_some_and(|o| o != me) {
                owner = self.free.wait(owner).unwrap_or_else(|e| e.into_inner());
            }
            *owner = (Some(me), owner.1 + 1);
        }
        let result = f();
        let mut owner = lock();
        owner.1 -= 1;
        if owner.1 == 0 {
            owner.0 = None;
            self.free.notify_one();
        }
        result
    }
}

/// `VI_TITLE_WATCHDOG=0`: the title's watchdog is told to quit. It ends
/// the process when its heartbeat has not changed for 30 one-second ticks,
/// by writing to address 0 (`+0x23cf683`, which reads as a crash); vi
/// feeds the heartbeat while a draw waits for its pipeline, but a stall
/// elsewhere (stream-in, a long driver call) still trips it. In
/// Vi-NVIDIA every run on an RTX 5060 Laptop that ended at
/// `+0x23cf683` had stood 30 s with its frames stopped first. The flag is
/// set again every half second, as the title may clear it while it starts.
/// Off by default: with it a real hang stays a hang instead of ending.
fn quiet_title_watchdog(base: usize, hash: &blake3::Hash) {
    if !std::env::var("VI_TITLE_WATCHDOG").is_ok_and(|v| v.trim() == "0") {
        return;
    }
    let Some(flag) = vi_loader::watchdog_quit_flag(base, hash) else {
        eprintln!("VI_TITLE_WATCHDOG=0: the title's watchdog is not where it is in 1.0.2.1; left alone");
        return;
    };
    eprintln!("VI_TITLE_WATCHDOG=0: the title's 30 s watchdog is told to quit");
    let started = std::thread::Builder::new().name("vi-watchdog-off".to_owned()).spawn(move || loop {
        // SAFETY: a byte of the image's writable data (the flag the
        // watchdog reads), found by `watchdog_quit_flag`.
        let byte = unsafe { &*(flag as *const std::sync::atomic::AtomicU8) };
        byte.fetch_or(1, std::sync::atomic::Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(500));
    });
    if let Err(error) = started {
        eprintln!("VI_TITLE_WATCHDOG=0: the title's watchdog could not be told to quit: {error}");
    }
}
