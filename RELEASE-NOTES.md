# VI v1.2.7.5 — Ultra (VI) and Series X pipeline preparation

**[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.5/VI-v1.2.7.5-Windows-NVIDIA-OFFLINE-FULL.zip)**

## Current VI

- Open **VI-Settings → Quality → Quality preset → Ultra (VI)**. This optional preset keeps Ultra settings except for **Local shadow quality** at High and **Lens flare resolution shift** at 1. These can soften local shadows and lens flares. Ray-traced shadows, reflections, water, texture detail and volumetric lighting keep their Ultra values.
- Set Series X, 1080p output, DLSS Quality and frame generation Off separately to match the test. The preset leaves those controls and existing profiles alone until you choose and save it.
- A repeat launch on Series X can use spare pipeline slots for prior Series S hints from the same title and driver. Only matching local recipes in the verified catalog qualify. VI preserves local history and dedicated groups and excludes duplicates. The first launch after upgrading can still need full preparation.

## Measurements and limits

On an RTX 3080, two 100-second city movement samples with identical graphics settings recorded **29.88 raw FPS** on v1.2.7.4 and **30.16 raw FPS** on this engine. Intervals above 50 ms fell from 23 to 1. The longest interval was 52.48 ms and the lowest five-second average was 26.4 FPS on the new engine. One incomplete frame was held back in the 20 seconds before movement. Each sample combined 40 and 60 seconds of movement, excluding capture time between sections. Traffic and camera views varied. Other routes, hardware and cache histories can differ.

The new engine was measured with the prior launcher. Both rebuilt launcher entry points reproduced the measured settings file exactly. GPU and shader suites passed 580 tests with 28 skipped. Seven additional checks passed, including two hardware submission tests. No new GTX gameplay test was performed. See runtime-verification.json.

The distribution and launcher are **1.2.7.5**. The tested engine retains its build ID **1.2.7.4-raw30.6**. The alternate GTX engine remains **1.2.3.1**.

## Installation

Close VI and back up your saves and settings. Extract the full ZIP into a fresh folder and follow INSTALL.md or INSTALL-fa.md. Supply your own compatible game files. Check SHA256SUMS.txt against your downloads. Both source archives, file hashes and verification reports are attached to this release. See COPYING-NOTICES.txt for credits and license terms.

## Menyoo DX12 Trainer

Open **VI-Settings.exe → Trainer** in Current VI. To use the optional single-player trainer, download [Menyoo DX12 v4.1.0](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) from its author. Choose **Install from ZIP** and select the original **Menyoo-DX12-v4.1.0-Windows-x64.zip** without extracting it. VI verifies the ZIP and the trainer before use. Select **Trainer ON** or **Trainer OFF** and choose **Save** or **Play**. Both launcher shortcuts use this preference.

- Open or close the menu with **F7** or hold **R1 / RB** and press **D-pad Down**.
- Navigate with the D-pad or arrow keys. Select with Cross / A / Enter. Go back with Circle / B / Backspace. Mouse support follows Menyoo settings.
- The optional trainer uses the Current VI engine. GTX compatibility mode and pipeline preparation do not load it. If the trainer check fails or other DLL or ASI plug-ins share the mods folder, VI leaves it off.
- The trainer is distributed separately by [joeplenty](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE). VI and the local ZIP import work offline. No online co-op module is installed.

## فارسی

در بخش **Quality** از فهرست **Quality preset** گزینهٔ **Ultra (VI)** را انتخاب و ذخیره کنید. این گزینه کیفیت سایهٔ محلی را روی High و ضریب تقسیم وضوح افکت لنز را روی ۱ می‌گذارد. ممکن است سایهٔ چراغ‌ها و افکت لنز کمی نرم‌تر شوند. نور حجمی، بازتاب‌ها و سایه‌های رهگیری پرتو روی Ultra می‌مانند. برای تکرار شرایط آزمون، پروفایل Series X، خروجی 1080p و DLSS Quality را جداگانه انتخاب و فریم‌جنریشن را خاموش کنید.

در اجرای مجدد، موتور می‌تواند برای انتخاب پایپ‌لاین‌های معتبر از سابقهٔ Series S همان بازی و درایور استفاده کند. در اولین اجرا پس از به‌روزرسانی، آماده‌سازی کامل ممکن است زمان ببرد.

در آزمون ۱۰۰ ثانیه‌ای حرکت در شهر روی RTX 3080، با تنظیمات تصویری یکسان میانگین فریم خام از ۲۹٫۸۸ به ۳۰٫۱۶ رسید. تعداد فاصله‌های بالای ۵۰ میلی‌ثانیه از ۲۳ به یک مورد کاهش یافت. کمترین میانگین پنج‌ثانیه‌ای ۲۶٫۴ فریم بود و یک فریم ناقص پیش از شروع حرکت نمایش داده نشد. ترافیک و زاویهٔ دوربین در دو اجرا تفاوت داشتند. این اعداد تضمین ۳۰ فریم ثابت نیستند.

قبل از به‌روزرسانی از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید. بستهٔ کامل را در پوشهٔ تازه استخراج کنید و راهنمای INSTALL-fa.md را بخوانید. فایل‌های بازی و خود ترینر در بسته قرار ندارند.

## ترینر اختیاری Menyoo

در موتور Current VI تب Trainer را در VI Settings باز کنید. فایل اصلی [Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را از صفحهٔ سازنده دریافت کنید. در تب Trainer گزینهٔ Install from ZIP را بزنید و فایل Menyoo-DX12-v4.1.0-Windows-x64.zip را بدون استخراج انتخاب کنید. نصب از روی فایل محلی آفلاین است. برای روشن یا خاموش کردن ترینر، روی Trainer ON یا Trainer OFF کلیک کنید و Save یا Play را بزنید. تنظیم برای اجرای مستقیم هم ذخیره می‌شود.

برای باز و بسته کردن منو F7 را بزنید یا R1 را نگه دارید و جهت پایین را فشار دهید. با کلیدهای جهت‌دار حرکت کنید، با ضربدر یا Enter تأیید کنید و با دایره یا Backspace برگردید. این قابلیت برای حالت تک‌نفرهٔ موتور فعلی است. نسخهٔ سازگار با GTX و آماده‌سازی کش به روال قبل اجرا می‌شوند.
