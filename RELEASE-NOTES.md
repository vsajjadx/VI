## VI v0.2.16.26 - Adaptive Offline Catalog Hotfix

- Portable catalog matching is optional, not an all-or-nothing startup requirement. Verified compatible recipes are imported; incompatible shader references are excluded.
- If the scanner fails, is absent, or the seed cannot be reconstructed, the engine discovers actual startup pipelines locally. Preparation-only discovery isolates title data from personal saves.
- Scanner exit codes, stdout, stderr and launch exceptions are recorded, including silent process failures. Scanner is built for baseline x86-64 with static CRT.
- Successful and unchanged failed scan receipts avoid redundant scans. Existing compatible catalog records and caches are preserved.
- Keep the established renderer readiness scope for this specific catalog hotfix; engine executable integrity still uses the new SHA-256. Shader translation source and PSO key format are unchanged.
- All 83,654 portable recipes, 19,108 required shader containers and 6,848 additional shader containers remain distributed. All 322 local dependency entries verified. No startup downloads.

### Validation

Ten catalog unit tests, fifteen adaptive launcher assertions and two scanner unit tests passed. Actual local-title reconstruction recovered all 83,654 recipes; a synthetic incompatible full-hash case retained 83,653 and excluded only the affected recipe. Empty discovery produced no fabricated records. An isolated real title boot with a deliberately failing scanner and a copied warm driver cache discovered 60,619 startup pipelines, all ready, with zero pipeline failures or pending cache writes. Twelve active save files remained byte-identical. Final strict preparation reported 95,344 of 95,344 ready, zero failures, zero pending work and zero new compiles. This validates the tested catalog and preparation paths, not all other title builds, hardware configurations, cold driver compilation or full gameplay. The separate firewall-isolated gameplay release gate was not executed for this compatibility hotfix. Existing engine visual and performance limitations remain; no FPS improvement is claimed.

Extract the full offline package over the existing installation after closing VI. Preserve local saves and caches. No title files, personal save files or generated caches are included.

Engine SHA-256: B3E03CD314AC55D643527B033AB48407E0373EBBDD8664F9C5BF5A966B088235
Scanner SHA-256: 110B1977B73E87BA8D5BD155A7DF431BF7F310970FB68622C7C63345883CAA9D
