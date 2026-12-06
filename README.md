# VI — full Larp / Community Enhanced Fork v1.2.0

This candidate preserves the **complete unmodified upstream engine**, not a selected set of VI patches.

- Upstream: https://github.com/gamingwithhomie/larp
- Release: https://github.com/gamingwithhomie/larp/releases/tag/v1.2.0
- Exact source commit: `05e5f00aa226cfe34a59321f898fce24e9fbbc67`
- Exact source tree: `c5ec5774e924a6b626b48b951087e17d743120cf`
- License: upstream GPL-3.0-or-later; all original files and notices are retained under `engine/`.
- Full Windows NVIDIA ZIP: https://github.com/gamingwithhomie/larp/releases/download/v1.2.0/larp-v1.2.0-windows-FULL.zip
- Published ZIP SHA-256: `07b2714965ba22cd8380d6c37f1d84743de2919976a6185d3be79d4a0a95bfd2`
- Published engine SHA-256: `8750a433b0a6b7b1a24f8a7018af4ca3f3584f69a8a2834fe90326324d1951de`

The workflow imports the exact source tree, checks its Git identity, downloads and verifies the unchanged official FULL archive, and performs a separate source build on Windows. The official archive and source-build package are separately labelled artifacts. The source-build package preserves all official files and replaces only the engine and its matching compiled replacement shaders. No game files, personal saves, or caches are included.

For an actual run: extract into a new directory, run the original `configure.cmd`, select your own game directory, and use the original `series-s.cmd` or `series-x.cmd`. Series S is the documented recommendation for 8–12 GB VRAM. Keep existing VI saves and cache backed up; do not overwrite the old installation. Upstream's full shader cache rebuild may be required.

The old VI release and main branch are intentionally unchanged. This branch is a clean upstream candidate; no former VI renderer, custom launcher, patch, or diagnostic is silently mixed into it. Build status must be checked in Actions; neither compiling nor ZIP verification establishes in-game correctness.
