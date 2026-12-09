# VI 0.2.16.28 integration candidate

Base: VI v0.2.16.27 (925c6372e5f45ac28f8e532e97baba848283edd3).
Upstream: Larp v1.1.12 (0890fd3009923a129944a3ae8eff21adc47c72c7), GPL-3.0-or-later.

This is a selective source integration, not a replacement of the VI runtime. The current launcher, catalog format, offline dependencies, and generic x86-64 build contract are retained. The permanent black-terrain symptom is not yet verified fixed.

| Commit | Status | Change |
|---|---|---|
| a7b8618 | APPLIED | submission: send each buffer object up once a submission, not once per list that used it |
| 6f1b3f4 | ADAPTED | Shadow: accelerate changed_runs diffing with runtime-detected AVX2 |
| 44218d2 | CONFLICT | shadow: say an error only for asks that read a taken buffer through a window |
| b5cc12a | CONFLICT | shadow: check every ask through a reused window for a taken buffer |
| a582c51 | ADAPTED | shadow: typed views in the fed heap's first lines get a buffer on their grid |
| 0a931de | APPLIED | perf(gpu): lock-free RangeSet for WC/coherent/committed heap queries and ANY_TAKEN cleanup |
| 9370d0d | APPLIED | test(gpu): add concurrent RangeSet publish/overflow stress test |
| d86d3e4 | APPLIED | regions: the taken-buffer test asserts nothing of the flag other tests of the binary share |
| 072ad72 | APPLIED | perf(dstorage): reuse store read/write scratch buffers and fix error/recovery bugs |
| 61ad5b8 | APPLIED | Reset stale DLSS history and discard abandoned frame-generation inputs |
| 7c2e53d | APPLIED | DLSS: a history restarted after a dispatch the upscaler did not get is said, three times at most |
| 5850c54 | CONFLICT | Pipelines: a wait of 250 ms or more for a pipeline in play is said, with the pipeline and who made it (#855) |
| 9d68c33 | APPLIED | Staged views: a burst of ended views is released by the reaper; card-backed windows go sooner when the card is at its target |
| 65f63e3 | APPLIED | Kept mip levels: LARP_KEPT_MIPS_MB caps the store (#889) |
| dfd23d1 | APPLIED | fix(descriptor): a null unordered view has float channels where its view has |
| cd146f8 | APPLIED | descriptor: test that no null shader view has integer channels, and that the host takes every null |
| 33d3e0e | APPLIED | perf(rt): build live holds without intermediate clones (#768) |
| 4775a57 | APPLIED | perf(host): borrow release ranges until merge (#778) |
| 6686d24 | CONFLICT | perf(gpu): compact title memory copy indices (#805) |
| 5ecd196 | APPLIED | perf(gpu): compact table byte-slot indices (#809) |
| f2aaedf | ADAPTED | fix(cli): prevent overflow in SMBIOS speed check (#914) |
| a398502 | APPLIED | fix(gpu): rebuild a placed view's slot at the title's create (#939) |
| b2e4135 | ADAPTED | dstorage: spare slots after the queue's methods (#940) |
| bd86052 | ADAPTED | fix(gpu): accept unpadded final pipeline subobjects (#911) |
| 8c33747 | APPLIED | perf(gpu): borrow full mip layout during whole detiling (#1096) |
| 0d9d55f | ADAPTED | fix(audio): reject overflowing APU heap ranges (#1127) |
| f41cf45 | CONFLICT | build(dxc): bound parallel DXC builds with LARP_DXC_JOBS (#531) |
| 77e4810 | APPLIED | perf(gpu): cache stencil-twin copyable footprints in Twin (#1188) |
| 5e78821 | APPLIED | fix(gpu): read the perf kill switches trimmed (#1217) |
| c33539a | CONFLICT | fix(display): compare the swap chain with the monitor in physical pixels (#1218) |
| dd93db6 | APPLIED | perf(gpu): hoist invariant D3D12 state setup out of depth-twin plane pass loop (#1041) |
| 2d63411 | CONFLICT | Pipelines: process one cached recipe at a time (#1240) |
| 56d48d4 | PARTIAL_EXISTING | fix(gpu,shaders): scope 191ecaed66eea3b1 OOM workaround to Blackwell via -Od sidecar (#1201) (#1265) |
| e159429 | APPLIED | GPU: return unused mip and upload memory sooner (#1256) |
| e15cd81 | APPLIED | perf(ram): gate new card copies on a host RAM floor (Kelvaroq 0091/0099) (#1162) |
| a086408 | APPLIED | perf(gpu): auto-lower stream budget on cards under 10 GiB when none is asked (#1122) |
| da4376e | APPLIED | perf(rt): use RwLock for RT structure map reads and cache immutable empty/counts GPU VAs (#1202) |
| de3ab30 | APPLIED | perf(gpu): skip query mutex in query::drawn when idle and gate halves diagnostic atomics (#1200) |
| 0271a2a | APPLIED | fix(gpu): HDR with a custom resolution: present the HDR10 plane as the base (#1146) |
| 3017b92 | MERGED_CLEAN | fix(gpu): read LARP_STALL_S trimmed (#1199) |
| 5a81338 | APPLIED | fix(cpu): pin symmetric CCD placement to one L3 domain (#1223) |
| 02fa2b5 | CONFLICT | fix(cli): validate memory budget arguments (#1079) |
| 718f436 | CONFLICT | feat(fsr): add opt-in exposure controls (#1206) |

## Scope exclusions

Upstream control profiles, external/native MFG changes, different shader heap ABI, full engine replacement, and conflicting startup-prewarm changes are not blindly imported. The existing Ampere O3 replacement policy is preserved. No new gameplay capture or save modification is performed.
