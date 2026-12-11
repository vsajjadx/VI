# VI 1.2.7.2-graphics.2

This offline Windows x64 build keeps the launcher, the GTX alternate engine and the preparation flow from VI 1.2.7.1. The current engine includes the sun-shadow sampling adjustment from GIMZZY, the light-ray checks and upload batching from MiniXS, and the raytracing barrier change from kestrel-next.

The texture and mip queues now transfer ownership of upload buffers to the retirement batch after recording the copy commands. Up to four distinct buffers share an inline key array. Larger batches use a hash set. The renderer retains one reference per distinct buffer until its submission is complete.

## Verification

The default test suites passed 378 renderer tests and 155 shader tests. Separate D3D12 tests on an RTX 3080 checked deferred submissions, resource lifetimes, readbacks and first use of 1,317 selected effect pipelines. The pipeline checks measure CPU access to already prepared effects.

The unchanged shadow code matched all 20,480 coordinate checks and all 2,560 output pairs in the prior isolated GPU capture. The larger shader workload had a median cost of 4.096 microseconds per dispatch, up from 3.968. Neither the game nor the launcher was run for this build. Gameplay FPS, visible artifacts around the G9 wall and frame pacing remain unverified.

The portable archive includes the runtime dependencies. Game data, saves and machine-specific caches stay outside the archive. See INSTALL.md and INSTALL-fa.md for update instructions. The accompanying source archives are Vi-Source-1.2.7.2-graphics.2.zip and Vi-Legacy-Source-1.2.3.1-VI.zip.

## راهنمای فارسی

این بیلد انتخاب نمونه‌های سایهٔ خورشید و بررسی ورودی پرتوهای نور را اصلاح می‌کند. بافرهای بارگذاری بافت پس از ثبت دستور کپی به صف آزادسازی منتقل می‌شوند. برای هر بافر فقط یک ارجاع تا پایان کار GPU نگه داشته می‌شود.

آزمون‌های مستقل موتور و شیدرها موفق بودند. بازی و لانچر برای این بیلد اجرا نشده‌اند. تأثیر بر فریم‌ریت، مکث‌ها و ظاهر دیوار G9 هنوز مشخص نیست. راهنمای نصب در فایل INSTALL-fa.md و جزئیات آزمون‌ها در runtime-verification.json آمده است.
