# Vi 1.2.6.2

Vi is a modified build of the [Larp-derived engine](https://github.com/gamingwithhomie/larp), with subsequent contributors and source provenance credited in [engine/COPYING-NOTICES.txt](https://github.com/vsajjadx/VI/blob/v1.2.6.2/engine/COPYING-NOTICES.txt) and [launcher/COPYING-NOTICES.txt](https://github.com/vsajjadx/VI/blob/v1.2.6.2/launcher/COPYING-NOTICES.txt). Original copyright and license notices are preserved unchanged.

Windows x64 distribution containing the verified engine and launchers, required local runtime libraries, and 156 shader replacement assets. Game content, personal saves, personal settings, and personal compiled caches are excluded.

## Changes

- Apply deterministic native static-sampler handling and scoped packed-mask shader translation corrections used by the verified rendering build.
- Preserve strict startup preparation: actual pipeline completion and completed cache writes remain prerequisites for the game handoff.
- Preserve compatible existing shader and pipeline caches across the Vi identity changes. The reviewed source-fingerprint mapping is frozen; future behavioral shader changes must receive new cache identities.
- Correct the frame-generation presentation fast path so an active exposure setting uses the exposure-aware draw path. Existing exposure preferences are preserved.
- Use a compact 144 by 68 performance panel at 96 DPI, flush to the upper-right corner, with no brand heading. Game FPS and measured Present FPS remain separate; frame time and the configured FG mode remain visible. F10 retains the full/compact/off interaction.
- Keep the native game caption exactly **Vi**, including after later caption requests. Embed and assign the exact Settings icon to the engine, native window, and window class, and provide native file metadata.
- Correct the launcher first-person help text to **F6**, matching the native control.
- Preserve explicit compatibility handling for older saved option names and accurate third-party attribution.

## Verification

The exact distributed engine SHA256 is **6f138076c55406ddd36ce569108e3b71ab8dde3223a5e8c028408e54b56da4d7**.

The final offline release build completed successfully. Focused native tests exercised title retention through Unicode and ANSI caption requests, big and small window/class icons, unaffected unmarked-window captions, and window-property cleanup. PE inspection matched all seven embedded icon frames exactly to the Settings ICO.

The release source retains all 159 tracked replacement-source files without changes from the verified rendering baseline. The package retains its 156 approved runtime replacement assets. Earlier renderer/cache regression work and the later presentation and window checks are separate validation stages; this release does not claim that every scene or GPU configuration has been tested.

Visual validation on the NVIDIA GeForce RTX 3080 used **GI Medium** and **Lighting Low**. The existing initial defaults remain **High/High**; this release does not change those defaults. Newly encountered shaders and pipelines can still require compilation, so this is not a claim of zero preparation time or zero gameplay hitches.

The maintainer's final runtime check confirmed the Vi title over repeated samples and pixel-identical native icons, and the game was observed running. The user confirmed the frame-generation brightness correction and the final title/icon behavior. Published runtime/package evidence describes the checks performed on this build.

## Versions and source

The distribution tag is **v1.2.6.2**. The existing tested native PE version remains **0.1.0**, and the tested launcher assembly version remains **1.2.4.2**. No rendering rebuild was performed merely to change component version labels.

SOURCE-IDENTITY.json links the release source to the verified source snapshot and engine binary. The current source archive contains both engine and launcher source, build/package helpers, notices, and historical integration records.

## Updating

Close the game before replacing runtime files. Keep the existing game content, data directory, launcher preferences, and compatible cache. Extract the complete runtime package and verify it against the release checksums. Consult the package's current installation guide for directory selection and first-launch preparation.

The supplied libraries support an offline runtime after extraction. Missing files should be repaired from the complete package before starting; the package does not include proprietary game content.
