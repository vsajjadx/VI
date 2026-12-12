# VI v1.2.7.4 — Native FSR pacing, reflections and the FPS strip

**[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.4/VI-v1.2.7.4-Windows-NVIDIA-OFFLINE-FULL.zip)**

## Current VI

- Show engine FPS, output FPS, frame time and frame generation in a narrow strip at the top center. This leaves the upper right available for the game HUD.
- Fix tile bounds in high and ultra reflection history at native resolution. Adapted from Nerr 5.1 via GIMZZY.
- Reuse original texture bytes for eligible CPU reads and coordinate concurrent upload allocations. Scope and provenance are recorded in SOURCE-IDENTITY.json.
- Keep native FSR history when consecutive slow frames remain close to the pacing estimate, with valid camera, motion and depth inputs. Explicit resets and discontinuities still interrupt interpolation. Lemon is unchanged.
- Experimental scoped DXR build barriers and compact tile pools remain off by default.

This release contains the tested **1.2.7.3-fps.4** engine, the unchanged **1.2.7.2** launcher and the alternate **1.2.3.1** GTX runtime. The package needs your own game files. The optional trainer is distributed separately.

## Test results

Two 40-second movement runs on an RTX 3080 with Series X Ultra, 1080p output and DLAA produced **15.25 FPS with generation off** and **27.25 output FPS with FSR 2×**. In the latter run the engine averaged 13.71 FPS over complete internal sampling windows. The longest output intervals were 116.25 ms and 75.95 ms respectively. The routes differed with camera and traffic. These results do not establish an increase in raw FPS. Hitches remain possible.

The default GPU and shader suites passed 575 tests and skipped 28. Seven additional checks passed, including two hardware submission runs. See runtime-verification.json. No new GTX gameplay test was performed.

## Installation

Close VI and back up your saves and settings. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Supply your own compatible game files. Check SHA256SUMS.txt against your downloads. Both source archives, file hashes and verification reports are attached to this release. See COPYING-NOTICES.txt for credits and license terms.

## Menyoo DX12 Trainer

Open **VI-Settings.exe → Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## فارسی

در نسخهٔ ۱٫۲٫۷٫۴ شمارندهٔ فریم به شکل نواری باریک در بالای تصویر قرار می‌گیرد. مرزهای بازتاب برای کاهش خطوط آبی اصلاح شده و خواندن بافت و زمان‌بندی FSR تغییر کرده‌اند. تغییرات آزمایشی حافظه و همگام‌سازی رهگیری پرتو به‌صورت پیش‌فرض خاموش‌اند.

روی RTX 3080 با کیفیت Series X Ultra و خروجی 1080p و DLAA، در تست حرکت با تولید فریم خاموش ۱۵٫۲۵ فریم خام و در اجرای جداگانه با FSR دوبرابر ۲۷٫۲۵ فریم خروجی ثبت شد. افزایش پایدار FPS خام تأیید نشده است. هنگام حرکت هنوز امکان مکث وجود دارد.

فایل کامل ویندوز را از لینک بالای صفحه بگیرید. قبل از به‌روزرسانی از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید و راهنمای INSTALL-fa.md را بخوانید. شمارهٔ لانچر همچنان ۱٫۲٫۷٫۲ است. فایل بازی و خود ترینر در بسته قرار ندارند.

## ترینر اختیاری Menyoo

در موتور Current VI تب Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
