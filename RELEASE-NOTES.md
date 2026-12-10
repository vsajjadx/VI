# Vi 1.2.6.5-rc.2 · Automatic engine selection

Auto is the default in **VI Settings → System → Game Profile → Engine runtime**. The Play and Prepare buttons use the same choice. The manual option for Vi 1.2.3.1 is labeled **GTX**.

- Auto uses **Current Vi** on a GPU with the required DXR capability. It also starts with Current Vi when the launcher's probe cannot establish the adapter capability.
- For a single NVIDIA adapter that reports a DXR tier below 1.1, Auto selects **GTX**, the bundled **Vi 1.2.3.1 Full NVIDIA (Strict Pipeline Preparation)**, when the current runtime needs inline ray queries. The older engine uses Series S and its own settings, saves and shader cache.
- Settings and the preparation window show the GPU model and dedicated VRAM.
- Startup reports distinguish failed pipelines from pending work and identify Windows error 225 when access to a file is blocked.
- The package contains the native engine from v1.2.6.4 and the engine, graphics libraries and shaders from the published v1.2.3.1 release. Each engine has a corresponding source archive.

## Verification

The launcher tests cover automatic routing, old settings migration, save isolation, strict pipeline receipts and existing scheduler options. Auto selected Current Vi with the bundled Agility SDK on RTX 3080. Selection of the older engine was verified with simulated GTX capabilities. A complete run and image quality on a physical GTX remain unverified. If a launch uses the older package's inline ray-query shaders, those shaders still require DXR 1.1.

## Download

Extract the Windows NVIDIA Offline FULL ZIP into the Vi application folder. Keep your own game files, saves, settings and caches. The package includes the application and its two runtimes. See INSTALL.md and INSTALL-fa.md for details.

## فارسی

در این انتشار آزمایشی، **Auto** پیش‌فرض لانچر است. روی کارت NVIDIA که DXR پایین‌تر از 1.1 گزارش می‌کند، اگر موتور فعلی به RayQuery نیاز داشته باشد، لانچر گزینهٔ **GTX** را انتخاب می‌کند و نسخهٔ **1.2.3.1 Full NVIDIA (Strict)** را اجرا می‌کند. مدل کارت و ظرفیت VRAM در تنظیمات و پنجرهٔ آماده‌سازی نمایش داده می‌شوند. مسیر موتور فعلی روی RTX 3080 تأیید شد و انتخاب نسخهٔ قدیمی با شبیه‌سازی قابلیت GTX آزموده شد. تأیید بازی و تصویر روی GTX واقعی باقی مانده است.
