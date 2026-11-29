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
