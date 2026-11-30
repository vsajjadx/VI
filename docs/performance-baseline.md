# 1080p house performance baseline

The baseline uses the Windows x64 runtime from v0.1.1 (586a66d).
The release ZIP has SHA-256 086d5a2aa63a30699de47173bec9e36b277071e8a37c6fa1eccb8fadcf57e5b4.

The test used an RTX 3080, a Core i7-12700K, and a warm shader cache.
Series S rendered at 1280 × 720 with DLSS Quality and output at 1920 × 1080.
FSR frame generation was set to 2×, VSync was enabled, and Reflex was set to Boost.

The walk started on the porch and continued through the sliding door into the
living room. Floor, walls, and furniture were visible on entry. The sampled views
showed no obvious missing textures or flicker.

| Segment | Mean base FPS | Range of logged samples |
| --- | ---: | ---: |
| Porch | 14.52 | 13.7–15.3 |
| Doorway | 14.34 | 12.2–17.0 |
| Living room | 16.86 | 15.8–17.9 |

A separate 6.5-second window during interior movement averaged 34.7 displayed
FPS with frame generation active. PresentMon registered a longest display
interval of 1,000 ms in that window.

An earlier build averaged 14.81 base FPS in 109 samples with a similar range
of draw counts and no pending pipelines. This baseline averaged 15.06 in 24
samples under the same filter, with a lower average draw count. Camera
position varied, so the numbers establish a reference range.

## Experimental relay readback

Use `--set VI_RELAY_SPARSE_GATHER=1` with the experimental runtime. The stable
release stays at the baseline. The option changes the CPU search for pieces
that need readback and retains the same GPU comparisons, pieces and merge order.

A 24-second timed path from the same save used the same keyboard sequence and
graphics settings in both runs. Each trace started about 30 seconds after the
first upscale. In the pair with zero pending pipelines, four sampled base FPS
averages per run gave 15.73 for stock and 16.60 for sparse readback. PresentMon
measured 24.90 and 27.62 displayed FPS with frame generation active. The 95th
percentile display interval went from 66.64 to 50.04 ms. Intervals above 51 ms
fell from 36 to 19. Above the exact 50 ms boundary they rose from 71 to 85.
Intervals above 100 ms fell from five to three. The longest experimental
interval was 1,317 ms.

The CPU time to choose pieces averaged 1.34 ms in stock and 0.51 ms in the
experiment across 22 samples each. The sampled interior retained visible floor,
walls and furniture. Camera position varied slightly with frame timing. An
earlier experimental pass had hundreds of pending pipelines and lower base
FPS. The result applies to the warm run and needs broader gameplay coverage.

## Reduced gameplay logging

Keep `VI_RELAY_SPARSE_GATHER=1` and use
`VI_LOG=warn,vi_hle::modules::gameinput=info,vi_hle::modules::fidelityfx=info`.
This retains warnings and the input and upscaler status while removing
the high-frequency renderer diagnostics from the play session.

The same runtime binary, save, graphics settings, and keyboard path produced
32.21 displayed FPS with FSR 2× over a 24-second capture, up from 27.62.
The longest display interval was 116.70 ms (previously 1,316.67 ms).
The 95th percentile was about 50 ms in both runs. The sampled room retained
its visible floor, walls, lighting, furniture, and character detail.
Full-route base FPS was unavailable with the reduced log filter.
The result comes from one short comparison on the RTX 3080 system.

A follow-up test enabled VI_PLACED_ORDER on top of the reduced-logging profile.
It averaged 31.22 displayed FPS with a longest interval of 183.33 ms and three
intervals above 100 ms. The reduced-logging profile alone remains the better
measured baseline for further work on this route.

## Follow-up trials

The quieter 32.21 displayed FPS profile is the reference for the following
24-second runs, with FSR 2× and the same scripted house route.

- Moving submission to a worker (`VI_SEND_THREAD=1`) measured 32.16 displayed
  FPS. The two runs both had a 50 ms 95th-percentile display interval.
- Packing small budget buffers (`VI_BUDGET_PACK=1`) measured 32.59 and 30.96
  displayed FPS in two runs. The latter had no intervals above 100 ms.
  The FPS increase did not repeat.
- An experimental fill-only planner handled about 114 fills per frame.
  The pass measured 27.07 displayed FPS while it still had pending shaders.
- Reserving a 1,152 MiB upload buffer took 65.43 ms on the startup worker.
  The scene used only 845 MiB, which fit within the 960 MiB reference reserve.
  That fresh build measured 27.11 displayed FPS and showed an incomplete
  character in the sampled view.

## Windows package

The House Readback package uses the tested runtime binary. VI.exe and
VI-Settings.exe Play select the reduced-logging readback profile with
Series S, 1080p, DLSS Quality, FSR 2x, VSync, Reflex Boost, borderless
fullscreen, and first-scene graphics prioritization. It uses SDR, an
uncapped frame setting, and native ray tracing off.

## House Load Preparation

The same 1080p profile uses batched buffer backing during load. The worker
prepares empty host and card buffers at the sizes the title registers. The
first ordered refresh still copies the title's bytes. Buffer preparation
starts fresh in each process.

One 24-second PresentMon run on the same RTX 3080 system averaged 34.46
displayed FPS with a warm shader cache and FSR 2×. The longest display
interval in that route was 83.39 ms. The movement subset averaged 33.74
displayed FPS. The run also had a 1.466-second pause at first scene entry,
before the 24-second window. These observations are from the performance
build before the launcher and icon packaging changes.

Both launcher entry points select the tuned profile with the same graphics
settings listed above. The release leaves diagnostic stall tracing off and
uses the user's normal audio settings.

## House clock-keeping comparison

The corrected Multi FG runtime was tested in the FSR 2× mode on the same
RTX 3080. The two 24-second PresentMon runs used the same save, scripted
inputs, warm cache, and Series S 720p to 1080p DLSS Quality profile. They
varied only `VI_CARD_AWAKE`, which controls the runtime's clock-keeping
compute workload. Both recordings stayed in the foreground.

The tested local runtime SHA-256 is
`2cac42fd429ae98cac5f3dcc44eaaf8c92338a3b80ae73d7be9e230199a99c24`.

| Clock-keeping compute | Mean displayed FPS | 95th percentile display interval | Longest interval |
| --- | ---: | ---: | ---: |
| Enabled | 33.98 | 50.03 ms | 99.99 ms |
| Disabled | 36.40 | 33.44 ms | 83.37 ms |

With clock-keeping disabled, the 2–18 second movement window averaged
35.19 displayed FPS. The sampled interior retained visible textures,
lighting and geometry. The figures describe displayed frames with FSR
active. The quiet log did not record the title's base FPS.

## House loading worker trials

The DirectStorage queue and the descriptor workers contend for CPU time
at scene entry. Following the GDK guidance to keep the loading stages fed
without oversubscribing the workers, one trial used eight view workers
and capped DirectStorage at twelve on the twenty-thread test host. Both
settings change scheduling while keeping asset copies, decompression,
and status ordering the same.

On the same twenty-thread test system the quiet 24-second route went from
36.40 to 36.87 displayed FPS with FSR 2×. The 2–18 second movement window
went from 35.19 to 36.06. The longest display interval was 83.35 ms and
the sampled view retained the same lighting, geometry, and visible textures.

With storage statistics and stall tracing enabled for both runs, the
longest title-present gap in the first five seconds after the first
upscale fell from 1,155 to 1,076 ms. The route with tracing went from
35.40 to 36.17 displayed FPS. These are short runs of one scene with a
warm cache.

The quiet repeat from the installed runtime scored 36.17 displayed FPS.
Running the package beside the test title scored 36.03 with the sampled
scene intact. Both fell below the 36.40 baseline. Running the same
executable bytes from a separate drive also reproduced incomplete
textures and scored 30.36.

Increasing the refresh worker count from four to six in the same trial
measured 35.84 displayed FPS with tracing, down from 36.17 with four.
The installed profile stayed at 36.40 displayed FPS after these trials.

## Earlier CodGard baseline

The installed runtime on November 30 uses the Series S profile at 720p
rendering and 1080p output with DLSS Quality and FSR 2×. The local
settings enable `VI_AMBIENT_RECOVER=1`, `VI_RETIRE_SHARDS=1`, and
`VI_DSTORAGE_CLOSE_RESULTS=1`. The local profile also opts in to
`VI_TEXTURE_WRITE_SUMMARY=1` and `VI_BCPACK_REUSE_RECORDS=1`.

The installed runtime SHA-256 is
`f939a3e51552f8ea58a0209de940ac5fe7e9e6e2f42626b803255455d96a58f0`.

The selected configuration rendered the character and environment in a
stationary exterior view at the house. In a 16-second PresentMon
capture starting 55 seconds after the first upscale, it averaged 17.70
rendered FPS and 35.03 displayed FPS. The 95th percentile display
interval was 49.96 ms and the longest was 233.36 ms.
This window used a copy of the installed warm cache, with diagnostic
storage statistics and retirement lock timing enabled.

With both additional switches unset, the same scene averaged 16.20
rendered FPS and 31.54 displayed FPS, with a 33.62 ms 95th percentile
and a 116.76 ms longest interval. With the texture summary alone, the
mean was 34.28 displayed FPS and the longest interval was 233.28 ms.
The local profile prioritizes the highest measured mean FPS. Pipeline
construction differed between runs. The older 24-second movement route
measures a different workload.

## Current 1080p autosave baseline

Selected on November 30, 2026. Series S renders at 1280 × 720 with DLSS
Quality and outputs at 1920 × 1080 with FSR frame generation at 2×.
The local CodGard profile also enables `VI_FRONT_FUSED_SCAN=1`,
`VI_FSR_KEEP_PRESENTER=1`, and `VI_XGAMESAVE_ASYNC_SUBMIT=1`. It uses the
default startup upload reservation behavior.

The installed runtime SHA-256 is
`a9a6201bc08681743cf84c1cd85b389cadb1b07bc43fd1b5d53ec380da1d6fea`.

With a copy of the warm cache and save, one exterior house session was
captured in two 16-second windows starting 55 and 116 seconds after the
first upscale. The windows measured 35.16 and 36.58 displayed FPS, 17.57
and 17.85 rendered FPS, and 33.45 and 33.41 ms at the 95th percentile.
The longest intervals were 66.75 and 66.79 ms, and both windows had zero
intervals above 100 ms. The previous 36.53 displayed FPS reference had a
250.14 ms maximum and averaged 18.70 rendered FPS.

Both autosaves completed during capture. The disk work took 281 and 247
ms on its worker. The longest displayed intervals near those completions
were about 50 and 33 ms. The comparison covers the exterior scene and
includes the observed run-to-run variation in rendered throughput.

## Native FPS baseline with Reflex off

The same runtime uses Series S, 720p rendering, DLSS Quality, 1080p output,
and VSync. With the frame-generation backend disabled at startup and a warm
cache, the fixed exterior view was measured for 16 seconds starting 55 seconds
after the first upscale. Disabling Reflex reduced time spent waiting at frame
start. PresentMon counted 18.77 presents per second, up from 18.01 with Reflex
Boost. The 95th percentile display interval was 66.74 ms and the maximum was
83.39 ms, down from 116.86 ms. Intervals above 100 ms fell from seven to zero.

The matching FSR 2× run measured 36.82 displayed FPS and 18.73 rendered FPS in
the runtime's samples. The launcher saves Reflex off with the existing 2×
profile. These tests cover one exterior camera angle. Input latency was not
measured.

## Host-list reset and refresh statistics

On the same 16-second native test with Reflex and frame generation off,
`VI_RESET_KEEP_PRISTINE=1` and `VI_REFRESH_MERGE_COUNTS=1` measured 19.02
presents per second. The sampled character and surroundings retained their
textures and lighting. The 95th percentile display interval was 66.76 ms,
the maximum was 83.46 ms, and none exceeded 100 ms.

The log showed about 230 pristine lists kept open each frame. The previous
run closed about 229 of those lists per frame, and the new run closed one.
About 5,107 front refresh checks per frame had their counts merged after
workers joined. Refresh time on the submitting thread averaged 11.52 ms,
down from 12.26 ms. This comparison covers one exterior scene and does not
measure either switch on its own.

The native baseline uses runtime SHA-256
`796c4b27f2d8530991b0bd70d65fc43aac2fad7c606a76c2cc451eb586a43231`.
In the matching FSR 2× comparison the candidate measured 36.14 displayed
FPS, below the earlier profile's 36.82. That profile kept the earlier
runtime until the switch to native-only playback.

The separate descriptor-prefix reuse trial was stopped during the scene
load after frame rate fell below the reference and facial and ground
textures showed corruption.

## Installed native playback

The 19.02 FPS runtime is installed with Series S, 1080p output, DLSS Quality,
VSync, Reflex off, and frame generation off. The launcher verified the
existing shader preload in its configured cache directory. The installed
launcher adds a backlog limit of 64 for pending pipelines.

Using `VI.exe` and a copy of the save, the first 16-second exterior capture
averaged 16.83 native FPS with the diagnostic log filter. It recorded three
display intervals above 100 ms, with a maximum of 966.72 ms. A separate
instrumented run observed the long host-present stalls after the DXGI call,
while the menu and frame statistics were handled.

With the same installed binary and `VI_LOG=warn` plus info for game input and
FidelityFX, a matching capture averaged 19.08 native FPS. The 95th percentile
display interval was 66.74 ms, the maximum was 66.84 ms, and none exceeded
100 ms. The sampled character and surroundings retained their textures and
lighting. This is the selected local native profile. The two captures cover
one exterior view with a warm cache.

## Fused refresh and draw recording

The next native profile enables `VI_FRONT_FOLD_ON_SCAN=1`,
`VI_SYNTHETIC_ROOT_SRV_REUSE=1`, and `VI_DEPTH_READONLY_TWIN=1`. It folds
refresh metadata while scanning, retains matching synthetic root bindings
within a recording call, and avoids marking a depth view that was only
read as written. Title data and queue ordering follow the same paths.

The same direct-launch 16-second exterior capture averaged 19.40 native
FPS, up from 19.08, with frame generation off. PresentMon measured an average
GPU busy time of 40.33 ms, down from 42.59 ms. The 95th percentile display
interval was 66.73 ms, the longest was 83.32 ms, and none exceeded 100 ms.
There was a 1.88-second gap during initial loading before the capture.
The sampled view retained the character and environment textures and
lighting. This window measures the three switches together.

The installed runtime SHA-256 is
`9f79884583f48b02115b5f5945147e49aa02d97b7831f0a1f6ffe7108e0f082e`.

## Retained startup upload buffers

The local native profile now selects `VI_SEND_KEEP_STARTUP=1` on the same
runtime. This retains already committed startup upload buffers through the
soft memory-pressure check, so the first scene can reuse them. Buffer
contents, copies and fence ordering are unchanged. The allocation still
obeys the startup admission checks.

With the same save, warm cache and frame generation off, the first scene
gap fell from 1,880 to 1,572 ms. The longer background worker batch near
entry fell from 861 to 677 ms. The 16-second exterior sample averaged
19.55 native FPS, compared with 19.40. The display p95 was 66.73 ms, the
maximum was 83.38 ms and no interval exceeded 100 ms. The exterior check
showed the character, buildings and vegetation with their textures and
lighting. These measurements cover the sampled scene on the same system.
