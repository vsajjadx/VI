# VI 1.2.7.1-local.10

Local Windows build of VI using VODKA 0.5.5 ([upstream engine](https://github.com/skuza-oss/vodka/releases/tag/v0.5.5)).

- Integrated the VODKA renderer, shader translator, queue scheduling, ray-tracing allocation changes and frame generation paths.
- Preserved VI's strict startup preparation and cache receipt, background compilation, 8 ms wait allowance for eligible draw pipelines and GTX runtime selection.
- The game window, launcher dialogs, preparation window and F1 settings menu use the same embedded VI icon. The GTX runtime uses VI for its own window and exported settings, and reads older settings exports.
- Preserved VI's Wave32 local-light shadow fix, Lemon 2×/3×/4×/6×, controller shortcuts and PlayStation button icons.
- The VI launcher exposes Intel XeSS, VSync, five additional 16:10 modes, draw distance, crowd and traffic density, and game language. XeSS frame generation configures the swap chain on the next launch.
- The runtime includes the unmodified Intel XeSS SDK DLLs and terms in `bin/xess`. The package uses your own game files and personal data directory.

The exact engine revision, launcher revision and binary checksums are recorded in `SOURCE-IDENTITY.json`.

- Transfers foreground permission to the verified running VI engine before the preparation window dismisses.

- Use matching source texels for eligible loaded texture reads, shed late Lemon interpolation, and measure title presentation gaps during transitions.

- Queue exact graphics pipelines at creation and at deferred-list recording, with bounded background work, exact output and priority for on-demand compiles.

- Defer required pipeline commands during gameplay and preserve queue order. Skip incomplete flips and reset frame generation history. Resource reuse can still wait.

- Reject unwritten specular history in temporal GI. Warm cached compute pipelines and allow repeated skipped flips for independent commands. Expired transient geometry suppresses the incomplete display. Required work retains its resource reuse guards.

- Stabilize opaque reflection coverage before lighting. Recheck frame heap reuse after each completion and retain recently used graphics pipelines and recorded sample-mask variants.

- Reduce block-shaped lighting edges on continuous surfaces before DLSS. Keep recorded tiled weathering pipelines and the earliest expensive graphics recipes ready across runs. Report subsequent delayed dependencies on the same command list.

- Distribute reflection rays over time to remove stationary stippling. Reject isolated one-frame lighting losses on stationary surfaces with motion, depth, colour and surround checks. Prepare the lighting pipeline before gameplay.
