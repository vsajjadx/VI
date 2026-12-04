## VI 0.2.15.4 — hardware-aware FG and complete launcher settings

An update to the Alder Lake DX12 release line. Native FG selection is resolved by the engine's selected DXGI adapter, not merely by the launcher's displayed GPU name.

- Auto: RTX 20/30 uses AMD FSR 3 at 2x; RTX 40 uses DLSS FG at 2x; RTX 50 uses DLSS FG with its supported multiplier (SDK capability still limits the actual multiplier). Older RTX cards requesting unsupported native DLSS FG fall back to FSR 3. Explicit FSR remains available. This engine requires DLSS upscaling for its FG paths.
- Old F1 startup preferences no longer silently override the launcher graphics profile, resolution, upscaling, backend, multiplier or FPS cap.
- Moved 21 startup controls into Graphics, Mouse and keyboard, and Advanced (lighting, performance and compatibility). All choices are serialized, normalized, and passed to the actual engine, including preparation settings and cache-receipt identity. Dependent controls reflect their prerequisites.
- Restored save export, ZIP import staging and rendering-default reset in the launcher. Import is staged only after validation, refuses to overwrite an existing pending import, and uses the existing engine save-backup/apply path at next start.
- F1 keeps live controls with Apply and no restart. Retains the mouse, uncapped frame clock and texture synchronization fixes from 0.2.15.3.
- Unverified external MFG unlockers and the incomplete ray-tracing path are not offered as working features. No unimplemented XeSS FG option is displayed.

### Validation (RTX 3080, i7-12700K, Windows, existing warm cache)

- Full locked offline Release build; all 17 play-option tests passed, including simulated RTX 2060, 3080, 4070 and 5090 routing and stale-menu precedence.
- Tested the actual packaged launcher controls: 21 keys, 53 selectable values, save/reload, real engine plan, shader preparation flags and receipt changes, default reset, UI layout, and direct executable/PLAY parity for current and stale settings. The individual experimental graphics modes were not exhaustively gameplay-tested.
- Save export and staged import tested using synthetic data, with the original fixture preserved and a second pending import refused.
- Real gameplay: selected RTX 3080, FSR 3 interpolation swapchain, uncapped frame clock, working mouse camera. F1 Apply disabled FSR with zero FG-active presents and 1179 off in a measured interval; restored FG with 232 FG-active presents and zero prepare-dispatch failures. Same game PID throughout. Existing save/settings and pipeline library preserved.
- RTX 40/50 policy tested in code, not on physical RTX 40/50 hardware. No claim of increased native FPS or exhaustive game compatibility.

Engine SHA-256: 682E057034A55F8A28402203DD10B350ABCC026476E1E038FD9F4713F9AB2F62

The Windows archive and corresponding engine source archive contain no game files, captures, or title-derived data. Keep your existing saves and cache when updating.
