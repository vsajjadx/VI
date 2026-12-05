## Memory core update

- Adds Graphics Heap Twin and Page Buffers Mode 3 to the compatibility engine. Both are requested in the release launcher plan; runtime samples confirm Page Buffers Mode 3 activity, but do not establish active Heap Twin use on the test GPU.
- Retains the previous texture-streaming recovery, launcher settings and existing save/cache locations.

### Measured performance

RTX 3080, 1080p, DLSS Quality, frame generation off; latest save and a new location. Four 30-second movement runs, order B/A/A/B:

| Version | Presented FPS, individual runs | Mean presented FPS | Mean presented p99 |
| --- | --- | ---: | ---: |
| 0.2.15.9 | 21.38, 25.54 | 23.46 | 80.19 ms |
| 0.2.15.11 | 25.99, 27.01 | 26.50 | 79.59 ms |

Mean FPS increased by 12.96% in these runs; this is not a guaranteed improvement in every scene. The first candidate run used a different pipeline-library hash; the second candidate and both baseline runs used the same hash. Draw counts varied. These are native presented frames, not generated frames. No claim of stable 30 FPS or eliminated stutter is made.

### Download and installation

Extract VI-Windows-x64.zip over the existing installation while the game is closed. Keep existing saves, settings, cache and SDK directories. The archive contains only VI compatibility software and documentation; users supply their own title files separately. VI-Engine-Source.zip contains the complete corresponding engine source. The release commit records the source archive delta and launcher options. The launcher source flags were reconstructed from the recorded candidate plan; the candidate executable itself was not rebuilt in the release step.

SHA-256:
- VI-Engine.exe: `15cd18af848f6f350bead268c37f5de4bc2a4d9532d852310f195e2411c1166f`
- VI-Windows-x64.zip: `67cf3e8fe7ef53d4b50e9ee029bf80dfb5302811404ecbbfe391e6729321e43b`
- VI-Engine-Source.zip: `f87ef2533b2e81960b71a570c2f15dd67da599a2db91611545220abf3832e36d`