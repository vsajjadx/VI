## VI v0.2.16.25 - Offline Catalog Compatibility

- Removed the executable-build hash as a mandatory portable-catalog compatibility gate.
- Reconstruct shader containers from local title files and verify their content hashes. If offsets differ, reindex the referenced local files offline and retry.
- Keep unrelated caches isolated and retain an existing title-scoped catalog when the bundled recipe set cannot be reproduced. A genuinely incompatible title without a compatible recorded catalog is reported, not silently accepted.
- All 83,654 existing recorded recipes, 19,108 required shader containers, 6,848 additional shader containers and 358 variant keys are retained in the portable catalog.
- Engine and runtime dependencies are unchanged from v0.2.16.24. No internet access is required for catalog reconstruction or dependency repair.

Validation: nine launcher catalog unit tests passed; two local integration cases with changed executable hashes (including relocated shader offsets) recovered the complete portable recipe set; seven safety assertions passed. Both launchers built successfully. These tests are not proof that every genuinely different game build is playable or that every graphics PSO can be derived statically. Existing engine visual/performance limitations remain. No FPS improvement is claimed.

Extract the full offline package over the existing installation after closing VI. Preserve local saves and caches. No title files, personal save files or generated caches are included in this release.

Engine SHA-256: 6D478B7FF087D0F1ABF4A24CCAE6C4C47E1F5D63E69405D6FC924B59A07ECCAE