# VI v1.2.7.8 — Frame pacing and GPU queues

[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.8/VI-v1.2.7.8-Windows-NVIDIA-OFFLINE-FULL.zip)

## Changes

- Current VI submits graphics commands on a separate thread. When two queues depend on each other, the engine waits for the relevant command to reach the host queue before returning. Set **VI_SUBMIT_AHEAD=0** before launch to use the previous submission path.
- VI reuses command buffers, caches texture allocation queries and retires unused GPU copies under memory pressure. It also checks the number of render targets before reusing a binding.
- This update includes changes to streaming, startup pipeline preparation, lighting and Lemon motion history. The GTX compatibility engine remains VI 1.2.3.1. The optional VI Trainer retains its controls and settings.

## Measured performance

Three runs per build on the same night street route averaged **33.47 FPS** with frame generation off, up from **29.65 FPS** on the internal stream.4 build. The mean 1% low rose from **21.55 to 26.74 FPS**. The baseline was a development build between public releases. We did not measure the change directly against v1.2.7.7.

The test used an RTX 3080, Core i7-12700K, Series X profile, High settings, full textures and DLSS Quality at 1080p output. We ran the engine directly, with mods off. Each run included a stationary view, camera rotation and movement. Traffic varied. A separate Lemon 2× run averaged 56.72 presented FPS including generated frames.

The longest frame interval in the three measured runs was 49.53 ms. Loading is excluded. We still saw waits around 0.5–0.6 seconds during world entry. Busy areas may run slower, and some scenes may show transient dark tiles. These tests do not establish sustained 40–50 FPS across the city.

## Installation

Close VI and back up your saves and settings. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Supply your own compatible game files. First launch after updating may prepare pipelines again. Use SHA256SUMS.txt to check your download. This release includes both source archives, file hashes and verification reports. See COPYING-NOTICES.txt for credits and license terms.

## VI Trainer

Open **VI-Settings.exe → VI Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## فارسی

[دانلود بستهٔ کامل ویندوز برای NVIDIA](https://github.com/vsajjadx/VI/releases/download/v1.2.7.8/VI-v1.2.7.8-Windows-NVIDIA-OFFLINE-FULL.zip)

در این نسخه ارسال فرمان‌های گرافیکی، هماهنگی صف‌های GPU، مدیریت حافظهٔ بافت و آماده‌سازی پایپ‌لاین‌ها بهبود یافته است. تغییرات نورپردازی و پردازش حرکت در Lemon هم در این نسخه قرار دارند. موتور سازگار با GTX همان نسخهٔ ۱٫۲٫۳٫۱ است.

در سه دور آزمایش روی یک مسیر شبانه با RTX 3080، پروفایل Series X، تنظیمات High، خروجی 1080p و DLSS Quality، میانگین فریم خام از ۲۹٫۶۵ در بیلد آزمایشی stream.4 به ۳۳٫۴۷ رسید. میانگین کندترین یک درصد فریم‌ها از ۲۱٫۵۵ به ۲۶٫۷۴ رسید. مقایسهٔ مستقیم با نسخهٔ عمومی قبلی انجام نشد. در یک اجرای جدا با Lemon دوبرابر، با احتساب فریم‌های تولیدشده میانگین خروجی ۵۶٫۷۲ بود.

زمان بارگذاری در این اعداد محاسبه نشده است. هنگام ورود به محیط بازی هنوز گاهی حدود نیم‌ثانیه انتظار دیده شد. نتیجه بسته به صحنه و سیستم متفاوت است.

پیش از به‌روزرسانی، بازی و لانچر را ببندید و از ذخیره‌ها و تنظیمات پشتیبان بگیرید. بستهٔ کامل را در پوشهٔ تازه استخراج کنید و راهنمای INSTALL-fa.md را بخوانید. اولین اجرا ممکن است به آماده‌سازی دوباره نیاز داشته باشد. فایل‌های بازی و خود ترینر در بسته نیستند.

## VI Trainer

در موتور Current VI تب VI Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب VI Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
