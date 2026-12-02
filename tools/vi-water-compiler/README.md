# VI water compiler

This Windows helper builds two folded water-compute shaders on the player's
machine. VI starts it through a bounded pipe and retains the original resource
bindings. The two replacement translations use a separate content-addressed
cache keyed to the installed compiler, device settings and original shader.

## Build from matching source

Open a Visual Studio Developer PowerShell for x64 with Python 3.11 or later and
the Rust toolchain named in the Engine Source archive. Clone the GPL-3.0
Darner source from [Codeberg](https://codeberg.org/TrustNo1-Coder/Darner). The
staging script reads only compiler source from tag `v2026.12.01.02` at commit
`a7d321b149a42af233d7487b9656e1b61d27857b`.

Run from the matching Engine Source directory, with `..\Darner` as the upstream
checkout and `..\vi-water-build` as an external build directory.

```powershell
python tools/vi-water-compiler/stage.py --upstream ../Darner --output ../vi-water-build
cargo build --manifest-path ../vi-water-build/Cargo.toml --release --locked -p vi-water-compiler
```

Install the resulting `vi-water-compiler.exe` as `VI-Water-Compiler.exe` beside
the engine. The launcher can prepare the two recorded pipelines through
`prepare-water-fold` using the player's existing shader and pipeline cache.

The staging script retains the upstream license and credits, removes its
program-specific tables and patch code, and uses the general wave-folding
path. The wrapper and staging changes are GPL-3.0-or-later.
