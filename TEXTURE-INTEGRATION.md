# VI 0.2.16.29 texture integration candidate

Upstream sources (GPL-3.0-or-later; original authors and contributors credited):
- Larp PR #403: 0b5219ad21785e91a518b3c501132da70bfae1ee (open, unmerged).
- Larp PR #764: eae5bd375b2674ce5cfa435efd7613f987794639 (closed, unmerged).
- Test-only queue helper adapted from Larp v1.1.12.

The production changes from both PRs are integrated. The shared host and texture-event paths were merged sequentially. The placed-texture refresh queries the shown-slot index without consuming first-publication mip slots. The Culling chain overrides VI's transient PSO deferral and explicit skip selection without changing the existing wait policy for other shaders. Both correctness flags default on. The source includes the previous VI performance work (compact CPU-only memory directory and lazy validated recipe decoding).

Release-mode production cargo check and GPU test-source cargo check passed. The two Culling classifier tests and one filled-mip-level selection test passed in a standalone harness extracted from the integrated source. All ten launcher catalog tests passed. The hardware D3D12 readback tests have not run while the old game is active. The actual black-terrain symptom, visual correctness and performance have not yet been verified in game.
