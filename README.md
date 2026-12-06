# Corresponding source for VI v0.2.16.24

The engine directory is the source tree used to build the VI engine and catalog scanner. The engine retains the original upstream GPL-3.0 license and notices from https://github.com/gamingwithhomie/larp (base v1.0.11, with later selected compatibility changes). No build output directory is included.

Build tools used: Windows, Rust 1.98.1, MSVC x64 and Windows SDK resource compiler. Use DXC from Windows SDK 10.0.26100.0 x64. From an x64 Visual Studio developer command prompt:

    set RUSTFLAGS=-C target-cpu=alderlake
    set DXC=<Windows SDK dxc.exe path>
    cd engine
    cargo +1.98.1 build --release --locked --target x86_64-pc-windows-msvc -p larp --bin larp
    cargo +1.98.1 build --release --locked --target x86_64-pc-windows-msvc -p larp --bin vi-catalog-scan

For local/offline source builds, the toolchain and Cargo dependencies must already be installed and cached; use --offline. Rename larp.exe to VI-Engine.exe. The distributed catalog scanner was built earlier from the same scanner source; its file version may be older.

Build launcher executables with launcher/Build-VI-Launchers.ps1. The source archive includes C# launchers, runner, icons, source shaders and original license notices. The separate binary package includes the stable compiled replacement shaders and the inactive experimental DXC19 set. Experimental DXC19 is not selected by the current launcher.

This archive is the corresponding source for the distributed engine, rather than the automatic repository snapshot attached to the GitHub tag. No vendor proprietary DLLs are relicensed under GPL.

Engine SHA-256: 6D478B7FF087D0F1ABF4A24CCAE6C4C47E1F5D63E69405D6FC924B59A07ECCAE