# VI v1.2.7.7 — VI Trainer

[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.7/VI-v1.2.7.7-Windows-NVIDIA-OFFLINE-FULL.zip)

## Changes

- The launcher now has a **VI Trainer** tab. On first setup, VI saves a backup of the trainer configuration, applies the launcher colors and disables the startup notification. The English menu uses the VI Trainer title. Other selected languages and custom bindings are preserved.
- After setup, you can change the trainer preferences again. To restore the original settings, close VI and copy **bin/menyooStuff/vi-trainer-original-v1.ini.bak** over **menyooConfig.ini** in the same folder. Keep the backup in place.
- Both engines and the lighting shaders are unchanged from 1.2.7.6. Current VI retains build ID **1.2.7.5-light.1**. The GTX option still uses VI 1.2.3.1.

## Performance

Two 40-second city walks with the retained engine averaged 30.12 raw FPS on an RTX 3080 with Series X, Ultra (VI), 1080p output, DLSS Quality and frame generation off. These samples used a separate test launcher. Scene density varied. This update makes no FPS gain claim. Occasional long frames and transient dark tiles remain possible.

## Installation

Close VI and back up your saves and settings. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Supply your own compatible game files. Check SHA256SUMS.txt against your downloads. Both source archives, file hashes and verification reports are attached to this release. See COPYING-NOTICES.txt for credits and license terms.

## VI Trainer

Open **VI-Settings.exe → VI Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## فارسی

در اولین راه‌اندازی، VI از تنظیمات ترینر نسخهٔ پشتیبان می‌گیرد، رنگ‌های منو را با لانچر هماهنگ می‌کند و اعلان شروع را غیرفعال می‌کند. عنوان منوی انگلیسی VI Trainer است و زبان‌های دیگر و کلیدهای شخصی شما حفظ می‌شوند.

موتور و شیدرهای نورپردازی همان نسخهٔ ۱٫۲٫۷٫۶ هستند. در دو دور حرکت در شهر روی RTX 3080 با خروجی 1080p و فریم‌جنریشن خاموش، میانگین ۳۰٫۱۲ فریم خام ثبت شد. افزایش نرخ فریم نسبت به نسخهٔ قبل تأیید نشده است.

قبل از به‌روزرسانی از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید. بستهٔ کامل را در پوشهٔ تازه استخراج کنید و راهنمای INSTALL-fa.md را بخوانید. فایل‌های بازی و خود ترینر در بسته قرار ندارند.

## VI Trainer

در موتور Current VI تب VI Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب VI Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
