## Texture streaming hotfix

- Both launcher entry points now request Page Buffers Mode 3 and Graphics Heap Twin, matching the prior benchmark configuration. Page Buffers activity is verified; Heap Twin activation is not established by this test.
- The Series S 1080p DLSS Quality profile on supported older RTX adapters now reserves 2048 MiB for render targets even with frame generation enabled, instead of the previous default 3072 MiB. The existing FG VRAM admission safety limit remains unchanged.
- Existing resolution, DLSS Quality, automatic FSR 3 frame generation selection, saves, settings and shader cache remain intact.

### Live validation on RTX 3080

The prior live diagnostic reported the texture admission accounting over its configured limit in 199 of 262 samples. The subsequent corrected session reported zero such samples out of 113, 449 Page Buffers Mode 3 log samples, no detected out-of-memory/allocation errors and no device-removal errors. The tester confirmed improved visuals in gameplay. These are successive live sessions, not a controlled identical-scene benchmark; a queue entry or partially resident texture is not necessarily a visible rendering defect. Complete texture correctness across every location has not been established. No new FPS benchmark is claimed.

### Installation

With the game closed, extract the Windows archive over the existing installation. Keep your saves, caches, SDK folders and settings. The two launchers are version 0.2.15.12; the compatibility engine remains the exact tested 0.2.15.11 binary. The complete corresponding engine source is unchanged and is included separately. No game files or personal data are distributed.