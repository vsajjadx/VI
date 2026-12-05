# VI 0.2.16.3 preview

See [release notes](docs/release-0.2.16.3.md) and [corresponding source](docs/release-0.2.16.3-source.md). The historical documentation follows.

# VI 0.2.16.2 preview

See [release notes](docs/release-0.2.16.2.md) and [corresponding source](docs/release-0.2.16.2-source.md) for the new runtime. The historical documentation follows.

# VI

VI is an experimental Windows x64 compatibility layer for Xbox Series titles. It runs a user-supplied title executable and translates its console graphics calls to Direct3D 12.

## Windows download

Download the [latest Windows release](https://github.com/vsajjadx/VI/releases/latest) and extract it next to your own `game_scarlett_master.exe`. Start with **GTA-VI.exe** to play directly, or open **VI-Settings.exe** to change the profile and prepare shaders. Keep the `VI-Runtime` folder beside both files.

The Windows package uses the VIctory-Neo-based engine. See the [package guide](docs/vi-windows.md) for runtime options, persistent shader preparation and corresponding engine source. Press **F1** for game settings and **F10** for rendered FPS and the measured frame-generation output when active.

## Building the original VI runtime

The commands below are for the existing VI runtime and its launcher. The Windows package has its own build instructions in the [package guide](docs/vi-windows.md).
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
