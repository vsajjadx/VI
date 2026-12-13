# VI v1.2.7.9 — DualSense speaker and VI Trainer controls

[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.9/VI-v1.2.7.9-Windows-NVIDIA-OFFLINE-FULL.zip)

## DualSense speaker

Current VI now plays supported phone effects and the optional police scanner through the DualSense speaker over Bluetooth or USB. Keep your regular Windows speakers or headphones selected. Pair the controller for Bluetooth, or use a USB data cable with the controller’s four-channel playback device enabled.

- In **VI-Settings.exe → Graphics → Frame generation → DualSense speaker**, choose **Speaker output**, **Speaker volume** and **Police scanner on speaker**. Select **Save** or **Play**.
- In game, press **F1** or **L2 + Create**. Select a speaker row just below the frame generation controls with **Enter** or **Cross**, then press **Left** or **Right**. Changes take effect while the menu is open and carry over to the next launch.
- Both switches default to **On**. Volume starts at **0 dB** and ranges from **−30 to +24 dB** in 1 dB steps. VI adjusts the controller and the audio signal together, limits loud peaks and plays a brief preview when you change the volume during a quiet moment. Game audio takes priority over the preview.
- With a DualSense connected, controller effects stay out of the main mix even when the speaker is off, a headset is plugged into the controller or the audio link is unavailable. Disconnect the last DualSense to hear them through the main output. Turn off **Police scanner on speaker** to keep the scanner in the main mix. Nearby police sounds retain their position in the world.

Bluetooth playback resumes after silence and keeps the selected volume through rumble and trigger updates. USB vibration and speaker audio have separate controls. See the [speaker guide](https://github.com/vsajjadx/VI/blob/v1.2.7.9/docs/DualSense-speaker.md) for setup and troubleshooting.

## VI Trainer

With the game in the foreground, hold **R1 / RB** and press **D-pad Down** to open or close the trainer. **F7** also works. Navigate with the **D-pad** or arrow keys, select with **Cross / A / Enter** and go back with **Circle / B / Backspace**. VI forwards DualSense input to the trainer through Windows Raw Input and keeps menu actions from reaching gameplay.

Current VI handles the default shortcut once per press. The launcher backs up the trainer settings in `bin/menyooStuff/vi-trainer-toggle-v1.ini.bak` before disabling the duplicate shortcut. Custom shortcuts and previously disabled bindings remain under trainer control.

The single-player trainer is optional. Download [Menyoo DX12 v4.1.0 from joeplenty](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0), then open **VI-Settings.exe → VI Trainer → Install from ZIP**. Select the original `Menyoo-DX12-v4.1.0-Windows-x64.zip` without extracting it. Choose **Trainer ON** or **Trainer OFF** and select **Save** or **Play**. Both launcher shortcuts use that preference. VI verifies the trainer locally and skips it during pipeline preparation, in GTX mode, on verification failure or when other DLL or ASI plug-ins share the mods folder. The import installs no online co-op module. [Menyoo license](https://github.com/joeplenty/menyoo-dx12/blob/v4.1.0/LICENSE)

## Installation

Close VI and back up your saves and settings. Check the ZIP against `SHA256SUMS.txt`, extract it into a fresh folder and follow `INSTALL.md` or `INSTALL-fa.md`. Supply your own compatible game files. The first launch may prepare pipelines again. The release includes source archives for both engines and verification reports. See `COPYING-NOTICES.txt` for credits and license terms.

## Verification and limits

In-game testing confirmed audible Bluetooth volume changes with F1 open and DualSense navigation in VI Trainer. The automated suite passed 1,011 tests and marked 38 as ignored. Three of those tests passed separately, covering F1 persistence, connection changes and live Bluetooth volume with decoded audio. USB playback was checked in software. A listening test on a physical USB controller is still pending.

This release retains the GTX 1.2.3.1 compatibility engine. The [v1.2.7.8 frame pacing results](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.8) describe the previous build. We did not repeat that benchmark for v1.2.7.9. World entry can still pause, and transient dark tiles remain visible in some scenes.

## فارسی

[دریافت بستهٔ کامل VI نسخهٔ ۱.۲.۷.۹ برای ویندوز ۶۴ بیتی و کارت‌های NVIDIA](https://github.com/vsajjadx/VI/releases/download/v1.2.7.9/VI-v1.2.7.9-Windows-NVIDIA-OFFLINE-FULL.zip)

### صدای دوال‌سنس

در موتور **Current VI** صدای مخصوص دسته، مثل صدای کلیدهای گوشی داخل بازی، از بلندگوی دوال‌سنس پخش می‌شود. اتصال بلوتوث و کابل USB پشتیبانی می‌شوند. خروجی پیش‌فرض ویندوز را روی بلندگو یا هدفون همیشگی خودتان نگه دارید.

- در **VI-Settings**، از تب **Graphics** به بخش **Frame generation** و سپس **DualSense speaker** بروید. می‌توانید بلندگوی دسته و بی‌سیم پلیس را جداگانه روشن یا خاموش کنید.
- در بازی **F1** یا **L2 + Create** را بزنید. زیر تنظیمات فریم جنریشن، روی **Speaker volume** ضربدر یا Enter بزنید و با جهت چپ و راست صدا را تغییر دهید. صدا همان لحظه تغییر می‌کند و برای اجرای بعدی ذخیره می‌شود.
- بازهٔ تنظیم از منفی ۳۰ تا مثبت ۲۴ دسی‌بل است. وقتی دسته ساکت باشد، هنگام تغییر بلندی صدا یک نت کوتاه می‌شنوید. با شروع صدای بازی، پخش نت متوقف می‌شود. پس از سکوت و هنگام لرزش دسته هم بلندی صدا حفظ می‌شود.
- تا وقتی دوال‌سنس وصل است، صداهای مخصوص آن از بلندگوهای ویندوز پخش نمی‌شوند. خاموش کردن بلندگوی دسته این صداها را بی‌صدا می‌کند. با قطع آخرین دوال‌سنس، صداها به خروجی اصلی برمی‌گردند. اگر **Police scanner on speaker** را خاموش کنید، بی‌سیم پلیس از خروجی اصلی پخش می‌شود.

### کنترل VI Trainer

با **R1 و جهت پایین** یا **F7** منو را باز و بسته کنید. با جهت‌ها حرکت کنید، با ضربدر انتخاب کنید و با دایره برگردید. وقتی منو باز است، دکمه‌های پیمایش به خود بازی منتقل نمی‌شوند. VI از تنظیمات میان‌بر پیش‌فرض نسخهٔ پشتیبان می‌گیرد و میان‌بر تکراری را غیرفعال می‌کند. میان‌برهای سفارشی شما حفظ می‌شوند.

ترینر برای بازی تک‌نفره در **Current VI** اختیاری است. اگر آن را نصب نکرده‌اید، [آرشیو اصلی Menyoo DX12 نسخهٔ ۴.۱.۰](https://github.com/joeplenty/menyoo-dx12/releases/tag/v4.1.0) را دریافت کنید. در تب **VI Trainer** روی **Install from ZIP** بزنید، فایل ZIP را بدون استخراج انتخاب کنید و با **Trainer ON** و سپس **Save** یا **Play** فعالش کنید.

### نصب و نتیجهٔ آزمایش

پیش از به‌روزرسانی، بازی و لانچر را ببندید و از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید. بسته را در پوشه‌ای تازه استخراج کنید و راهنمای **INSTALL-fa.md** را بخوانید. فایل‌های بازی و خود Menyoo جداگانه تهیه می‌شوند. موتور سازگار با GTX تغییری نکرده است.

تغییر آنی صدا روی دوال‌سنس بلوتوثی و کنترل منوی ترینر در بازی تأیید شد. مسیر USB در آزمون نرم‌افزاری بررسی شد و تست شنیداری با کابل انجام نشده است.
