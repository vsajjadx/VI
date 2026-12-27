# Tequila (`tequila.exe` & `tequila-launcher.exe`)

**[💬 Join Tequila on Fluxer](https://fluxer.gg/bRXXJq3X)** · **[☕ Support on Buy Me a Coffee](https://buymeacoffee.com/recompdev)**

**Tequila v0.5.0** is a Windows D3D12 compatibility runtime and custom desktop launcher compiled with **Fat LTO (`x86-64-v3` / AVX2, `codegen-units=1`)**, focused on clean visuals, smooth frame pacing, and rock-solid stability across 8 GB to 16 GB+ GPUs and modern multi-core CPUs.

> **License & Upstream Attribution (GPL-3.0-or-later)**  
> Tequila is free and open-source software licensed under the **GNU General Public License v3.0 or later** ([LICENSE](LICENSE)), built on **[skuza-oss/vodka](https://github.com/skuza-oss/vodka)** with selected fixes adapted from **larp-more-better (LMB)** and community contributors (see [ATTRIBUTION.md](ATTRIBUTION.md)).  
> **No game files, copyrighted assets, or proprietary NVIDIA/AMD/Intel runtime DLLs are distributed in this repository or its releases.**

## Community & Support

- **Chat, updates & support:** [Tequila on Fluxer](https://fluxer.gg/bRXXJq3X)
- **Support development:** [Buy Me a Coffee](https://buymeacoffee.com/recompdev)

---

## What's New in v0.5.0

- **Smoother:** fewer frame hitches (deferred list translation off by default), distant building lights and road textures stream in on time, and the driver shader cache is trimmed while RAM is tight.
- **Cleaner launcher:** new launcher and in-game overlay design, Unbounded display type, no outlines, new F9 frame-time graph, new background art. F10 now works with the mouse.
- **Launcher in 14 languages:** pick one in Appearance → Language, or leave it on Auto.
- **Share settings:** export your graphics and launch options to a file and import a friend's; PS5 Pro preset beside Series S / X.
- **Visual fixes:** black squares in the sky and with DLSS below Native, flickering textures on RTX 50, moving light on foliage at night, weather stuck on one cycle.
- **Stability & frame generation:** gym crash/hang fixed, scope/binocular FPS drop fixed, XeSS Frame Generation on NVIDIA and AMD with proper pacing, DLSS 5 no longer paused by the phone, overlay windows no longer taken for the game window.
- **Lighter on the CPU:** Intel CPUs no longer take thousands of exceptions a second on a console instruction, per-block global table lock, Reflex pacing that follows CPU load, faster audio, V-Cache CCD pinning on dual-CCD Ryzen.
- **Memory:** VODKA v0.8.0/v0.8.1 VRAM work, smaller RT slabs under 10 GB, idle DLSS/RR/FG buffers released, about thirty shaders tuned.

Full release history: [CHANGELOG.md](CHANGELOG.md).

---

## Recommended Hardware

| Component | Entry (8–10 GB VRAM) | Recommended (12 GB VRAM) | High-End (16 GB+ VRAM) |
|---|---|---|---|
| **GPU** | DXR-capable RTX 20/30/40, RX 6000/7000/9000, or Intel Arc | RTX 4070 / 4070 SUPER / RX 7800 XT+ | RTX 4080 / 4090 / 5070 Ti+ |
| **CPU** | 6C/12T with AVX2 (`x86-64-v3`) | 8C/16T (Ryzen X3D or Intel Hybrid) | 8C–16C X3D / Intel 13th–14th Gen |
| **RAM** | 16 GB *(disable pipeline RAM retention if tight)* | 32 GB | 32 GB+ |
| **Storage** | SSD / NVMe SSD | NVMe SSD | PCIe 4.0 NVMe SSD |
| **OS** | Windows 10/11 64-bit | Windows 11 64-bit, HAGS + VRR | Windows 11 64-bit, HAGS + VRR |

---

## Quick Start & Updating

- **Updating from an earlier Tequila release:** open **`tequila-launcher.exe`** and click the version button at the top right for a 1-click update, or extract **`tequila-win64.zip`** into a fresh folder. Your saves and `settings.ini` are preserved.
- **Fresh install:** download **`tequila-win64.zip`** from **Releases**, extract it, run **`tequila-launcher.exe`**, select your game folder, and install the official runtimes from the **Runtimes** tab.
- **First launch:** shaders will recompile once due to updated shader passes; subsequent launches are fast.
- **Mods & advanced tuning:** see [docs/mods.md](docs/mods.md), [docs/frame-warp.md](docs/frame-warp.md), and [docs/RECOMMENDED_CONFIG.md](docs/RECOMMENDED_CONFIG.md).

---

## Building from Source (Windows x64)

Requirements: Rust toolchain (`x86_64-pc-windows-msvc`), LLVM/Clang, Windows SDK, `dxc.exe`, and Node.js 22+ (for the launcher frontend).

```powershell
$env:TEQUILA_BUILD_ID = "0.5.0"
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3 -C lto=fat -C codegen-units=1"
cargo build --release --locked -p larp --bin tequila
```

The compiled engine binary is output to `target\release\tequila.exe`.
