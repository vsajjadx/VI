# VI 1.2.7.8

VI incorporates the [Larp-derived engine](https://github.com/gamingwithhomie/larp). Original copyright, license and provenance notices remain in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt) and [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt).

This build integrates the VODKA 0.5.5 engine into the existing VI launcher. The original GTX alternate and automatic engine choice remain available. Current VI validates the recorded startup pipelines, waits for completed cache writes and opens the game after the launcher handoff.

The runtime package uses your own game files and keeps the existing personal data directory.

## GPU queues and frame pacing

VI sends ordinary graphics commands on a dedicated thread. Commands with a cross-queue memory dependency wait for the corresponding host submission. Set **VI_SUBMIT_AHEAD=0** to restore inline submission. This release incorporates changes from [VODKA 0.7.0](https://github.com/skuza-oss/vodka/releases/tag/v0.7.0) and [LarpCity](https://github.com/larpcity/larp/commit/90b83a4a9d7538e76e91b191e9f4df3864e931cb). See [release notes](RELEASE-NOTES.md) for the test route and limitations.

## Local light and shadow stability

This version combines both wave results for shadow tiles, bounds filter writes and protects bright texture detail. A small number of transient dark blocks remain visible in some scenes. See [measurements and limitations](RELEASE-NOTES.md).

## Series X quality preset

Open **VI-Settings → Quality → Quality preset → Ultra (VI)**. The preset uses Ultra settings except for local shadows (High) and the lens flare resolution shift (1). Volumetric lighting stays at Ultra. Resolution, frame generation, upscaling and console profile are separate controls. The frame pacing test used High settings, full textures, Series X, 1080p output, DLSS Quality and frame generation Off.

The first run can require full pipeline preparation. For repeat launches on Series X, VI can fill unused slots with hints recorded on Series S for the same title and driver. The engine selects only matching recipes from the validated catalog. Local entries and reserved groups have priority. No shared history is required.

## VI Trainer

VI applies the launcher colors and disables the startup toast on first setup of the verified trainer. English installations use the VI Trainer language pack. VI preserves other selected languages, hotkeys and controller bindings. The original settings are saved beside the configuration in bin/menyooStuff/vi-trainer-original-v1.ini.bak. To restore them, close the game and copy the backup over menyooConfig.ini, keeping the backup in place.

Open **VI-Settings.exe → VI Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## Source and release identity

- **engine/** contains the native source. **launcher/** contains Settings, Play and Runner sources. The corresponding source for the bundled v1.2.3.1 engine is a separate release asset.
- **SOURCE-IDENTITY.json** identifies the engine snapshots, launcher source tree and binary checksums.
- Distribution **1.2.7.8** ships launcher **1.2.7.8** and the tested engine build **1.2.7.7-perf.5**. The native engine component is **0.1.0** and the legacy engine is **1.2.3.1**.
- **.gitattributes** preserves source bytes. Do not normalize line endings when reproducing cache identities.

See [RELEASE-NOTES.md](RELEASE-NOTES.md) for the selection rules, installation and the verification scope.

## Build the engine

Use Windows x64, Rust **1.98.1**, the **x86_64-pc-windows-msvc** target, Visual Studio C++ x64 tools, and the Windows SDK. The build uses the SDK **10.0.26100.0 x64** DXC and resource compiler. DXC may point to that installed compiler; VI_RC may specify rc.exe if it is not on the developer environment's path.

From PowerShell in this repository:

    $env:VI_BUILD_ID = '1.2.7.7-perf.5'
    .\Build-VI-Portable.ps1 -TargetDirectory C:\ViBuild\engine -TargetCpu x86-64-v3 -Offline

The Offline switch requires the Rust toolchain and locked Cargo dependencies to be cached already. Omit it only when fetching missing build dependencies is intended. VisualStudioPath can select an existing Visual Studio installation.

The equivalent engine command from an x64 Visual Studio developer command prompt is:

    set VI_BUILD_ID=1.2.7.7-perf.5
    set RUSTFLAGS=-C target-cpu=x86-64-v3
    set DXC=C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe
    cd engine
    cargo +1.98.1 build --offline --release --locked -p vi --bin vi

The output is **vi.exe**. The distribution names it **bin/VI-Engine.exe**. Resource compilation embeds the exact apps/vi/VI.ico used by Settings and adds truthful native version metadata. No separate catalog-scanner executable is part of this release.

Building can regenerate replacement shader outputs. Release packaging retains the independently approved set of **163** runtime replacement assets. Keep that asset set intact when packaging this release.

## Build the launchers

The launcher build uses the Windows .NET Framework C# compiler, available Windows desktop framework libraries, and its tracked assets:

    .\launcher\Build-VI-Launchers.ps1 -Output C:\ViBuild\launcher

This produces GTA-VI.exe, VI-Settings.exe, and bin/VI-Runner.exe. The script verifies that the launcher and native icon sources match.

## Graphics checks

From the source root, run the following commands with the same toolchain used for the build. The last command recompiles the two modified light shaders with Windows SDK DXC and compares the output with the staged runtime. It also checks the engine identity. It does not start either application.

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

The new Current VI renderer derives from [VODKA v0.5.5](https://github.com/skuza-oss/vodka/tree/v0.5.5). The engine retains [GPL-3.0-or-later](engine/LICENSE) and the original copyright, contributor, and upstream references in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt). Launcher notices are in [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt). Embedded third-party source retains its own accompanying license and notice files.

Proprietary graphics libraries in the binary distribution keep their respective vendor terms; they are not relicensed under the engine's GPL.

Earlier integration notes and the old package-layout validation scripts are retained in [docs/history/v0.2.16.34](docs/history/v0.2.16.34). They document their historical build and are not the current release instructions.

The Direct3D 12 Lemon frame-generation adaptation derives from the shadPS4 and Lemon projects. Its upstream revision and GPL-3.0-or-later notice are recorded in SOURCE-IDENTITY.json and the shader source.
