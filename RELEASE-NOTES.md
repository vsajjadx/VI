# VI v1.2.7.6 — Local lighting and shadow stability

[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.6/VI-v1.2.7.6-Windows-NVIDIA-OFFLINE-FULL.zip)

## Current VI

- Combine both waves in local shadow calculations and include both shadow samples before any lane exits.
- Keep lighting filter writes within the target and protect bright texture details during sharpening.
- Retain the Ultra (VI) preset, Series X pipeline preparation and existing controller shortcuts. The launcher and distribution are **1.2.7.6**. The tested engine retains build ID **1.2.7.5-light.1**. The alternate GTX engine remains VI 1.2.3.1.

## Measurements and limits

In two night camera passes near a lit palm, the detector flagged **19** transient dark blocks in this build, down from **53** in a local prototype. Rates were 9.69 and 26.44 per million sampled tiles. Severe events fell from 14 to 0 in those passes. A separate confirmation run still recorded 13 events, including one severe event. Angles vary between passes. These are sample counts, not a comparison with the previous public release.

Tested on RTX 3080 with Series X, Ultra (VI), 1080p output, DLSS Quality and frame generation off. The new build averaged 35.2 raw FPS in the measured motion windows and 36.87 in the confirmation run. Some dependency waits exceeded 8 ms. No speed increase or complete flicker fix has been established. The alternate GTX engine was not retested in gameplay.

## Installation

Close VI and back up your saves and settings. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Supply your own compatible game files. Check SHA256SUMS.txt against your downloads. Both source archives, file hashes and verification reports are attached to this release. See COPYING-NOTICES.txt for credits and license terms.

## Menyoo DX12 Trainer

Open **VI-Settings.exe → Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## فارسی

این نسخه چشمک‌زدن مربع‌های تیره را در آزمون چرخش دوربین کنار گیاه و چراغ کمتر کرد. در تکرار آزمون هنوز یک مورد شدید ثبت شد. در این نسخه بهبود نرخ فریم تأیید نشده است. موتور جایگزین GTX تغییری نکرده است.

در بخش **Quality** از فهرست **Quality preset** گزینهٔ **Ultra (VI)** را انتخاب و ذخیره کنید. این گزینه کیفیت سایهٔ محلی را روی High و ضریب تقسیم وضوح افکت لنز را روی ۱ می‌گذارد. ممکن است سایهٔ چراغ‌ها و افکت لنز کمی نرم‌تر شوند. نور حجمی، بازتاب‌ها و سایه‌های رهگیری پرتو روی Ultra می‌مانند. برای تکرار شرایط آزمون، پروفایل Series X، خروجی 1080p و DLSS Quality را جداگانه انتخاب و فریم‌جنریشن را خاموش کنید.

در اجرای مجدد، موتور می‌تواند برای انتخاب پایپ‌لاین‌های معتبر از سابقهٔ Series S همان بازی و درایور استفاده کند. در اولین اجرا پس از به‌روزرسانی، آماده‌سازی کامل ممکن است زمان ببرد.


قبل از به‌روزرسانی از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید. بستهٔ کامل را در پوشهٔ تازه استخراج کنید و راهنمای INSTALL-fa.md را بخوانید. فایل‌های بازی و خود ترینر در بسته قرار ندارند.

## ترینر اختیاری Menyoo

در موتور Current VI تب Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
