# VI v1.2.7.1-rc.5

Windows NVIDIA offline prerelease for Current VI and the bundled GTX runtime.

- Current VI supports Lemon frame generation at 2×, 3×, 4× and 6× in SDR. The 3×, 4× and 6× modes reduce double exposure where reprojected samples disagree at moving edges.
- Uncapped is the default. The native title uses its 1000 FPS setting for this mode. Immediate presentation is preferred on supported displays.
- L2 + Share/Create opens F1, Circle/B closes it, L1 + Share/Create toggles the FPS overlay, and R1 + Share/Create switches the first-person camera. F1 exposes the frame-generation method and multiplier at the top of Picture.
- Lemon ignores off-screen warped samples to prevent stretched edge bands during camera turns. Strong coherent panning no longer replaces every interpolated slot with the new real frame as if it were a hard cut.
- Lemon 3×, 4× and 6× keep the older warped sample where motion is ambiguous, avoiding an abrupt flip at the midpoint. A single delayed title frame no longer alters the expected presentation interval.
- Oversized ray-tracing geometry copies can use a separate host allocation when the guest range is too small. This preserves geometry that would otherwise be absent from ray-traced shadows.
- Fixed a startup crash on the audited Series X 1.0.2.1 executable when the game creates its back buffers and 4K UI surfaces.
- The launcher defaults to PlayStation button icons and can select Auto, PlayStation, Xbox or Keyboard. The GTX alternate remains the bundled VI 1.2.3.1 Strict runtime.

## Verification

The 1080p D3D12 tests passed at all four Lemon multipliers on an RTX 3080. They checked moving geometry, still HUD content, scene cuts and a regression for translucent silhouettes in crossing motion. The input tests cover R1 + Share, including button release and standalone R1. The controller suite and title-layout regression also passed. The GPU tests also cover the former midpoint flip in pixels with unresolved motion. The back-buffer regression test covers the exact audited Series X instruction and its original counterpart. In-game motion quality and intermittent hitches remain under investigation. A diagnostic run recorded an 84 ms present interval with about 0.18 ms spent in the DXGI call itself.

## Install

Close the game before updating the runtime. Extract the offline ZIP and use your own compatible game files. Keep your personal data and saves. See INSTALL.md or INSTALL-fa.md and verify the downloads against SHA256SUMS.txt. The release includes corresponding source for both runtime engines.

## فارسی

این پیش‌انتشار حالت Uncapped، کنترل منوی F1 با دسته، تغییر نمای اول‌شخص با R1 + Share و اصلاح ردِ نیمه‌شفاف Lemon در حالت‌های ۳×، ۴× و ۶× را دارد. هر چهار ضریب در آزمایش GPU بررسی شده‌اند. بررسی گیرهای پراکنده در خود بازی ادامه دارد.
