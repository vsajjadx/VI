# VI v1.2.7.0

## What changed

- Current VI prepares the recorded color and depth mesh pipelines that previously caused severe waits. Full preparation also builds exact additional native pipeline blobs for attachment layouts observed in the catalog.
- Compute, indirect execution, and rendering passes with required effects preserve their commands. Eligible draws in an established gameplay scene share an 8 ms wait budget while pipeline compilation continues in the background.
- Settings now opens on System. Graphics, Controls, and Saves show the relevant options together. Preparation progress and error dialogs use the VI theme, and long error reports can be copied.
- Auto selects the appropriate engine. GTX remains the bundled VI 1.2.3.1 Strict runtime and uses its own settings, saves, and cache.

## Tested on NVIDIA GeForce RTX 3080

- Completed all 84,167 required startup pipelines and the launcher handoff. Full preparation also checked 3,114 additional exact candidates and wrote 2,653 missing native blobs.
- Tested 12 minutes and 30 seconds of active gameplay at 1080p on Series S, with DLSS Quality and frame generation off. Across 25,944 steady gameplay intervals, the prior 13.8-second freeze did not recur. The longest remaining interval was 511.8 ms.
- The full launch reached game handoff in about 192 seconds on the test system. Warm-launch timing and GTX gameplay were outside this test run.

## Install

Open [INSTALL.md](INSTALL.md) or [INSTALL-fa.md](INSTALL-fa.md). The runtime ZIP contains the launcher and renderer. Use your own compatible game files and keep your existing saves, settings, and caches when updating.

The package identity has changed for v1.2.7.0. A prior local prepared receipt may trigger one full revalidation. Compatible native pipeline blobs can still be reused.

See [runtime-verification.json](runtime-verification.json) for the exact tested binary and measurements and [COPYING-NOTICES.txt](COPYING-NOTICES.txt) for source and vendor notices. The corresponding source archives are Vi-Source-1.2.7.0.zip and Vi-Legacy-Source-1.2.3.1.zip.

## فارسی

این نسخه پایپ‌لاین‌های ضروری و حالت‌های ثبت‌شدهٔ مشابه را در آماده‌سازی کامل پیش از بازی می‌سازد. در ۱۲ دقیقه و ۳۰ ثانیه بازی روی RTX 3080، فریز قبلی ۱۳٫۸ ثانیه‌ای تکرار نشد. بیشترین فاصلهٔ ثبت‌شدهٔ بین فریم‌ها ۵۱۱٫۸ میلی‌ثانیه بود. راهنمای [نصب فارسی](INSTALL-fa.md) مسیر حفظ فایل‌های شخصی و کش را توضیح می‌دهد.
