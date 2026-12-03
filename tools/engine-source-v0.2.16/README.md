# VI DX12 engine source for v0.2.16

The source for this release consists of the published v0.2.15.1 engine source and the changes in this kit. The kit reconstructs all 316 files, including the existing water-compiler sources, Cargo lockfiles, format tables and license notices. The engine is licensed under GPL-3.0. See LICENSE and the reconstructed source for notices and the format-table exception.

## Windows build

1. Extract this kit. Install Python 3.11 or later, Rustup, the Visual Studio x64 C++ tools and Windows SDK 10.0.26100.0. Open the x64 Developer PowerShell in the extracted kit.
2. Run the following commands. The first command downloads the previous public source archive, verifies its SHA-256, applies the source edits and verifies the entire result before placing it in a new directory.

```powershell
python prepare.py --output .\engine
.\build.ps1 -Source .\engine
```

For offline reconstruction, save the [v0.2.15.1 engine source archive](https://github.com/vsajjadx/VI/releases/download/v0.2.15.1/VI-Engine-Source.zip) beforehand. Pass its path with `python prepare.py --base ..\previous\VI-Engine-Source.zip --output .\engine`. An offline Cargo build also needs the Rust toolchain and the dependencies listed in Cargo.lock already installed.

The default executable is `engine\target\x86_64-pc-windows-msvc\release\victory.exe`. The build script targets Intel Alder Lake. Its default build uses the same source, release options and SDK compiler without a private PGO training profile. The measured executable used profile-guided optimization and was renamed to `VI-Engine.exe` during packaging. Supply your own LLVM profile with `-Profile <file.profdata>` to enable PGO. Rebuilding without the original training input can change the binary and its performance. Pass `-Dxc` to select an alternate SDK compiler.

The source tree SHA-256 is `7af684f9c934a9845e0054f9017191e0dc73d65536c491ae628499a04459076a`. For each path in sorted order, the tree hash takes its UTF-8 bytes, a zero byte and the raw SHA-256 of that file. The published engine SHA-256 is `f8869080e6a5f80fe685e04c8d6ae3cf6605cd22c731cc84c82df021b9ad54ef`.

## ساخت در ویندوز

این بسته سورس نسخهٔ ۰٫۲٫۱۵٫۱ و تغییرات همین نسخه را کنار هم قرار می‌دهد و تمام ۳۱۶ فایل را بررسی می‌کند. ابتدا Python 3.11 یا جدیدتر، Rustup، ابزارهای ++C ویژوال استودیو برای x64 و Windows SDK 10.0.26100.0 را نصب کنید. در پوشهٔ بسته، x64 Developer PowerShell را باز کنید و دو دستور بالا را اجرا کنید. فایل اجرایی در مسیر نوشته‌شده در بخش انگلیسی ساخته می‌شود.

برای بازسازی آفلاین سورس، فایل سورس نسخهٔ قبلی را به گزینهٔ `--base` بدهید. برای ساخت آفلاین موتور نیز وابستگی‌های Rust باید از قبل نصب شده باشند. فایل اجرایی ریلیز با پروفایل بهینه‌سازیِ ثبت‌شده روی سیستم آزمایش ساخته شده است. این پروفایل در بسته نیست. ساخت عادی همان سورس را کامپایل می‌کند و ممکن است سرعت و هش فایل حاصل فرق کند.
