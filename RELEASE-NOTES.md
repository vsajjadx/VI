# VI v1.2.7.3 — City frame pacing and texture streaming

**[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.3/VI-v1.2.7.3-Windows-NVIDIA-OFFLINE-FULL.zip)**

## Changes in Current VI

- Prepare more traffic and character pipeline variants before gameplay. Reuse validated cache records when the package, driver and inputs match.
- Keep FSR frame pacing from following an isolated slow frame. Reuse presentation buffers and prepare the FSR context in the background.
- Adapt texture upload reuse, retained mip data and geometry allocations to available memory. Texture resolution and graphics presets are unchanged.
- Preserve partially rendered surfaces used in water compositing to address purple streaks.

The package ships the tested **1.2.7.2-stream.11** renderer. The launcher retains version **1.2.7.2**, including its optional Trainer page. The alternate GTX runtime remains **1.2.3.1**.

## City test

On one RTX 3080 with 1080p output, DLSS Quality and FSR frame generation at 2×, a 100-second movement test averaged 56.60 FPS including generated frames. The engine measured 28.22 base FPS across complete sampling windows. The longest output interval was 62.86 ms. A 40-second repeat with a warm cache averaged 59.55 output FPS with a maximum interval of 58.30 ms. Neither run reproduced the earlier 171 ms and 183 ms stalls during movement. Shorter pauses remain during scene entry and texture reads. Results vary with scene, traffic and hardware.

The engine and shader suites passed 551 tests with 28 skipped. Two additional GPU submission tests passed on the RTX 3080. See runtime-verification.json for the scope of these checks.

## Installation

Close VI and back up your saves and settings. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Supply your own compatible game files. Check SHA256SUMS.txt against your downloads. Both source archives, file hashes and verification reports are attached to this release. See COPYING-NOTICES.txt for credits and license terms.

## Menyoo DX12 Trainer

Open **VI-Settings.exe → Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## فارسی

در نسخهٔ ۱.۲.۷.۳ زمان‌بندی فریم‌های FSR، آماده‌سازی پایپ‌لاین‌های خودرو و شخصیت و مدیریت حافظهٔ بافت و هندسه تغییر کرده است. برای رفع خطوط بنفش روی آب هم داده‌های لازم برای ترکیب تصویر آب حفظ می‌شوند. تنظیمات کیفیت تصویر تغییری نکرده‌اند.

در تست ۱۰۰ ثانیه‌ای شهر روی RTX 3080 با DLSS Quality و تولید فریم FSR دوبرابر، میانگین خروجی ۵۶٫۶ و میانگین نرخ پایه در نمونه‌های کامل ۲۸٫۲۲ فریم بر ثانیه بود. مکث‌های ۱۷۱ و ۱۸۳ میلی‌ثانیه‌ای حین حرکت تکرار نشدند. هنگام ورود به صحنه و خواندن بافت هنوز مکث‌های کوتاه‌تری دیده شد.

فایل کامل ویندوز را از لینک بالای صفحه بگیرید. قبل از به‌روزرسانی از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید و راهنمای INSTALL-fa.md را بخوانید. شمارهٔ لانچر همچنان ۱.۲.۷.۲ است. فایل بازی و خود ترینر در بسته قرار ندارند.

## ترینر اختیاری Menyoo

در موتور Current VI تب Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
