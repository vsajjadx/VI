# Vi 1.2.6.3

Vi is a modified build of the [Larp-derived engine](https://github.com/gamingwithhomie/larp), with subsequent contributors and source provenance credited in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt) and [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt). Original copyright and license notices are preserved unchanged.

This repository contains the engine and launcher source for the Vi 1.2.6.3 Windows distribution. This release restores scroll-controlled weapon selection and fixes wheel binding capture and persistence in Settings. It retains the existing native window identity, compact performance display, frame-generation exposure correction, and scoped rendering fixes.

Download the complete runtime from [Releases](https://github.com/vsajjadx/VI/releases). The runtime ZIP contains the launcher, engine, required graphics libraries, and shader replacement assets. It does not contain the game, save data, a personal configuration, or a compiled personal shader/pipeline cache.

## Source and release identity

- **engine/** contains the native engine source and restored weapon-wheel adapter.
- **launcher/** contains the Settings, Play, and Runner source.
- **SOURCE-IDENTITY.json** records finalized source snapshots, Git subtree identities, and binary checksums for the release.
- The distribution version is **1.2.6.3**. The native component version remains **0.1.0**; the three launcher component versions are **1.2.6.3**. Distribution and component versions identify different parts of the package.
- **.gitattributes** preserves source bytes, including existing line endings. Shader cache identities depend on these bytes. Do not normalize the engine files when reproducing this source.

The full Windows native-engine build and 37 native tests passed, alongside 15 launcher checks and 18 focused input checks. These suites overlap and are not an additive test total. The installed candidate was tested in gameplay: the log recorded two open/select/confirm/close cycles, scrolling in both directions, and reopening. The user confirmed that the running candidate fixed the issue. See the release notes for the exact observations and limits; SOURCE-IDENTITY.json records the verified build snapshot and engine checksum.

See [RELEASE-NOTES.md](RELEASE-NOTES.md) for controls, provenance, implementation handoff, and the current verification scope.

## Build the engine

Use Windows x64, Rust **1.98.1**, the **x86_64-pc-windows-msvc** target, Visual Studio C++ x64 tools, and the Windows SDK. The build uses the SDK **10.0.26100.0 x64** DXC and resource compiler. DXC may point to that installed compiler; VI_RC may specify rc.exe if it is not on the developer environment's path.

From PowerShell in this repository:

    .\Build-VI-Portable.ps1 -TargetDirectory C:\ViBuild\engine -Offline

The Offline switch requires the Rust toolchain and locked Cargo dependencies to be cached already. Omit it only when fetching missing build dependencies is intended. VisualStudioPath can select an existing Visual Studio installation.

The equivalent engine command from an x64 Visual Studio developer command prompt is:

    set RUSTFLAGS=-C target-cpu=x86-64
    set DXC=C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe
    cd engine
    cargo +1.98.1 build --offline --release --locked --target x86_64-pc-windows-msvc -p vi --bin vi

The output is **vi.exe**. The distribution names it **bin/VI-Engine.exe**. Resource compilation embeds the exact apps/vi/VI.ico used by Settings and adds truthful native version metadata. No separate catalog-scanner executable is part of this release.

Building can regenerate replacement shader outputs. Release packaging retains the independently approved set of **156** runtime replacement assets. Keep that asset set intact when preparing this input-focused release.

## Build the launchers

The launcher build uses the Windows .NET Framework C# compiler, available Windows desktop framework libraries, and its tracked assets:

    .\launcher\Build-VI-Launchers.ps1 -Output C:\ViBuild\launcher

This produces GTA-VI.exe, VI-Settings.exe, and bin/VI-Runner.exe. The script verifies that the launcher and native icon sources match.

## Package validation

Validate-VI-OfflinePackage.ps1 verifies the manifest, file sizes, checksums, and safe package paths. Its StrictPayload switch additionally rejects unlisted files in a pristine release staging directory. Normal validation leaves unrelated user files alone.

Build-VI-OfflineRelease.ps1 validates and archives an already prepared runtime directory named VI, preserving the top-level VI/ folder. It does not download components, run the game, publish a release, or replace gameplay verification. The published artifacts are associated with their runtime and package validation evidence and SHA256SUMS.txt.

Installation and in-game controls are documented in the runtime package and in [launcher/Vi-README.md](launcher/Vi-README.md). Preserve existing personal data and compatible caches when updating.

## License and provenance

The engine retains [GPL-3.0-or-later](engine/LICENSE) and the original copyright, contributor, and upstream references in [engine/COPYING-NOTICES.txt](engine/COPYING-NOTICES.txt). Launcher notices are in [launcher/COPYING-NOTICES.txt](launcher/COPYING-NOTICES.txt). Embedded third-party source retains its own accompanying license and notice files.

Proprietary graphics libraries in the binary distribution keep their respective vendor terms; they are not relicensed under the engine's GPL.

Earlier integration notes and the old package-layout validation scripts are retained in [docs/history/v0.2.16.34](docs/history/v0.2.16.34). They document their historical build and are not the current release instructions.
