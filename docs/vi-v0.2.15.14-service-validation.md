## DirectStorage scheduling update

The launcher selects oldest submitted lane-head first within the selected DirectStorage priority class on the tested RTX 3080 Series S 1080p DLSS Quality profile (FG and FG-ready off). In-lane FIFO, staging limits, status/failure semantics and weighted priority-class selection are preserved. Other profiles retain the prior byte-fair scheduler. Async DSP is included in the exact tested engine source but remains disabled by default; its combination with the new storage policy did not improve the test. Existing shader optimizer, Opus, texture budget and Page Buffers options are retained.

### Warm-cache motion comparison

30-second scripted movement and rapid camera turns from the same copied checkpoint, DLSS Quality / 1080p, FG off, RTX 3080. All runs used the same compatible 135200708-byte pipeline library (SHA256 C1B5B9C5E1A991138B39271A32FA183DD53029359163BAC9ADFC59E5A9F0AA2E). The three baseline runs include two prior validation runs and one fresh control. All 8 measured routes had zero pending pipeline compilations and zero blocked texture-budget samples in the recorded log samples.

| Configuration | Runs | Mean native presented FPS | Mean P99 ms | Mean 1% low FPS | Mean intervals over 50 ms | Mean intervals over 100 ms |
|---|---:|---:|---:|---:|---:|---:|
| v0.2.15.13 | 3 | 25.8733 | 81.6002 | 10.8004 | 17.7016% | 0.2162% |
| Oldest-first only | 2 | 26.0250 | 78.4485 | 10.9930 | 16.3350% | 0.1931% |
| Async DSP only | 2 | 25.8400 | 77.2473 | 11.0661 | 18.0066% | 0.1295% |
| Both | 1 | 25.5700 | 90.1016 | 9.3085 | 18.2176% | 0.3932% |

Oldest-first was selected as the best observed balance of mean FPS and recurring hitches. Its mean FPS was 0.59% higher and mean P99 3.86% lower than the three-run baseline. The newest baseline run was actually faster (26.17 vs 26.06 FPS); the mean 0.1% low was worse (7.39 vs 8.57 FPS), and DSP alone had better P99 and >100 ms interval rates. These small, variable-sample comparisons do not establish a reliable speedup or elimination of stutter. 0.1% low is especially noisy over 30 seconds. Full benchmark summary is in the release commit. Existing unsupported draws and a Streamline warning remain. Reviewed images did not show a widespread new texture defect; exhaustive image/audio equivalence is not proven. Stable 30 FPS has not been achieved.

DirectStorage: 21 passed, 0 failed, 1 ignored. Integrated DSP: 5 passed, 0 failed. Both launcher entry points passed FG-on/off launch-plan checks. Exact measured engine SHA256: 79BD138D38DDFDC353C4A13164939560E1AE26FDE6B236E17AECD8B381A1DBDB. No engine recompilation or resource editing for release.

Keep the original saves and cache. Shader and pipeline sources are unchanged from v0.2.15.13, and the same compatible cache was used successfully in these tests. The standard launcher can still perform its normal preparation when its receipt changes; no Deep Warm or cache reset was used in our benchmarks. No game files, personal data or cache are distributed. The tested PC installation was not automatically replaced.