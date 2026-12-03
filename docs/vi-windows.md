# VI for Windows

Extract the complete VI archive beside your own title executable. **GTA-VI.exe** starts the game using saved choices. **VI-Settings.exe** opens a normal desktop window with the console profile, resolution, upscaling, frame generation, frame cap and startup controls. The game opens fullscreen.

Use **Compile shaders** to scan the title without starting it. **Deep warm-up** also prepares the recorded pipelines and the host pipeline library. Both actions keep compatible results. Both launch entries automatically run the shader and deep pipeline preparation before the first compatible play. They reuse the completed results afterward while the engine, title, display driver, settings and cache are compatible. The launcher keeps existing cache locations and selects the default automatically. **Refresh preparation** rechecks the prep using the existing cache. On a build that needs its first-play warm-up, VI enters the 3D scene once and restarts the engine in the background without opening a command window. The completion marker lets later runs start ready.

VI migrates existing engine launch options and uses the existing runtime home, saves and caches when it detects an existing VIsion installation. Driver pipeline preparation can run once when the engine moves to its new path. A fresh installation uses the VI-Cache folder next to the game.

The Windows package includes the compatibility engine and the two VI launch entries. Graphics SDKs are obtained separately with the engine's original download commands when required. For v0.2.16, press Play or Compile shaders once to activate the packaged engine. If you also need the Microsoft Agility runtime from your previous installation, run the following from the package folder.

    .\VI-Runtime\VI-Engine.exe get-d3d12

The compatibility engine comes from VIctory-Neo by KyleS98 and contributors, revision d0cc1c46af043d8731346be1ceccadd5ad75da8c, via Project VIsion 0.1.1 and its engine changes. The engine is under GPL-3.0-or-later. The game uses the same VI icon as the launcher and hides the pointer over the active fullscreen client. Closing the game window runs the title shutdown routine and ends the process. F10 toggles the rendered FPS counter and also shows the measured output rate when frame generation is presenting extra frames.

The **VI-Engine-Source.zip** asset beside the Windows download provides the corresponding engine source. For v0.2.16, follow the instructions in the kit to reconstruct the tree from the verified v0.2.15.1 source archive and the included changes. The resulting tree includes the Cargo lockfile and build scripts. The [v0.2.1 engine patch](vi-engine-v0.2.1.patch.txt) records the changes from the v0.2.0 corresponding source. The [capture and F1 patch](https://github.com/vsajjadx/VI/blob/v0.2.6/docs/vi-engine-capture-f1.patch.txt) records the v0.2.6 changes. The [720p and input patch](https://github.com/vsajjadx/VI/blob/v0.2.7/docs/vi-engine-720p-input.patch.txt) records the changes in v0.2.7. The [v0.2.8 input patch](vi-engine-v0.2.8-keyboard.patch.txt) applies to the v0.2.7 engine source.

The [v0.2.9 controller binding and 720p frame-generation patch](vi-engine-v0.2.9-input-fg.patch.txt) applies to the v0.2.8 engine source.
The [v0.2.10 launch fix](vi-engine-v0.2.10-startup.patch.txt) applies to the v0.2.9 engine source. Both Windows launch entries prevent optional console prompts from holding the game at startup. Existing engine settings saved as UTF-8 with a leading BOM are read in full.

The [v0.2.12 texture-pool patch](vi-engine-v0.2.12-texture-pools.patch.txt) applies to the v0.2.11 engine source. Both launch entries put textures that the driver can place at 4 KiB alignment in separate GPU heaps. During the return-to-house test, most textures were ready on arrival and some still appeared black.

The [v0.2.13 engine patch](vi-engine-v0.2.13-presentation.patch.txt) applies to the v0.2.12 engine source. It keeps adjacent texture views alive, reads the texture heap count without taking both pool locks, and names the game window **VI**. The first-play restart is limited to a game that actually uses a DLSS Frame Generation swap chain. A run prepared with FSR can switch it with **F2** in the same window.

## Input and display

In Series S, select **720p** for a 1280×720 output. VI scales the scene and interface on the GPU and keeps the original game UI layout. With **DLSS Quality**, **Balanced** or **Performance**, use **Frame generation** and **Prepare frame generation for F2** on supported hardware.

**Mouse and Keyboard** is on by default for a fresh installation. Each control in its VI Settings tab has three binding slots. Click a slot to assign or replace a keyboard key or mouse button. Click a control on the diagram to open its first empty slot, or its first binding when all three slots are filled. A connected XInput controller highlights active controls on the diagram. Set **Look sensitivity** and **Aim sensitivity** independently. Choose **Save settings** or **Play** to apply the changes to both launch entries. **Restore defaults** resets the bindings and sensitivities.

The default bindings are **WASD** to move, either **Shift** key to sprint (L3), and **Space** to jump. Scroll to open the weapon wheel and scroll again to move between slots. With the wheel open, right click cycles weapons within the current slot (D-pad Right), middle click presses RB, and left click confirms. With the wheel closed, right click aims (L2) and left click fires (R2). While driving, hold Left Alt to make left click send R1 and disable both mouse triggers.

## Low-light interiors

Both launch entries enable the tuned indirect-light fill. It makes the furnishings and surfaces easier to see in the tested house with the bedroom light off. To opt out, close VI Settings and set `NightFill` to `false` in `%APPDATA%\VI\runtime-launcher.json` after saving the initial settings.

## In-game keys and render capture

**F1** opens the in-game settings. **F2** toggles the frame-generation backend
that was prepared for this run. If Frame Generation starts off, enable
**Prepare frame generation for F2** before starting the game to use the hotkey.
Preparing a backend reserves video memory even while frame generation is off.

Open the **DEBUG** tab in VI Settings, choose **Render diagnostics** and press **F12** in each scene.
VI saves the image and any available render-operation notes in **Documents > VI Captures**.
For a full replayable `.rdc`, use **RenderDoc capture** with 64-bit RenderDoc
installed. Full capture needs several gigabytes of additional available memory.
Use **Open logs** in the same tab to view the runtime logs.
Keep capture files outside the source repository.

## راهنمای اجرا

۱. فایل **VI-Windows-x64.zip** را کنار فایل بازی خودتان، **game_scarlett_master.exe**، استخراج کنید. پوشهٔ **VI-Runtime** باید کنار فایل‌های اجرا بماند.

۲. برای اجرای مستقیم، **GTA-VI.exe** را باز کنید. **VI-Settings.exe** تنظیمات را در پنجرهٔ عادی باز می‌کند. پس از تغییر تنظیمات، **Save settings** یا **Play** را بزنید تا هر دو فایل از همان پروفایل استفاده کنند. خود بازی تمام‌صفحه باز می‌شود.

۳. در اولین اجرا VI به‌صورت خودکار کش شیدرها و **Deep warm-up** پایپ‌لاین‌ها را آماده می‌کند. این مرحله ممکن است طول بکشد. کش و نتیجهٔ تکمیل‌شده ذخیره می‌شوند و تا وقتی سازگار باشند در اجراهای بعدی به‌کار می‌روند. دکمهٔ **Deep warm-up** در تنظیمات همان آماده‌سازی را بدون باز کردن بازی اجرا می‌کند.

۴. برای دیدن FPS خام، **Frame generation** را روی **Off** بگذارید. در بازی **F10** شمارنده را روشن و خاموش می‌کند. وقتی فریم‌جنریشن فریم اضافه ارائه کند، نرخ خروجی هم نمایش داده می‌شود. **F1** منوی تنظیمات را باز می‌کند. **F2** فریم‌جنریشن آماده را قطع و وصل می‌کند. اگر بازی را با فریم‌جنریشن خاموش شروع می‌کنید، پیش از اجرا **Prepare frame generation for F2** را فعال کنید. این گزینه برای آماده نگه داشتن تولید فریم از حافظهٔ کارت استفاده می‌کند.

برای خروجی ۱۲۸۰×۷۲۰، پروفایل **Series S** و گزینهٔ **720p** را انتخاب کنید. چیدمان رابط داخلی بازی حفظ می‌شود. روی سخت‌افزار سازگار و با **DLSS Quality**، **Balanced** یا **Performance**، گزینه‌های **Frame generation** و **Prepare frame generation for F2** در دسترس‌اند.

در نصب تازه، **Mouse and Keyboard** به‌صورت پیش‌فرض روشن است. هر کنترل در این تب سه جای نگاشت دارد. روی هر جای خالی یا پُر کلیک کنید تا کلید کیبورد یا دکمهٔ ماوس آن را تعیین کنید. با کلیک روی خود تصویر، اولین جای خالی باز می‌شود. اگر هر سه پُر باشند، جای اول باز می‌شود. هنگام استفاده از دستهٔ سازگار با XInput، کنترل‌های فعال روی تصویر روشن می‌شوند. حساسیت حرکت و نشانه‌گیری جداگانه تنظیم می‌شود. برای اعمال در هر دو فایل اجرا، **Save settings** یا **Play** را بزنید. **Restore defaults** نگاشت‌ها و حساسیت را به پیش‌فرض برمی‌گرداند.

با تنظیم پیش‌فرض، با **WASD** حرکت کنید، با **Shift چپ یا راست** بدوید (L3) و با **Space** بپرید. با چرخ ماوس منوی سلاح را باز کنید و دوباره بچرخانید تا بین خانه‌های منو جابه‌جا شوید. در منوی باز، کلیک راست (D-pad Right) بین سلاح‌های همان خانه جابه‌جا می‌شود، فشار دکمهٔ وسط ماوس RB را می‌زند و کلیک چپ انتخاب را تأیید می‌کند. وقتی منو بسته است، کلیک راست برای نشانه‌گیری (L2) و کلیک چپ برای شلیک (R2) است. موقع رانندگی Alt چپ را نگه دارید تا کلیک چپ R1 را بزند و هیچ‌یک از دو دکمهٔ ماوس L2 یا R2 را فعال نکند.

اگر موتور به آماده‌سازی یک‌بارهٔ داخل صحنهٔ سه‌بعدی نیاز داشته باشد، خودش اجرای دوم را بدون پنجرهٔ فرمان آغاز می‌کند.

جبران نور غیرمستقیم در هر دو فایل اجرا فعال است. این تنظیم باعث می‌شود با چراغ اتاق خاموش، بافت‌ها در خانهٔ آزمایش‌شده واضح‌تر باشند. برای غیرفعال کردن، یک بار تنظیمات را ذخیره کنید، لانچر را ببندید و مقدار `NightFill` را در فایل `%APPDATA%\VI\runtime-launcher.json` روی `false` بگذارید.

حساسیت پیش‌فرض ماوس بالاتر است و حرکت‌های سریع تا فریم بعد بیشتر حفظ می‌شوند.

برای ثبت سبک، در تب **DEBUG** گزینهٔ **Render diagnostics** را بزنید و در هر صحنه **F12** را فشار دهید. تصویر و یادداشت‌های موجود از عملیات رندر در **Documents > VI Captures** ذخیره می‌شوند. گزینهٔ **RenderDoc capture** در همان تب با RenderDoc نسخهٔ ۶۴ بیتی فایل کامل `.rdc` می‌سازد و به چند گیگابایت حافظهٔ آزاد اضافی نیاز دارد. **Open logs** هم پوشهٔ لاگ‌های موتور را باز می‌کند.

## Building the package

Build the engine from that source with the pinned Rust toolchain, using the same profile and feature set as the release.

    cargo build --locked --profile diag -p victory --features diagnostics

Pass the resulting executable and corresponding source to the VI packaging script.

    .\scripts\launcher\Build-ViPackage.ps1 -Engine <victory.exe> -EngineSource <engine-source-directory> -Output <new-directory>

The two launch entries are compiled from the same C# launcher and runtime sources with the Windows .NET Framework compiler. The release uses the original Settings icon for both launch entries and the running game. Pass the release's `VI-Runtime\VI.ico` to `-IconFile` when repackaging the same artwork.

## Alder Lake DX12 package

This package targets Intel Alder Lake, family 6, model 151. To use the measured profile, select Series S, 1080p output, DLSS Quality and Frame generation Off, then turn off Prepare frame generation for F2. Both launch entries use the saved settings. On the tested i7-12700K the four command-list workers use its performance cores.

On an RTX 3080 and i7-12700K with 720p internal rendering, a prepared shader cache and completed deep warm-up, one 309-frame movement sample averaged **24.04 native FPS**. A repeat with the same settings averaged **24.43 FPS** over 313 frames. With the same engine and unrestricted list workers the reference averaged **23.80 FPS**. The 95th-percentile frame time went from 59.08 to 59.59 ms and the slowest movement frame went from 78.58 to 82.32 ms. Results vary with the scene.

For this engine source, set `VI_CARD_COMPARE_WAVE_DXC` to the Windows SDK `dxc.exe` and build `cargo build --locked --release -p victory --target x86_64-pc-windows-msvc` with `RUSTFLAGS` set to `-C target-cpu=alderlake`. The measured binary also used LLVM profile-guided optimization from a local run. To use a local profile, append `-C profile-use=<path to your merged profile>` to `RUSTFLAGS`. Use `-AlderLakeDx12 -Native2404 -Version 0.2.16` to package the distributed executable with both v0.2.16 launch entries. For a locally recompiled executable, use `-AlderLakeDx12`; the measured package mode checks the exact distributed engine.
