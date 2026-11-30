# VI for Windows

Extract the complete VI archive beside your own title executable. **GTA-VI.exe** starts the game using saved choices. **VI-Settings.exe** opens a normal desktop window with the console profile, resolution, upscaling, frame generation, frame cap and startup controls. The game opens fullscreen.

Use **Compile shaders** to scan the title without starting it. **Deep warm-up** also prepares the recorded pipelines and the host pipeline library. Both actions keep compatible results. With **Deep warm-up before playing**, both launch entries reuse completed preparation while the engine, title, display driver, settings and cache are compatible. **Refresh preparation** rechecks the prep using the existing cache. On a build that needs its first-play warm-up, VI enters the 3D scene once and restarts the engine in the background without opening a command window. The completion marker lets later runs start ready.

VI migrates existing engine launch options and uses the existing runtime home, saves and caches when it detects an existing VIsion installation. Driver pipeline preparation can run once when the engine moves to its new path. A fresh installation uses the VI-Cache folder next to the game unless you choose a different folder.

The Windows package includes the compatibility engine and the two VI launch entries. Graphics SDKs are obtained separately with the engine's original download commands when required. For the Microsoft Agility runtime, run the following from the package folder if you need the SDK supplied by the previous installation.

    .\VI-Runtime\VI-Engine.exe get-d3d12

The compatibility engine comes from VIctory-Neo by KyleS98 and contributors, revision d0cc1c46af043d8731346be1ceccadd5ad75da8c, via Project VIsion 0.1.1 and its engine changes. The engine is under GPL-3.0-or-later. The game uses the same VI icon as the launcher and hides the pointer over the active fullscreen client. Closing the game window runs the title shutdown routine and ends the process. F10 toggles the rendered FPS counter and also shows the measured output rate when frame generation is presenting extra frames.

The complete corresponding engine source is the **VI-Engine-Source.zip** asset beside the Windows download. It includes the source used for the shipped engine, Cargo lockfile and build scripts. The [v0.2.1 engine patch](vi-engine-v0.2.1.patch.txt) records the changes from the v0.2.0 corresponding source.

## Building the package

Build the engine from that source with the pinned Rust toolchain, using the same profile and feature set as the release.

    cargo build --locked --profile diag -p victory --features diagnostics

Pass the resulting executable and corresponding source to the VI packaging script.

    .\scripts\launcher\Build-ViPackage.ps1 -Engine <victory.exe> -EngineSource <engine-source-directory> -Output <new-directory>

The two launch entries are compiled from the same C# launcher and runtime sources with the Windows .NET Framework compiler. The release uses the original Settings icon for both launch entries and the running game. Pass the release's `VI-Runtime\VI.ico` to `-IconFile` when repackaging the same artwork.
