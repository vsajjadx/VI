# VI

VI is an experimental Windows x64 compatibility layer for Xbox Series titles. It runs a user-supplied title executable and translates its console graphics calls to Direct3D 12.

## Windows download

Download the [latest release](https://github.com/vsajjadx/VI/releases/latest) and extract it next to the original `game_scarlett_master.exe`. Keep the `VI-Runtime` folder with both launchers. Open **VI.exe** to play directly. On a fresh setup it finds the title beside it and selects Series S with 1080p output and VSync.

Open **VI-Settings.exe** to change those settings. **Save settings** and **Play** save the same profile used by direct play. A fresh profile uses DLSS Quality and FSR 2× when both are available. With the SDK unavailable, it starts with the title's upscaler. The ZIP includes the signed AMD FidelityFX Frame Generation runtime. **Install DLSS files** in VI Settings fetches NVIDIA Streamline from NVIDIA.

VI accepts a compatible title dump supplied by the user. Windows 10 or 11 x64, an AVX2 CPU and a recent Direct3D 12 driver are required. Available frame generation modes depend on the graphics card and installed runtime files.

## Features

- Native 1920 × 1080 output, higher resolutions, ultrawide and Series X or Series S profiles.
- AMD FSR 2×, D3D12 Multi FG up to 6×, and NVIDIA DLSS Frame Generation on supported cards.
- Direct play and settings use the same saved profile.
- Optional shader preload with progress for each stage. A successful preload is reused on subsequent launches when the title, runtime and graphics driver remain compatible.
- The first-scene graphics option prioritizes visible textures and pipelines while the title starts.
- A dark in-game settings panel opens in the upper-left corner with **F1**. Press **F10** to toggle the FPS display.
- DualSense and DualSense Edge gameplay controls and vibration over USB and Bluetooth.

By default VI keeps its cache in `VI-Cache` beside the selected title executable. Use **Cache folder** in VI Settings to choose a different location and see the available space. Allow about 10 GiB for the cache. Save the settings to use the same location from **VI.exe**. CLI users can set `VI_CACHE_DIR` or `[paths].cache_dir` in `vi.toml`.

Runtime data and logs live under `%LOCALAPPDATA%\VI`. Launcher settings live under `%LOCALAPPDATA%\VI-Settings`.

## Build from source

Install the pinned Rust toolchain and the Visual Studio C++ Build Tools. Use a Visual Studio developer shell.

```powershell
cargo build --locked --release -p vi-runtime
.\scripts\launcher\build.ps1 -Prepare -OmitDlss `
  -Output .\target\vi\VI-Settings.exe `
  -DirectOutput .\target\vi\VI.exe
```

The launchers and their local runtime are in `target\vi`. To fetch both SDKs in a package for your own machine, omit `-OmitDlss`. The optional `-GameExe` parameter supplies an initial title path. The command-line entry point is `vi-runtime play <title.exe>`.

See the [architecture](docs/architecture.md), [asset policy](docs/asset-policy.md), [graphics options](docs/dlss.md), and [technical findings](docs/findings.md) for implementation details.

## Credits and license

VI was rebranded and published independently on 2026-11-28. This modified source is distributed under GPL-3.0-or-later. The original license and author history are preserved. The format table exception is described in the [asset policy](docs/asset-policy.md). See [LICENSE](LICENSE).

VI builds on [Kemerd/VIctory-NVIDIA-RT](https://github.com/Kemerd/VIctory-NVIDIA-RT), [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA), [readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound), and [Marvisak/VIctory](https://github.com/Marvisak/VIctory). Further contributions came from [fxceless](https://github.com/fxceless/victory-fork), [avatarmanz](https://github.com/avatarmanz/VIctory-7900XTX), [codec-d](https://github.com/codec-d/cool_fox), [DexNom](https://github.com/DexNom/VIctory), [Belobug](https://github.com/Belobug/VIctory-Belobug-AMD), and contributors recorded in the Git history and original [foxhound](docs/README-foxhound.md) and [fxceless](docs/README-fxceless.md) notices.

NVIDIA Streamline, DLSS and Reflex are NVIDIA products. AMD FidelityFX and FSR are AMD products. Their respective notices accompany their runtime files. Much of the inherited code was written with [Claude Code](https://claude.com/claude-code).

The [KytyPS5 controller implementation](https://github.com/vsajjadx/KytyPS5/tree/ca5727929e2c2649fb2e2f850fc1d9f0c3f9ce5c/src/libs) was a behavioral reference for the DualSense work.
