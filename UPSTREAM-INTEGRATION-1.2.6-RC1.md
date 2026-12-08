# VI upstream integration — LARP v1.2.6-rc.1 (Windows NVIDIA)

Status: **source candidate, not built or gameplay-validated**. Do not publish or install over the known-good VI v1.2.4.3 until validation.

## Provenance
- VI baseline: v1.2.4.3, `5a6e0f86161d32b16477453461ffd04a609b6b57`.
- Upstream common baseline: v1.2.4, `00af3db58c7dd218888584cac1f94c7232286f49`.
- Upstream target: [v1.2.6-rc.1](https://github.com/larpcity/larp/releases/tag/v1.2.6-rc.1), `6e1c82a249eb1ccbfc7827e426aa54cdb86d12d6`, published 2026-12-08 05:44 UTC. This is a prerelease, not the upstream stable Latest.
- Exact comparison: 72 upstream commits, 67 changed files (48 identical-to-upstream baseline paths imported with exact target blob hashes, 19 VI-modified paths integrated). Tree audit before this note found all 67 expected changes, no unexpected changes, no missing paths, and no mismatched exact-import blobs.

## Scope
- GPU: redundant fixed-function state / empty-list submission optimization, present fast path, resource ABI and allocator fixes, barrier/sparse-unmap ordering, readback ordering, fence lifetime, packed RT index sizing, null view/sampler safety, DRED reporting, pipeline cache persistence, DLSS preset fallback and Streamline history/adapter fixes.
- HLE/loader/audio: guarded watchdog lifetime, range allocator, TLS/replay/PE bounds, XMA sentinel and spatial audio fallback.
- Input: raw input target transfer and capture ownership reconciled with VI's F1-only menu, F10 FPS and retired F11, F3/F6 manual release, timer-driven cursor capture, exact native key mapping, wheel actions and flight-key isolation. New tests cover VI hotkey and auto-capture policy. This is the highest-risk integration area and must be tested on a real title window and presenter window.
- Three-way conflict decisions: combine original-hash watchdog lifetime with VI's layout-hash mapping and strict startup/acknowledgment; retain both descriptor helper functions; adapt upstream mouse ownership and OS raw input registration to VI menu and cursor policy. Other shared paths merged without overlapping textual edits.

## Protected behavior
- Byte-identical to baseline: `copyslab.rs`, `shadfg.rs`, `shadfg.hlsl`, `vi_panel.rs`, `weapon_wheel.rs`, shader translator and shader replacements, shader cache module and pipeline blob-key file. Launcher tree unchanged.
- Upstream declares cache reuse. Confirm VI warm startup produces zero new translations and zero pending or failed PSOs. Do not clear existing cache.
- Keep the user's offline runtime, existing saves/settings and cache; do not include personal data in artifacts.
- No third-party FG unlocker/downloader added; preserve shadPS4 FSR 3.1.6 for RTX 3080, hardware-gated native DLSS.
- Desktop Commander was offline when preparing this tree. No local build, installation, or gameplay benchmark has been performed.

## Release gate
1. Windows x64 release build with the pinned Rust toolchain; run Copy Slabs, fence/readback, input and FG regression tests.
2. Stage offline package independently of the installed working version; validate manifest, PE imports and binary hashes.
3. On the RTX 3080 use unchanged 1080p Series X/DLAA settings; warm-cache strict startup, zero unexpected pipeline failures, compare matched routes with FG off/on, record native FPS, frame-time p99, GPU utilization, VRAM and Copy Slabs counters.
4. Check F1/F2/F3/F10/F11, controller prompts, capture on focus/Alt+Tab, menu and map, presenter window, wheel and flight mappings, ghosting and pacing. Do not release until the user accepts actual gameplay.
5. Upstream still lists streaming-budget stalls, third-party FG problems and device-removed crashes. No guaranteed FPS improvement or complete crash fix is claimed.
