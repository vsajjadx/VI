# VI 1.2.7.0-local

The **Current VI** entry runs the upgraded native renderer through the VI launcher. **Auto** and **GTX** remain in the engine menu. GTX uses the same bundled 1.2.3.1 Strict runtime and its own save and cache paths.

## Startup and controls

- Play validates the managed files and prepares the recorded and observed startup pipelines. Window handoff requires a successful readiness receipt, completed cache writes and the launcher acknowledgment.
- Prepare / verify cache uses the same pipeline checks with isolated title data.
- After a full successful preparation, Play can reuse a matching local receipt. The renderer verifies the pipelines it needs for the opening frames on the active D3D12 device. A changed engine, graphics profile, driver, or invalidated prepared cache triggers full preparation.
- The preparation window shows pipeline progress and system CPU and RAM load beside the VI logo.
- Current VI uses cache-native-v2 and the existing title save directory.
- F1 opens VI settings. F2 toggles configured frame generation. F3 controls mouse capture. F6 controls the camera. F9 and F10 control the VI performance display.
- In SDR, FSR 2× uses VI's existing shadPS4-derived FSR 3.1.6 implementation, including its scene-cut handling and separate interface composition.
- After startup, eligible late graphics pipelines share an 8 ms wait budget per rendered frame. If the limit is reached, the compile continues in the background and subsequent draws use the compiled pipeline. Dependent rendering passes keep their required synchronization.
- Gameplay compiler jobs run at lower priority. On hybrid CPUs, Windows can prefer efficiency cores. Preparation uses the normal worker pool.
- Series S runs DLAA and FSR Native selections in Quality mode and retains the saved choice. The local Current VI build targets Windows x64-v3.

Runtime checks and measured observations are recorded in runtime-verification.json.

## Source

The Current VI engine includes the renderer from [VODKA v0.4.15](https://github.com/skuza-oss/vodka/tree/v0.4.15) and the validated local-title layout. Original source and contributor notices are retained under the GPL and the accompanying component licenses.

## فارسی

موتور جدید از گزینهٔ **Current VI** و همان لانچر اجرا می‌شود. Play قبل از نمایش بازی، پایپ‌لاین‌های شروع و نوشتن کش روی دیسک را بررسی می‌کند. مسیر کش موتور جدید **cache-native-v2** است و تنظیمات و سیوها از مسیر قبلی خوانده می‌شوند.
