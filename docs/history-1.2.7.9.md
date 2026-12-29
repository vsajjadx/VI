# VI v1.2.7.9 — DualSense speaker, VI Trainer and game compatibility

[Download the full Windows x64 NVIDIA package](https://github.com/vsajjadx/VI/releases/download/v1.2.7.9/VI-v1.2.7.9-Windows-NVIDIA-OFFLINE-FULL.zip)

## Game compatibility

Both Current VI and GTX can now recognize compatible **Xbox Series 1.0.2.1** files with different BLAKE3 hashes. Choose your usual `game_scarlett_master.exe` in VI Settings. No manual hash entry or file modification is needed. The engines check the image layout and the required functions before selecting their tables. The actual file identity still separates caches. A new copy may need fresh pipeline preparation.

A genuinely different layout or missing required code remains unsupported. A damaged VI runtime or trainer still fails its own integrity check. The GTX engine continues to use Series S and strict pipeline preparation. Optional features such as keyboard driving and camera auto-centering still require a separately verified game build.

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

The native engine reached the Player screen with a different file hash in an isolated test. We used a copy of the same executable with trailing metadata, so this test does not establish compatibility with every distribution. Tests also checked changes to the PE header, separate cache identities, and rejection of incompatible code. The native suite passed 1,013 tests, with 39 marked as ignored. Four of those passed separately, including live gain, persistence, reconnection and title layout tests. Three GTX compatibility tests passed separately.

Bluetooth volume changes and DualSense trainer navigation were confirmed in game before the layout change. The final build passed the speaker and trainer regression tests. USB audio was checked in software. A listening test on a physical USB controller is still pending.

The [v1.2.7.8 frame pacing results](https://github.com/vsajjadx/VI/releases/tag/v1.2.7.8) describe the previous build. We did not repeat that benchmark for v1.2.7.9. World entry can still pause, and transient dark tiles remain visible in some scenes.

## فارسی

[دریافت بستهٔ کامل VI نسخهٔ ۱.۲.۷.۹ برای ویندوز ۶۴ بیتی و کارت‌های NVIDIA](https://github.com/vsajjadx/VI/releases/download/v1.2.7.9/VI-v1.2.7.9-Windows-NVIDIA-OFFLINE-FULL.zip)

### سازگاری فایل بازی

موتور اصلی و موتور **GTX** اکنون فایل‌های سازگار **Xbox Series 1.0.2.1** را حتی با هش متفاوت می‌شناسند. فایل `game_scarlett_master.exe` را مثل قبل در تنظیمات انتخاب کنید. لازم نیست هش را وارد کنید یا فایل را تغییر دهید. موتور ساختار فایل و توابع ضروری را بررسی می‌کند. هر فایل کش جداگانه دارد و اولین اجرا ممکن است به آماده‌سازی مجدد پایپ‌لاین‌ها نیاز داشته باشد.

این تغییر نسخه‌هایی با چیدمان ناسازگار یا توابع ضروری ناقص را پوشش نمی‌دهد. بررسی سلامت فایل‌های VI و ترینر همچنان فعال است. موتور **GTX** با پروفایل Series S و آماده‌سازی کامل پایپ‌لاین‌ها اجرا می‌شود. برخی امکانات اختیاری مثل رانندگی با کیبورد و بازگشت خودکار دوربین به مرکز فقط برای فایل‌هایی فعال می‌شوند که جداگانه برای این امکانات تأیید شده‌اند.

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

پیش از به‌روزرسانی، بازی و لانچر را ببندید و از ذخیره‌ها و تنظیمات خود پشتیبان بگیرید. بسته را در پوشه‌ای تازه استخراج کنید و راهنمای **INSTALL-fa.md** را بخوانید. فایل‌های بازی و خود Menyoo جداگانه تهیه می‌شوند.

در آزمایش جداگانه، موتور اصلی با یک کپی از همان فایل بازی که اطلاعات انتهای آن و در نتیجه هش تغییر کرده بود، به صفحهٔ Player رسید. تغییر لحظه‌ای صدا روی بلوتوث و کنترل منوی ترینر پیش از اصلاح سازگاری در بازی تأیید شد و آزمون‌های نرم‌افزاری در بیلد نهایی هم گذشتند. مسیر USB در آزمون نرم‌افزاری بررسی شد و تست شنیداری با کابل انجام نشده است.
