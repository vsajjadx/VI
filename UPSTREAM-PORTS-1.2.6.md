# VI — upstream performance ports
Source baseline: tested VI RC commit 85baa3862c46dc3bb2d1f5e7d98e33bfdc837a66.
Upstream RC 6e1c82a249eb1ccbfc7827e426aa54cdb86d12d6; reviewed main 9b3d8db98e5dfaf9c646808f9e05158765c2f9dc.
14 preceding upstream commits applied as individual attributed commits, without conflicts. VI adaptation uses canonical object_detail_distance, joins the LOD fallback worker before image release and names VI Settings in the FG-size diagnostic.
The perf branch intentionally retains the previous shader translator and replacement set; existing translated shaders should remain reusable. The executable-specific readiness manifest may require a new validation; do not bypass it.
The ssr branch adds #3251 separately. Its translator identity changes: use a distinct writable cache and validate the resulting translations and SSR image. No forced cache-key aliasing.
Reverb defaults to enabled. No resolution, graphics quality, user settings or frame generation defaults were changed. Preserves Copy Slabs, shadPS4 FG, F1/F10 controls, launcher, strict pipeline startup, and offline package.
Both branches are experimental; no performance gain claimed without a matched benchmark. Never replace installed runtime or saves without validation.
