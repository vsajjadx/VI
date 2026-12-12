# VI v1.2.7.2 — Trainer integration

Download **[VI-v1.2.7.2-Windows-NVIDIA-OFFLINE-FULL.zip](https://github.com/vsajjadx/VI/releases/download/v1.2.7.2/VI-v1.2.7.2-Windows-NVIDIA-OFFLINE-FULL.zip)** for Windows x64. The package includes both VI launchers, the Current VI renderer, graphics dependencies and the alternate GTX runtime. Use your own compatible game files.

## Menyoo DX12 Trainer

Open **VI-Settings.exe → Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## Other changes since v1.2.7.1

This build includes the graphics preview’s sun-shadow sampling adjustment, light-ray validation, ray-tracing barrier correction and texture upload buffer lifetime changes. The renderer is unchanged from 1.2.7.2-graphics.2.

## Installation and verification

Close VI and back up your saves and settings before updating. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Check the downloads against SHA256SUMS.txt. The source archives for the current and legacy runtimes are supplied separately. See COPYING-NOTICES.txt for attribution and third-party terms.

Package checks covered the offline manifest and hashes. Launcher tests covered local ZIP import, rejection of an invalid archive, the saved switch in both launchers and GTX selection. The in-game trainer overlay, controller response and gameplay performance have not been verified on this build.

## فارسی

فایل کامل ویندوز را از لینک بالای صفحه دریافت کنید. قبل از به‌روزرسانی از سیوها و تنظیمات نسخهٔ پشتیبان بگیرید. راهنمای فارسی داخل INSTALL-fa.md است. فایل خود ترینر را باید جداگانه از سازنده بگیرید. عملکرد منو و دسته داخل بازی در این نسخه هنوز آزمایش نشده است.

## ترینر اختیاری Menyoo

در موتور Current VI تب Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
