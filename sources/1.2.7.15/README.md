# VI Multi-Engine source snapshot — 1.2.7.15

This branch preserves the source trees used for the VODKA, Tequila and multi-engine launcher package published as v1.2.7.15.

## Contents
- vodka/ — VODKA 0.9.2 source snapshot. Its local release build output SHA-256 matches the installed packaged vodka.exe.
- tequila/ — Tequila 0.5.2 source, including the working-tree changes present when the packaged engine was built. Its local release build output SHA-256 matches the installed packaged tequila.exe.
- launcher/launcher/ — multi-engine launcher 1.2.7.15 C# sources, build script, tests, icons and notices.
- launcher/overlay/ and launcher/bin/engines/ — installer, integration manifest, settings schemas and key maps. Compiled launcher/engine executables are intentionally excluded.

## Binary provenance
- VODKA build output SHA-256: 4633CA2768E565B5EB2310562D4963AD1689BF8C23E193EAC91BE22369968150
- Tequila build output SHA-256: BA79373A27428DC861BAD5901CF14CAF7DB9FAF5C0AEF6DB662CC1B1D9E94520
- Tequila source Git HEAD before snapshot: 109f766b574ed70a5b62734f1cc83845d7c7177a

Both engine build outputs were hash-verified against the corresponding executables installed in the GTA VI directory. VODKA source was supplied as an archive without a .git directory; no upstream VODKA commit ID is asserted.
