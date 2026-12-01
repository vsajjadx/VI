# 1080p house performance baseline

The baseline uses the Windows x64 runtime from v0.1.1 (586a66d).
The release ZIP has SHA-256 086d5a2aa63a30699de47173bec9e36b277071e8a37c6fa1eccb8fadcf57e5b4.

The test used an RTX 3080, a Core i7-12700K, and a warm shader cache.
Series S rendered at 1280 × 720 with DLSS Quality and output at 1920 × 1080.
FSR frame generation was set to 2×, VSync was enabled, and Reflex was set to Boost.

The walk started on the porch and continued through the sliding door into the
living room. Floor, walls, and furniture were visible on entry. The sampled views
showed no obvious missing textures or flicker.

| Segment | Mean base FPS | Range of logged samples |
| --- | ---: | ---: |
| Porch | 14.52 | 13.7–15.3 |
| Doorway | 14.34 | 12.2–17.0 |
| Living room | 16.86 | 15.8–17.9 |

A separate 6.5-second window during interior movement averaged 34.7 displayed
FPS with frame generation active. PresentMon registered a longest display
interval of 1,000 ms in that window.

An earlier build averaged 14.81 base FPS in 109 samples with a similar range
of draw counts and no pending pipelines. This baseline averaged 15.06 in 24
samples under the same filter, with a lower average draw count. Camera
position varied, so the numbers establish a reference range.

## VI v0.2.4 native-frame pacing

The RTX 3080 and Core i7-12700K used the same saved starting state, warm
shader and pipeline caches, Series S with 720p internal rendering and DLSS
Quality at 1080p output, and Frame Generation off. PresentMon sampled 16 seconds
in the house exterior, 16 seconds after confirming the character, and 16 seconds
while walking near the house. The time since loading the scene varied by run.

The reference measured 19.83, 17.86, and 17.22 native FPS in those windows.
The walking sample had frame intervals of 506.83 and 488.52 ms. The longest
interval in the stationary sample was 84.48 ms.

Six translator threads, lower storage-worker priority, three buffer refresh
threads, and unlocked upload-buffer release measured 18.73, 19.13, 18.91, and
18.56 FPS in the stationary window, respectively. All four had a shorter
maximum interval in the walking window. Three buffer refresh threads recorded
a 1.50-second interval just after confirming the character. The release uses
the reference engine and its four buffer refresh threads on the tested CPU.
These are local scene samples. Frame pacing in later areas remains unverified.

## VI v0.2.5 texture admission

An A/B test started from the same cloned save, with warm caches, 720p Series S,
DLSS Quality at 1080p output and Frame Generation off on the RTX 3080. The
texture queue kept about 1,800 MiB unused for future render targets after entry
into the house. The smaller 2,048 MiB initial reserve let new textures use the
remaining memory and the missing plaid detail returned on the player's shirt.

In four five-second samples after the entry path, mean texture admission
attempts held for room fell from 25,415 to zero. Mean frame rate from the engine
log was 20.6 FPS before and 20.5 FPS after. Peak reported VRAM use during those
four samples was 7,721 MiB out of a 9,198 MiB budget. These measurements cover
the house entry. The packaged engine repeated the zero held attempts and
visible shirt detail. Its camera ended pointed farther towards the kitchen
windows. That sample averaged 18.8 FPS. Facing back into the room later gave
five-second samples of 20.6–21.6 FPS. Distant interiors remain unverified.

The runtime applies the smaller reserve only on the tested adapter and profile
at launch. It reevaluates that choice after changes in the in-game menu. Apply
[the engine patch](vi-engine-v0.2.5.patch.txt) to v0.2.4's corresponding source.
