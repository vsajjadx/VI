# Corresponding source for VI v0.2.16.27

The engine directory contains the corresponding source for the distributed engine and catalog scanner. The engine retains the upstream GPL-3.0 license and notices from https://github.com/gamingwithhomie/larp (base v1.0.11 with subsequent compatibility changes). No build output directory is included.

Build tools: Windows, Rust 1.98.1, MSVC x64 and Windows SDK resource compiler. Use DXC from Windows SDK 10.0.26100.0 x64. From an x64 Visual Studio developer command prompt:

    set RUSTFLAGS=-C target-cpu=x86-64
    set VI_PUBLIC_BUILD=1
    set DXC=<Windows SDK dxc.exe path>
    cd engine
    cargo +1.98.1 build --release --locked --target x86_64-pc-windows-msvc -p larp --bin larp
    set RUSTFLAGS=-C target-cpu=x86-64 -C target-feature=+crt-static
    cargo +1.98.1 build --release --locked --target x86_64-pc-windows-msvc -p vi-catalog-portable --bin vi-catalog-scan

For offline source builds the toolchain and Cargo dependencies must already be cached; use --offline. Rename larp.exe to VI-Engine.exe and vi-catalog-scan.exe to VI-CatalogScan.exe. Build launcher executables with launcher/Build-VI-Launchers.ps1.

The portable catalog is an optional seed. Import only recipes whose required shader hashes match local content. If the scanner cannot run or no matching recipes are available, the title discovers its own pipelines locally; preparation-only discovery isolates title data from personal saves. The engine uses strict readiness checks for actual startup pipelines and records diagnostic logs.

The separate binary package includes stable compiled replacement shaders and the inactive experimental DXC19 set. Experimental DXC19 is not selected by the current launcher. No vendor proprietary DLLs are relicensed under GPL.

Engine SHA-256: B7B45E42AD2DD98EFE4BE1C1401A1A172F0853F23384D58334F70DA0C94A3DFF
Scanner SHA-256: 110B1977B73E87BA8D5BD155A7DF431BF7F310970FB68622C7C63345883CAA9D
