# VI performance candidate
Baseline: VI v1.2.3.2, 8b0e5900674e41b52f19b7ab3f690cde1fcc0507.
Port source: https://github.com/polackangry/POLSKAGUROM/tree/0326491123213ff26815ef716f38155f56a5f3cf (GPL-3.0-or-later).
Allocation suite: a08509c, CNF extras; retain authorship and source credit.
Wave32 tile allocation: CNF / DILIH; half-float interpolation: Gimzzy / DelusionFix.
Culling-first: DILIH; driver cache trim: Gimzzy / CNF.
Existing VI view-finish guard, mouse/save fixes, and strict startup policy retained.
Experimental switches are opt-in. No benchmark improvement is claimed until measured.

Additional adaptations:
- Dynamic Depth Bias: feature checks for OPTIONS16 and command-list interface 9; shadow depth bias separated from the PSO key only when supported.
- DLSS RR: experimental launch option LARP_DLSS_RR; preserves current DLSS/DLAA selection and automatically falls back on missing guides or NGX support. G-buffer is limited to the current frame; descriptor heaps are retained with their in-flight lists.
- View Finish: retain VI's existing version-aware guard, not the foreign executable hash.
- Culling: preserve required depth-pyramid and visibility pipelines; no weakening of strict startup gate.
- Fresh shader cache in G:/VI-PolskPerf-Test/cache. Never mark stale cached shaders as compatible.
- Existing texture lookup cache and per-list copy memo enabled in the test profile.
- Candidate engine build succeeded and launcher was rebuilt. No measured gameplay gain is claimed at this stage.
