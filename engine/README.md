# Vi

Vi is a Windows compatibility layer for the user's Xbox Series title files.

Original authors, sources, modification history and component licenses are recorded in [COPYING-NOTICES.txt](COPYING-NOTICES.txt).

## What this build adds

- Keyboard and mouse, with key rebinding in the F10 menu
- DLSS and frame generation options
- Native ultrawide and first person view
- F9 performance panel: full, small (FPS and frame-generated FPS), or off
- Fixes merged from vi pull requests and community forks

## Status

Experimental. Many changes are not yet tested in game. Expect crashes and
graphics bugs, and back up your saves. Developed on an NVIDIA RTX 4070 Ti SUPER;
AMD and Intel are untested.

## Building

Requirements: Windows 10/11 x64, Rust (pinned in `rust-toolchain.toml`), a
C++17 compiler, and `dxc` (the one `DXC` names, else the newest of the Windows
Kits, else `dxc` on the path).

```powershell
cargo build --release -p vi
target\release\vi.exe run <game dir>\<the title's exe> --execute
```

## License

GPL-3.0-or-later. See [LICENSE](LICENSE).
