# VI v1.2.7.1

Download **VI-v1.2.7.1-Windows-NVIDIA-OFFLINE-FULL.zip** for Windows x64. This package includes the VI launcher, current engine, graphics dependencies and the GTX runtime. The two source archives are for developers.

## Changes

- VI integrates the VODKA 0.5.5 renderer. Full and warm startup retain selected particle, alpha, tiled lighting and screen effect pipelines from the validated local catalog. These effects can use an existing pipeline at first draw. VI also rechecks frame memory availability when earlier GPU work clears a queue.
- The DLSS sharpening pass softens square edges above bright reflections while protecting highlights. It uses only the current frame.
- The launcher includes automatic GPU selection, the GTX 1.2.3.1 Strict runtime, Intel XeSS options and Lemon frame generation at 2×, 3×, 4× and 6×.
- L2 + Share/Create opens settings. Circle closes the menu. L1 + Share/Create toggles the FPS display. R1 + Share/Create toggles first-person view.

## Verification and limits

A previous build paused for 1,016 ms at G9 while a required particle pipeline was pending. On an RTX 3080 the updated code selected that exact pipeline without using prior stall scores and kept it ready for the first draw. Three D3D12 test batches checked first use of all 1,317 selected effects in the local catalog. The renderer suite passed 375 tests. Separate D3D12 checks verified first use and command ordering with delayed pipeline completion.

The G9 route has not been repeated in the final build. Some square edges near white reflections remain visible in the last gameplay capture. The 8 ms budget covers eligible pipeline work. Unrecorded effects and required resource dependencies can still cause longer waits. Keeping more pipelines resident can increase startup time and memory use.

## Installation

Close VI and back up your saves, settings and cache. Extract the full ZIP into a fresh folder. Open `VI-Settings.exe` to select your own compatible game files and start with `GTA-VI.exe`. See `INSTALL.md` and `INSTALL-fa.md` for updates. Check downloads against `SHA256SUMS.txt`.

See `COPYING-NOTICES.txt` for the original contributor and dependency notices. Corresponding source is in `Vi-Source-1.2.7.1.zip` and `Vi-Legacy-Source-1.2.3.1-VI.zip`.

## فارسی

برای نصب، فایل **VI-v1.2.7.1-Windows-NVIDIA-OFFLINE-FULL.zip** را دانلود کنید. قبل از به‌روزرسانی از سیوها، تنظیمات و کش نسخهٔ پشتیبان بگیرید. راهنمای فارسی داخل `INSTALL-fa.md` است.

موتور هنگام آماده‌سازی، گروهی از پایپ‌لاین‌های افکت‌ها را در حافظه نگه می‌دارد. در آزمون جداگانه روی RTX 3080، پایپ‌لاین عامل مکث نزدیک G9 پیش از اولین استفاده آماده بود. مسیر G9 با بیلد نهایی دوباره تست نشده است. در آخرین ضبط بازی هنوز بعضی لبه‌های مربعی بالای بازتاب نور سفید دیده می‌شدند.
