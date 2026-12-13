# VI 1.2.7.9

Current VI brings supported game sounds to the DualSense speaker and lets you adjust the volume while playing. You can also open and navigate VI Trainer from the controller. See the [release notes](RELEASE-NOTES.md) and [launcher guide](launcher/Vi-README.md) for installation and controls.

VI incorporates the [Larp-derived engine](https://github.com/gamingwithhomie/larp). Original copyright, license and provenance notices remain in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt) and [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt).

The launcher includes the VODKA 0.5.5 integration, automatic engine selection and the GTX compatibility engine. Current VI checks recorded startup pipelines and waits for cache writes before opening the game. The runtime package uses your own game files and keeps the existing personal data directory.

## Watch on YouTube

| [DualSense speaker · 2:19](https://youtu.be/7Vrq1cBQBgM) | [VI Trainer gameplay · 3:56](https://youtu.be/zIYL73CO0TQ) |
| :---: | :---: |
| [![Watch the DualSense speaker demo on YouTube](docs/videos/VI-DualSense-Speaker.jpg)](https://youtu.be/7Vrq1cBQBgM) | [![Watch VI Trainer gameplay on an RTX 3080 on YouTube](docs/videos/VI-Trainer-Gameplay.jpg)](https://youtu.be/zIYL73CO0TQ) |

## Compatible game files

Both Current VI and GTX can now recognize compatible **Xbox Series 1.0.2.1** files with different BLAKE3 hashes. Choose your usual `game_scarlett_master.exe` in VI Settings. No manual hash entry or file modification is needed. The engines check the image layout and the required functions before selecting their tables. The actual file identity still separates caches. A new copy may need fresh pipeline preparation.

A genuinely different layout or missing required code remains unsupported. A damaged VI runtime or trainer still fails its own integrity check. The GTX engine continues to use Series S and strict pipeline preparation. Optional features such as keyboard driving and camera auto-centering still require a separately verified game build.

## DualSense speaker

In **Current VI**, open **VI-Settings.exe → Graphics → Frame generation → DualSense speaker**. Choose **Speaker output**, **Speaker volume** and **Police scanner on speaker**, then select **Save** or **Play**. Speaker controls work with frame generation off.

During play, press **F1** or **L2 + Create**. The three speaker rows follow the frame generation controls. Press **Enter** or **Cross** to edit a row, then use **Left** or **Right**. Changes apply immediately and the launcher reads them on the next start. When the speaker is quiet, adjusting the volume plays a short preview. An incoming game sound takes priority.

Both switches start **On**. The default volume is **0 dB**, adjustable from **−30 to +24 dB** in 1 dB steps. Increase the level gradually for quiet phone tones. VI adjusts the audio signal and the controller’s speaker volume together and limits loud peaks. Vibration and the main Windows mix keep their own levels.

Pair the controller in Windows for Bluetooth, or use a USB data cable and enable the controller’s four-channel playback device. Keep your usual speakers or headphones selected as the Windows default.

While a DualSense is connected, supported phone effects stay on the controller. Turning its speaker off, inserting a headset into the controller or losing the audio link mutes those effects. Disconnect the last DualSense to hear them through the main output. The police scanner follows the same rule when enabled. Switch **Police scanner on speaker** off for the normal mix. Positional police sounds stay in the game world either way.

The [DualSense guide](docs/DualSense-speaker.md) covers connection requirements, troubleshooting, implementation credits and the limits of the hardware tests.

## GPU queues and frame pacing

VI sends ordinary graphics commands on a dedicated thread. Commands with a cross-queue memory dependency wait for the corresponding host submission. Set **VI_SUBMIT_AHEAD=0** to restore inline submission. The v1.2.7.8 queue implementation incorporates changes from [VODKA 0.7.0](https://github.com/skuza-oss/vodka/releases/tag/v0.7.0) and [LarpCity](https://github.com/larpcity/larp/commit/90b83a4a9d7538e76e91b191e9f4df3864e931cb). The [v1.2.7.8 results](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.8) cover the earlier test route and its limitations.

## Local light and shadow stability

The renderer combines both wave results for shadow tiles, bounds filter writes and protects bright texture detail. A small number of transient dark blocks remain visible in some scenes. See [verification and limits](RELEASE-NOTES.md#verification-and-limits).

## Series X quality preset

Open **VI-Settings.exe → Graphics → Quality → Quality preset → Ultra (VI)**. The preset uses Ultra settings except for local shadows (High) and the lens flare resolution shift (1). Volumetric lighting stays at Ultra. Resolution, frame generation, upscaling and console profile are separate controls. The v1.2.7.8 frame pacing test used High settings, full textures, Series X, 1080p output, DLSS Quality and frame generation Off.

The first run can require full pipeline preparation. For repeat launches on Series X, VI can fill unused slots with hints recorded on Series S for the same title and driver. The engine selects only matching recipes from the validated catalog. Local entries and reserved groups have priority. No shared history is required.

## VI Trainer

Open **VI-Settings.exe → VI Trainer** with **Current VI** selected. Download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original `Menyoo-DX12-v4.1.0-Windows-x64.zip` without extracting it. Set **Trainer ON** or **Trainer OFF**, then select **Save** or **Play**. Both launcher shortcuts use this setting.

| Action | Controller | Keyboard |
| --- | --- | --- |
| Open or close | Hold R1 / RB and press D-pad Down | F7 |
| Navigate | D-pad | Arrow keys |
| Select | Cross / A | Enter |
| Go back | Circle / B | Backspace |

Keep the game in the foreground and close F1 before opening the trainer. With the default bindings, VI reads the shortcut once per press and passes DualSense navigation to the trainer through Windows Raw Input. The trainer filters menu controls before they reach gameplay. Mouse support follows the trainer settings.

The launcher keeps two backups in `bin/menyooStuff/`.

- `vi-trainer-original-v1.ini.bak` holds the settings from before VI applied its colors and disabled the startup notification. English installations use the VI Trainer language pack. VI preserves other selected languages. To restore the original appearance, close the game and copy this backup over `menyooConfig.ini`. Keep the backup in place.
- `vi-trainer-toggle-v1.ini.bak` records the settings before VI takes over the default controller shortcut. The launcher disables the duplicate toggle in the trainer to prevent one press from opening and closing the menu. It leaves custom shortcuts and previously disabled bindings alone. If you rebind the shortcut, the trainer handles the new binding on the next launch.

The optional single-player trainer is [distributed separately by joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI verifies the archive and installed trainer locally. Import works offline and installs no online co-op module. VI skips the trainer during pipeline preparation, in GTX compatibility mode, if verification fails or if other DLL or ASI plug-ins share the mods folder.

## Source and release identity

- **engine/** contains the native source. **launcher/** contains Settings, Play and Runner sources. The corresponding source for the GTX compatibility build is supplied in `Vi-Legacy-Source-1.2.3.1-VI-compat.zip`.
- **SOURCE-IDENTITY.json** identifies the engine snapshots, launcher source tree and binary checksums.
- Distribution **1.2.7.9** ships launcher **1.2.7.9** and native engine build **1.2.7.9**. The native engine component is **0.1.0** and the legacy engine is **1.2.3.1**.
- **.gitattributes** preserves source bytes. Do not normalize line endings when reproducing cache identities.

See [RELEASE-NOTES.md](RELEASE-NOTES.md) for installation and the verification scope.

## Build the engine

Use Windows x64, Rust **1.98.1**, the **x86_64-pc-windows-msvc** target, Visual Studio C++ x64 tools, and the Windows SDK. The build uses the SDK **10.0.26100.0 x64** DXC and resource compiler. Set `DXC` to the installed compiler path and `VI_RC` to `rc.exe` if the resource compiler is outside the developer environment’s path.

Run this from PowerShell in the repository root.

    $env:VI_BUILD_ID = '1.2.7.9'
    .\Build-VI-Portable.ps1 -TargetDirectory C:\ViBuild\engine -TargetCpu x86-64-v3 -Offline

The Offline switch requires the Rust toolchain and locked Cargo dependencies to be cached already. Omit it only when fetching missing build dependencies is intended. VisualStudioPath can select an existing Visual Studio installation.

You can also build from an x64 Visual Studio developer command prompt.

    set VI_BUILD_ID=1.2.7.9
    set RUSTFLAGS=-C target-cpu=x86-64-v3
    set DXC=C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe
    cd engine
    cargo +1.98.1 build --offline --release --locked -p vi --bin vi

The output is **vi.exe**. The distribution names it **bin/VI-Engine.exe**. Resource compilation embeds the exact apps/vi/VI.ico used by Settings and adds truthful native version metadata. No separate catalog-scanner executable is part of this release.

Building can regenerate replacement shader outputs. Release packaging retains the independently approved set of **163** runtime replacement assets. Keep that asset set intact when packaging this release.

## Build the launchers

Run the launcher build in PowerShell with the Windows .NET Framework C# compiler, Windows desktop framework libraries and tracked assets available.

    .\launcher\Build-VI-Launchers.ps1 -Output C:\ViBuild\launcher

This produces GTA-VI.exe, VI-Settings.exe, and bin/VI-Runner.exe. The script verifies that the launcher and native icon sources match.

## Graphics checks

From the source root, run the following commands with the same toolchain used for the build. The last command recompiles two lighting shaders with Windows SDK DXC and compares the output with the staged runtime. It also checks the engine identity. It does not start either application.

    Push-Location engine
    cargo test --release --offline --locked -p larp-gpu --lib
    cargo test --release --offline --locked -p larp-shader
    Pop-Location
    .\Test-VI-Graphics.ps1 -PackageRoot C:\ViBuild\VI

## Package validation

Validate-VI-OfflinePackage.ps1 verifies the manifest, file sizes, checksums, and safe package paths. Its StrictPayload switch additionally rejects unlisted files in a pristine release staging directory. Normal validation leaves unrelated user files alone.

Build-VI-OfflineRelease.ps1 validates and archives an already prepared runtime directory named VI, preserving the top-level VI/ folder. It does not download components, run the game, publish a release, or replace gameplay verification. The local runtime and manifest are associated with runtime-verification.json.

Installation and in-game controls are documented in the runtime package and in [launcher/Vi-README.md](launcher/Vi-README.md). Preserve existing personal data and compatible caches when updating.

## License and provenance

The Current VI renderer derives from [VODKA v0.5.5](https://github.com/skuza-oss/vodka/tree/v0.5.5). The engine retains [GPL-3.0-or-later](engine/LICENSE) and the original copyright, contributor, and upstream references in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt). Launcher notices are in [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt). Embedded third-party source retains its own accompanying license and notice files.

Proprietary graphics libraries in the binary distribution retain their respective vendor terms. The engine’s GPL applies separately.

Earlier integration notes and the old package-layout validation scripts are retained in [docs/history/v0.2.16.34](docs/history/v0.2.16.34). They document their historical build and are not the current release instructions.

The Direct3D 12 Lemon frame-generation adaptation derives from the shadPS4 and Lemon projects. Its upstream revision and GPL-3.0-or-later notice are recorded in SOURCE-IDENTITY.json and the shader source.
