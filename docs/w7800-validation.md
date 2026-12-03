# Validation record

The current target is 60 displayed fps while walking, including FSR frame generation, with native fps recorded separately. It has not been achieved. The earlier driving 30 fps target also remains unverified.

## Walking optimization, December 1, 2026

All trials keep native 1920x1080, Series X, grass 1.25, LOD 1.5, texture updates 12, PC FSR 3.1.6 and the accepted AMD descriptor fix. Each starts from a separate copy of the same save and walks forward/backward with camera sweeps for 60 seconds. DXGI desktop duplication measures actual desktop updates; title FPS is not multiplied by two. The reported window is seconds 30 through 63, excluding the initial optional 20-second stack sample. Small single-run differences are not proof of a speedup. The first shared-constant-memory trial missed two accumulated desktop frames; its reported rate counts only observed updates. Other completed trials in the table missed none.

| Trial | Display average | Lowest 5-second average | Native average | Decision |
| --- | ---: | ---: | ---: | --- |
| Installed synchronization baseline | 40.36 | 36.8 | 20.18 | Reference |
| Four refresh workers, no early wake, alias range scan | 39.88 | 35.4 | 19.97 | No average gain |
| Bitmap batching, hot pages kept open 200 ms | 28.42 | 25.2 | 14.01 | Rejected; more copying |
| Bitmap batching, 16 joined parts / 96 lists | 40.30 | 32.0 | 19.85 | No gain; retain 8 / 48 |
| Bitmap batching, hot-page interval disabled | 31.30 | 27.0 | 15.84 | Rejected; retain 50 ms |
| Atomic pool, eight refresh workers, no early wake | 41.06 | 38.2 | 20.60 | Small single-run difference; below target |
| Atomic pool, 128-byte copy loop, 12 translation workers | 39.00 | 28.4 | 19.32 | Rejected; restore original copy loop and 8 translation workers |
| Optional GPU counters disabled | 40.36 | 37.0 | 20.16 | No clear FPS gain alone |
| Adaptive refresh chunks | 42.42 | 38.0 | 21.13 | Small single-run difference |
| Unpark completion with 60 Hz title clock override | 41.94 | 37.2 | 20.95 | Clock override removed |
| Shared constant heap, address-based query completion | 48.82 | 43.2 | 24.40 | Larger improvement; below target |
| Shared heap, copy bookkeeping, guards beside kernel query | 46.55 | 39.8 | 23.06 | Guard-overlap switch disabled |
| Final release, shared heap, copy bookkeeping, guard overlap off | 49.27 | 41.2 | 24.97 | Selected; still below 60 fps |

The selected configuration keeps eight translation workers and the default eight refresh workers, a 50 ms hot-page interval, 8 joined parts / 48 lists, and `VICTORY_PASSES_HOT=0`. It additionally enables `VICTORY_PORT_CONSTANTS=1`, with `VICTORY_GUARD_BESIDE=0`. Short trials are not a sustained guarantee or a controlled estimate of each change's contribution.

The selected release executable has SHA-256 `1414d24bd404ee70c057c84e4f6483f0851594ce555572355da69e869cce1bd5`. Its final trial uses no stack profiling and no screenshots during motion. All 64 title samples were recorded; the lowest one-second desktop bucket was 37 fps, with no missed accumulated frames. The observed average is about 20% above the earlier 41.06 fps installed trial, but scene and timing variation prevent treating that as a guaranteed gain. Neither average nor low-frame-rate behavior reaches the requested 60 fps.

Source changes for this work replace repeated physical-page tree lookups with an ordered range scan, publish protection bits one word at a time, and update wholly lazy protection spans as ranges. The landing/descriptor pool claims jobs with an atomic counter instead of a mutex for each job, retaining the mutex for batch publication, participant lifetime and completion. The wider copy-loop experiment was removed along with the 12-worker setting.

Twelve targeted correctness tests passed for the retained changes: alias lookup equivalence, bitmap and lazy-view boundaries, concurrent guarded writes, pool exactly-once execution, completion before borrowed callbacks expire (including panics), and memory landing/merge behavior. The release build and asset policy check passed. These tests establish those properties, not the 60 fps performance target.

The next changes skip audited observational atomic writes when GPU telemetry is disabled; all arguments, including actual copy work being counted, are still evaluated. Refresh chunks are bounded by the caller's maximum but divided further when needed to keep helpers occupied. Completion uses a retained unpark token or Windows address waiting, always checking the completion counter with acquire ordering. Already published alias bits need no repeated atomic write. Shared-memory refresh steps remain in command lists for resource lifetime and dependency tracking; only copy-specific batch bookkeeping is omitted. An early span collection is reused when no new card-steps list was prepended.

The existing constant-memory port opened one 185 MB heap through an independent section view on this W7800. A small image comparison showed no obvious corruption; configured quality was unchanged. The upstream warning still applies: GPU reads cross PCIe, and this path assumes submission-time CPU reads are CPU-authored constants rather than unfinished GPU writes. This short walking sample does not establish correctness or speed across the whole game. The same switch previously slowed an upstream NVIDIA test.

Checks for this round passed: the optional-counter test in separate enabled/disabled processes; 8 landing tests; 7 refresh-worker tests; 39 memory-watch tests, including concurrent view protection and kernel-query publication; and 5 batch tests. The release build and diagnostics build check passed. A standalone address-wait trial was excluded because desktop events ended at 15.5 seconds and title samples stopped at 15 seconds. Later walking measurements omit screenshots during motion. The failed overlap experiment remains available behind an off-by-default switch, with no FPS benefit claimed.

## Follow-up walking work, December 2, 2026

The user's live progress is backed up independently on both machines. All trials below use separate copies of a benchmark seed; installation preserves the normal configuration and its current save directory.

Two nonempty write-query experiments (inline queries up to 256 KiB and a 128 KiB merge gap) gave no clear benefit: 49.21 displayed fps, 24.49 native fps, and a 40.6 fps minimum five-second average. Two prior starts exited before measurement; their startup timeout is not a walking result. The nonempty query switches were removed. Empty queries still expire the previous journal answer immediately, without allocating or waking a helper.

Private-memory windows opened directly for GPU access (`VICTORY_INPLACE=1`, 512 MiB budget) averaged 49.36 displayed fps and 24.05 native fps, with a 43.6 fps minimum five-second average and one missed accumulated desktop frame. It opened 336 MiB in 72 windows, in addition to the existing shared constants. This did not establish a speedup. It remains disabled: pinning title addresses also prevents changes to their protection or release until all GPU references retire, and the existing free hook does not synchronously release those references.

A borrowed-callback refresh pool was also tried. Its single short run showed long stalls (32.82 displayed fps, only 56 title samples); it was rejected and the pool change was removed. The production source retains the existing scheduler, with direct execution for empty/single-job batches.

A subsequent trial flattened alias snapshots and omitted shared-memory steps from copy-planning scratch lists. It passed 40 watch tests, one alias-equivalence test, and three span tests, but averaged 47.58 displayed fps (23.61 native), with a 40.4 fps minimum five-second average, all 64 title samples, and one missed accumulated desktop frame. It did not demonstrate improvement over the selected 49.27 fps release. Those changes were withdrawn from the main source and were not installed. The existing shared-constant-memory release remains the normal executable. Follow-up source retains only the empty-query and zero/single-job fast paths, without an FPS gain claim. The existing refresh-worker tests had passed with those fast paths; watch tests also passed after removing the nonempty-query experiments.

## Current-binary profiling and retirement batching

An optional direct-CBV path for 256-byte-aligned constants in the existing shared heap was tested and removed. The run averaged 48.12 displayed fps and 24.01 native fps, with a 44.0 fps minimum five-second average and no missed desktop frames. The direct path was confirmed active by its runtime log but did not demonstrate an average improvement.

A new 12-second walking stack sample was taken from the current source with its matching PDB. Inline source locations confirm that submission waits now use Windows address waiting. The older shared-heap sample came from an earlier executable and must not be treated as the current implementation's source profile. The current sample still shows descriptor-table retirement and copying among the recording workers' costs.

A trial combining retirement batching with synchronous write-watch queries averaged 46.73 displayed fps (23.17 native), with a 39.0 fps minimum five-second average and two missed desktop frames. The synchronous query setting was rejected; early asynchronous queries remain selected.

A second retirement-batch trial restored asynchronous queries but averaged 40.52 displayed fps (20.26 native), with a 35.0 fps minimum five-second average and two missed desktop frames. The batch ownership change and its counter change were withdrawn rather than installed. Its lifecycle tests, release build and diagnostics check passed, but neither short trial demonstrated a performance improvement.

## Descriptor recording overhead, December 3, 2026

New trials target two costs seen on recording workers: shared dynamic-slot allocation and descriptor-copy calls. A list can reserve up to 64 consecutive slots at once, with unused slots owned by its existing completion ledger; allocation falls back to just the required contiguous space under pressure. Ordinary and raw-twin descriptor copies are grouped into disjoint destination regions, with adjacent ranges coalesced and source/destination order preserved. Raw-twin creation and resource retention stay intact.

| Trial | Display average | Lowest 5-second average | Native average | Missed desktop frames |
| --- | ---: | ---: | ---: | ---: |
| Per-list reservations | 47.33 | 41.8 | 23.54 | 0 |
| Reservations plus coalesced copies | 49.76 | 44.6 | 25.14 | 2 |
| Coalesced copies, original allocator, reusable retirement scratch | 34.67 | 31.4 | 17.58 | 2 |

The last combination was rejected; the short measurements cannot isolate which component caused its regression. An initial reservation-only launch failed before any window or 3D scene; a retry completed. None of these changes were installed in the normal game during those trials.

An additional experiment used a tuple of the same three record words for list-view cache keys. This feeds three word writes to the existing hasher instead of hashing an array through twelve byte writes, keeping complete key equality and recording boundaries. A local synthetic 4,096-key lookup benchmark measured 8.93?9.05 ns for array keys and 2.84?2.87 ns for tuples. These numbers measure the lookup only, not gameplay FPS. That combined trial averaged 48.00 displayed fps (23.84 native), with a 45.0 fps minimum five-second average and no missed desktop frames. The key change was archived and removed from the selected source because it did not demonstrate a gameplay average improvement. A prior key trial on the rejected scratch-reuse combination was stopped before sampling.

The selected build retains reservations and coalesced copies, with the original retirement queue and cache key. Nine targeted tests passed for reservation boundaries, allocation pressure, copy pairing and raw twins; release compilation, diagnostics checking and asset policy passed. Its 49.76 displayed fps result is only a small single-run average difference from the previous 49.27 fps release, with a higher minimum five-second average (44.6 versus 41.2). It is not evidence of sustained 60 fps or an isolated causal speedup. Normal save configuration is preserved.

## Alias protection batching experiment

Contiguous alias blocks were prepared under the existing guard lock and protected with one Windows call only when VirtualQuery confirmed one uniformly protected mapped region. Single blocks, protection boundaries and failed calls kept the original fallback. A second variant also grouped consecutive already-protected owners whose aliases needed checking again. Both kept opening/rest/kernel-write exclusions and delayed publication. Forty-two watch tests passed, including four-block alias writes, kernel-write exclusions, repeated alias checks and a no-access protection boundary; release builds and diagnostics checks passed. The runtime log confirmed that the merged kernel path was used.

The first variant measured 46.88 displayed fps (23.95 native), with a 38.6 fps minimum five-second average. Grouping repeated checks measured 43.42 displayed fps (21.66 native), minimum five-second average 38.2. Neither missed a desktop frame. Both changes were archived outside the repository and withdrawn. The installed descriptor release remains selected; fewer protection calls did not produce a measured gameplay improvement in these trials.

## Nested TLB experiment and recovery

The game VM was tested with QEMU `hv-tlbflush-ext` and `hv-tlbflush-direct`, keeping its existing 32 vCPUs, memory placement, GPU and Windows security settings. A private 64 MiB write-watch probe with 32 writing threads changed from 1.96775 ms to 1.9398 ms median reset time (20 measured rounds after five warmups). This small microbenchmark difference does not establish a gameplay speedup.

After reboot, the desktop session initially returned at 1280x720. The walking comparison was therefore excluded; the test helper now requires a 1920x1080 desktop before motion begins. The host subsequently rebooted during the isolated trial for an undetermined reason. Neither experiment has a valid comparable gameplay result. Both additional CPU flags were withdrawn by restoring the exact backed-up VM launch script before restarting the VM. No Windows security setting was changed. User saves had been checked against the protected backup before testing; the trial used an independent seed.

## Recording parallelism

Increasing only `VICTORY_THIN_THREADS` from eight to twelve on the installed descriptor binary measured 48.85 displayed fps and 24.46 native fps, with a 41.2 fps minimum five-second average, 33 fps minimum one-second bucket and no missed desktop frames. The 1920x1080 desktop check passed and all 64 title samples were collected without screenshots or stack profiling. This did not improve the selected 49.76 displayed fps / 44.6 minimum-five-second result. The twelve-thread setting was rejected; the normal profile retains eight.

## Whole-program compiler optimization

The same selected descriptor source was rebuilt with the existing `dist` profile (fat LTO, one codegen unit) and `-C target-cpu=x86-64-v3`, using Rust 1.98.1. Compilation and the executable's version command passed. An isolated 1080p walking trial with the original eight recording threads measured 49.91 displayed fps and 25.14 native fps, but its minimum five-second average fell to 38.6 fps and its lowest one-second bucket was 31 fps. All 64 title samples were collected, with no screenshots, stack profiling or missed desktop frames.

The small average difference does not establish a gain, and the worse low-frame-rate result does not support replacing the selected 49.76 / 44.6 fps release. This compiler build was archived outside the repository and was not installed. The normal executable, eight-thread setting and enhanced quality configuration remain selected. Walking 60 fps and driving 30 fps remain unverified.

## Duplicate write-query ranges

An experimental build removed exactly repeated page ranges before the early query and its fallback pass. Distinct overlapping ranges remained separate so that an invalid larger range could not hide a valid smaller one. Forty-two watch tests passed, including fresh writes in consecutive submissions, failed duplicate queries and the existing refresh fallback. Release compilation and diagnostics checking passed.

The isolated walking run stalled: 44.39 displayed fps, 19.61 native fps, a 23.2 fps minimum five-second average, and an empty one-second desktop bucket. It collected 60 title samples instead of the usual 64 and missed no accumulated desktop frames. The experiment was archived outside the repository and its source withdrawn; it was not installed. Fewer redundant system calls did not demonstrate a gameplay improvement.

## Frame limiter on the selected descriptor release

The selected executable was also tested with `VICTORY_FRAME_INTERVAL_MS=16.667` and `VICTORY_TITLE_FPS=60`. Its existing loader patches the simulation-rate setting with the frame-rate setting. The isolated 1080p walking trial measured 48.94 displayed fps and 24.03 native fps, with a 41.2 fps minimum five-second average and a 33 fps lowest one-second bucket. All 64 title samples were collected with no missed desktop frames. The setting did not improve the selected result and was not added to the normal profile.

The Windows guest originally reported its own Hyper-V hypervisor enabled and VBS running. After explicit user authorization for this game-only VM, `hypervisorlaunchtype` was changed from `Auto` to `Off` and the guest restarted. The boot setting and VBS status 0 were verified after restart; the original boot configuration and a restoration script are retained outside the repository. The host's Hyper-V enlightenments were not removed. The first walking run was interrupted by a user pause: its completed 30..58-second segment measured 58.29 displayed / 29.07 native fps, which is directional evidence only, not a completed acceptance test.

## Descriptor synchronization follow-up

A fresh 12-second stack sample of the selected descriptor source, built with stack profiling but without GPU diagnostics, still found submission waits on write queries and heap synchronization. Of 449 submit-thread samples, 72 were in write-query completion and 33 in alias protection. Of 491 heap-sync-thread samples, 74 were in memory protection calls and 293 in its condition-variable wait. This diagnostic run is not a frame-rate acceptance result.

Disabling only background early heap polling (`VICTORY_HEAP_SYNC_EARLY=0`), while retaining the required submission synchronization, measured 50.06 displayed fps and 24.68 native fps in the isolated 1080p walking route. The lowest five-second average was 43.8 fps and the lowest one-second bucket 40 fps, with all 64 title samples and no missed desktop frames. The small average change and lower native/low-frame results do not establish an improvement over the selected 49.76 displayed / 25.14 native / 44.6 minimum-five-second result. The setting was rejected and the normal profile was not changed.

## Resource-view cache experiment

A bounded per-thread cache of resource views checked complete record keys and a release revision before reusing entries. The revision changed under the existing write lock before released views were invalidated; cache fills read the entry and revision under one read lock. Twelve descriptor tests passed, including cross-thread resource release and address reuse; release compilation and diagnostics checking passed. Its isolated walking run regressed to 32.15 displayed / 16.11 native fps, with a 27.4 fps minimum five-second average. The source was archived outside the repository and withdrawn without installation.

## Stability configuration after a scene-transition hang

The installed executable was retained, but `VICTORY_PORT_CONSTANTS` was disabled after a reported scene-transition GPU hang. A separate copy of the latest user save loaded and completed a 90-second motion check without a new GPU watchdog report. The original hang was not deterministically reproduced, so this is a mitigation, not a proven root-cause fix. The portable profile now also keeps this setting off. Later benchmarks inherit the current production settings instead of an older fast-profile template. Historical shared-memory results above are not measurements of this revised configuration.

## Retirement statistics contention

The fresh stack sample contained 140 samples at the instruction immediately following a shared retirement-counter `lock add`. Disassembly of the project's own profiled executable identified that counter update; its only consumer is device-removal diagnostic text. Ordinary release builds now omit these updates, with the counters retained in diagnostics builds. The removal message explicitly says when totals are unavailable. Completion numbers, retirement queues, safety lag and resource lifetimes are unchanged.

Release compilation, diagnostics checking, two retirement lifetime/concurrency tests and asset policy passed. With the guest hypervisor off and the current stable profile (`VICTORY_PORT_CONSTANTS=0`), the isolated walking trial measured 55.30 displayed fps and 27.70 native fps. Its lowest five-second average was 49.2 fps, lowest one-second bucket 48 fps, with 64 title samples and no missed desktop frames. This is a combined configuration result, not an isolated estimate of the counter change's benefit. No screenshots or stack sampling were taken during the measurement.

Setting the title rate to 60 on this same stable candidate measured 55.88 displayed / 28.07 native fps, minimum five-second average 50.2 fps and minimum one-second bucket 48 fps, with no missed desktop frames. This small difference did not establish attainment of 60 fps or justify changing the normal title-rate setting, which remains unchanged.

The ordinary retirement-counter release was installed while preserving the current stable settings and active save path byte for byte. The nine latest save files matched their protected snapshot before and after installation. Its executable SHA-256 is `e72532085b8b5f120295142d655262f68167e963dd467b4dd1d1a425d2192404`. Walking 60 fps and sustained driving 30 fps remain unfinished.

A subsequent 12-second profile of this stable configuration, with the guest hypervisor off, found 51 of 548 submit-thread samples in write-query completion, 47 waiting for front refresh batches, 18 waiting for fallback refresh batches, 24 in safe vector copying, and 17 in upload copying. Recording-thread hot spots no longer included the removed retirement counter. This short profile identifies remaining work; it is not a frame-rate comparison against the earlier profile.

Enabling only `VICTORY_WINDOWS_BAR_MB=1024` selected a supported GPU-upload heap path on W7800, but measured 53.85 displayed / 26.85 native fps, minimum five-second average 47.8 fps and minimum one-second bucket 46 fps, with 64 title samples and no missed desktop frames. It was rejected; normal settings retain the original memory-copy path.

Allowing refresh workers and their caller to spin for up to 50 microseconds before sleeping (`VICTORY_WIDE_SPIN=50`, with `VICTORY_PASSES_HOT=0`) measured 54.82 displayed / 27.32 native fps, minimum five-second average 48.2 fps and minimum one-second bucket 45 fps. All 64 title samples were recorded without missed desktop frames. This also failed to improve the selected result and was not installed.

## Refresh completion, descriptor and upload follow-up

These short walking trials keep the installed enhanced native-1080p profile, Series X, FSR 3.1.6 frame generation, PORT_CONSTANTS=0 and the authorized guest Hyper-V/VBS shutdown. Each completed run collected all 64 title samples and missed no accumulated desktop frames, using independent save copies without screenshots or stack profiling. Small differences do not establish a causal gain or sustained 60 fps.

| Trial | Display average | Native average | Lowest 5-second average | Lowest 1-second bucket | Decision |
| --- | ---: | ---: | ---: | ---: | --- |
| Installed stable release | 55.30 | 27.70 | 49.2 | 48 | Retained |
| Return after all refresh work is claimed and completed | 53.36 | 26.74 | 48.0 | 44 | Withdrawn |
| Separate L3 groups for submission and recording | 42.33 | 21.18 | 38.0 | 35 | Rejected |
| Optional descriptor diagnostic counters | 54.00 | 27.06 | 47.0 | 44 | Withdrawn |
| Skip redundant atomic updates of texture bounds | 53.30 | 26.55 | 46.8 | 45 | Withdrawn |
| Streaming stores for write-combined upload memory | 54.33 | 27.04 | 47.4 | 45 | Withdrawn |
| Two refresh helpers on the stable configuration | 50.88 | 25.51 | 45.8 | 45 | Rejected |

The refresh experiment avoided waiting for queued helpers that could only find exhausted tickets, while retaining completion waits for active callbacks. Nine pool tests passed, with one benchmark ignored. The diagnostic-counter candidate made nine groups of observational counters follow the existing telemetry switch; both the counter-work test and descriptor-reread test passed with telemetry enabled and disabled. The monotonic-bound candidate passed 53 existing descriptor tests. The upload candidate reused the aligned AVX2 loop, retaining copy ranges, task completion and per-worker store fences; its two existing tests passed for misalignment, tails, canaries and task coverage. Every source candidate passed release compilation and diagnostics checking, was archived outside the repository, and was withdrawn without replacing the installed executable.

The affinity trial put submission/refresh helpers on guest CPUs 0-7 and recording workers on 8-15, leaving title and other threads eligible for all 32 CPUs. QEMU affinity and host L3 topology confirmed two distinct eight-core L3 groups. Identification first stopped before any changes because the script incorrectly required HRESULT zero; accepting all nonnegative success values fixed it. This caused a longer idle warmup before the completed motion test. Its process-only affinities ended when the isolated game exited; host pinning was unchanged.

Reducing only the refresh pool from eight helpers to two on the installed stable binary also failed to improve the result. The normal configuration retains eight refresh helpers, all 32 process CPUs and its original copy paths. The nine latest user-save files still matched the protected backups. Walking 60 fps and sustained driving 30 fps remain unfinished.

After these completed measurements and the first normal-game resumption, the host unexpectedly rebooted. No host reboot was requested by this round; the cause is unknown. The VM restarted, and its guest agent and console login were recovered. The original normal game window was restored with 1920x1080 at 120 Hz; Hyper-V remained Off and VBS status remained 0. The 32-vCPU host mapping was rechecked, and all nine user-save files again matched the protected backup. Recovery sent no benchmark input to the normal game and did not constitute a new FPS measurement.

## Memory access, readback allocation and descriptor ownership trials

The installed release was measured again after the host recovery, with enhanced native 1920x1080 quality, Series X, grass 1.25, LOD 1.5, texture updates 12, FSR 3.1.6 frame generation, PORT_CONSTANTS=0 and Hyper-V/VBS off. All four runs used separate copies of the same benchmark save, 1080p/120 Hz, no screenshots or stack sampling, all 64 title samples, and no missed accumulated desktop frames. Results use the same 30..63-second motion window. The post-reboot baseline is close to the earlier 55.30 displayed / 27.70 native result; it does not reach 60 fps.

| Trial | Display average | Native average | Lowest 5-second average | Lowest 1-second bucket |
| --- | ---: | ---: | ---: | ---: |
| Installed stable release after reboot | 54.36 | 27.30 | 48.8 | 47 |
| Streaming loads for copies of at least 4 KiB | 44.61 | 21.74 | 38.8 | 34 |
| Recycle texture readback buffers after list reset | 48.94 | 24.35 | 41.6 | 40 |
| Share cached descriptor resource references | 41.48 | 20.57 | 37.6 | 27 |

A small standalone benchmark on the guest showed that aligned VMOVNTDQA loads with fences can read private PAGE_WRITECOMBINE memory far faster than ordinary vector loads (roughly 6-8 GB/s versus 0.27 GB/s for large scattered blocks). Small ordinary write-back copies were slower. This does not describe the game's mix of mappings: title XMem allocations already strip the write-combine protection bit. The game candidate selected streaming loads only for nonoverlapping copies of at least 4 KiB, aligned the source without crossing the requested range, retained fault recovery and fenced both success and failure exits. Ten safe-copy tests passed, with the existing measurement test ignored. Its gameplay regression was rejected.

The readback candidate kept a bounded pool (32 MiB and 128 entries) of exact-size buffers, returning them only at HostList::reset after all submissions and readbacks had completed. Landing a readback and dropping a recording elsewhere did not recycle it. Two tests passed for allocation invalidation, exclusive checkout, and bounded ownership. The candidate did not improve frame rate and was withdrawn.

The descriptor candidate shared the COM reference already owned by a recording's cached view through Arc holders, retaining per-slot ownership and the existing retirement completion numbers and safety lag. Direct resource paths remained directly owned. Three retirement tests and 62 descriptor tests passed, including a new last-holder lifetime test. Its gameplay regression was rejected too. Release compilation, diagnostics checking, asset policy and diff checks passed for all three candidates. Source patches, build logs and results are archived outside the repository; none of these changes or settings was installed.

A fresh additive snapshot of the user's latest saves was made and verified on both the workstation and VM (`user-progress-20261203-033015`). All nine active save files still matched it after the trials. The normal executable remains `e72532085b8b5f120295142d655262f68167e963dd467b4dd1d1a425d2192404`. Walking 60 fps and sustained driving 30 fps remain unfinished.

## Write-watch scheduling and allocation-boundary follow-up

These three isolated walking trials retain the same enhanced image-quality settings and stable system configuration. All completed with 64 title samples, no missed accumulated desktop frames and no screenshots or stack profiling. The latest stable comparison remains 54.36 displayed / 27.30 native fps, with a 48.8 fps minimum five-second average.

| Trial | Display average | Native average | Lowest 5-second average | Lowest 1-second bucket |
| --- | ---: | ---: | ---: | ---: |
| Synchronous write-watch queries on the stable release | 54.27 | 27.09 | 48.4 | 47 |
| Queries separated at allocation boundaries | 53.88 | 27.00 | 46.8 | 43 |
| Six command-translation threads on the stable release | 44.67 | 22.18 | 39.4 | 35 |

The synchronous query trial changed only VICTORY_ASK_FIRST on the installed stable executable. It separated query scheduling from the earlier rejected retirement-batching experiment. It did not improve frame rate, so asynchronous queries remain selected.

The allocation-boundary candidate used QueryVirtualMemoryInformation for a per-pass hint about the allocation's bounds and private/mapped classification. Nearby ranges stopped combining at the allocation boundary, and known mapped views were left to the existing guard fallback. Only successful GetWriteWatch calls could publish clean ranges; hints did not survive the asking pass. The approach was informed by the archived Kelvaroq 0045-watch-reservation patch and adapted to this tree's concurrent journal. Forty-two watch tests passed, including new checks for writes after successive askings and mapped-view fallback. Release compilation, diagnostics checking, asset policy and diff checks passed. The candidate was archived outside the repository and withdrawn because it showed no gameplay benefit. Six translation workers also regressed; the normal profile retains eight.

A read-only check of the running QEMU process confirmed 65,612.65 MiB on host NUMA node 1 versus 2.81 MiB on node 0. Host CPUs 96..127 are on node 1. AnonHugePages was 67,096,576 KiB with no swapped memory. No host memory or scheduling settings were changed.

The normal stable game was resumed at 2026-12-03T12:10:05Z with the original executable and configuration. Its nine active save files matched the protected dual snapshot. PORT_CONSTANTS remains disabled; neither these trials nor the source review establishes a fix for the earlier scene-transition hang. Walking 60 fps and sustained driving 30 fps remain unfinished.

## Clean-range queries, refresh granularity and FSR waiting

Four more short walking trials kept enhanced native 1920x1080, Series X, grass 1.25, LOD 1.5, texture updates 12, FSR 3.1.6 frame generation, PORT_CONSTANTS=0 and Hyper-V/VBS off. Each used an independent seed, the same 30..63-second measurement window, 1080p/120 Hz, no screenshots or stack sampling, all 64 title samples and no missed accumulated desktop frames. The stable post-reboot reference remains 54.36 displayed / 27.30 native fps, with a 48.8 fps minimum five-second average.

| Trial | Display average | Native average | Lowest 5-second average | Lowest 1-second bucket |
| --- | ---: | ---: | ---: | ---: |
| Twelve refresh helpers | 54.30 | 27.06 | 48.8 | 43 |
| Probe for clean write-watch ranges before resetting | 52.21 | 26.08 | 47.4 | 40 |
| At most eight refresh items per claim | 53.97 | 26.81 | 46.8 | 46 |
| FSR hybrid sleep and fence waits | 53.55 | 26.65 | 49.2 | 43 |

None demonstrated an improvement over the stable release, so all four were rejected. Twelve refresh helpers changed only the worker count on the installed executable. The clean-query candidate first called GetWriteWatch without RESET; when any page was dirty, it repeated the full query with RESET and published that second answer, preserving writes arriving between the calls. Forty-two watch tests passed, including consecutive clean/dirty rounds with multiple writers and nonwatched-memory fallback. Its extra query did not improve gameplay.

The refresh candidate reduced the maximum items per claim from 32 to eight in both front and fallback refresh batches. The completion and memory-ordering paths were unchanged; seven existing worker tests passed, with one benchmark ignored. Both source candidates passed release compilation, diagnostics checking, asset policy and diff checks. Their patches were archived outside the repository and withdrawn. The FSR trial used the SDK's hybrid spin/sleep and fence-wait tuning on the stable executable; the SDK returned success (code 0), but gameplay did not improve.

The old shared-memory path remains disabled. A source audit found that placed GPU writes are absent from flight write tracking and that CPU read ordering within a submission and invalidation after completion need dedicated handling. Overlapping placed buffers are another unresolved issue. These findings do not prove the cause of the earlier scene-transition hang and are not a fix. A single dependency change is insufficient to justify re-enabling the path.

A fresh additive dual save snapshot was verified before testing (`user-progress-20261203-042453`). The normal stable game was resumed at 2026-12-03T12:44:48Z, with the original executable and configuration. All nine active save files still matched that snapshot after resumption. No test input was sent to the normal window. Walking 60 fps and sustained driving 30 fps remain unfinished.

## Synchronous shared-memory prototype and mapping eligibility

An isolated prototype used one placed buffer for each imported region, tracked its declared GPU writes, and published journal/alias/descriptor invalidation after the GPU fence. It prepared and completed one command list at a time; relay and deferred publication were disabled internally. The normal PORT_CONSTANTS setting remained zero. Two focused GPU import/read/write/lifetime tests passed both on WARP and the VM W7800. They covered overlapping views sharing one resource identity and retained resources after title unmapping. Forty existing watch tests, release compilation, diagnostics checking and asset policy passed.

The game trial did not import any shared region. Its 182,452,224-byte graphics buffer at 0x0a0e0000 had a scattered physical mapping and was refused; the only other attempted range began at zero and was also refused. With the copy paths still active and synchronous scheduling imposed, the short walking run measured 7.27 displayed / 7.25 native fps, minimum five-second and one-second output of 7 fps. It collected all 64 title samples with no missed accumulated desktop frames, using an independent save and no screenshots. It was rejected. This trial does not establish the performance or stability of a working shared-memory path.

A small follow-up capability test mapped nonconsecutive section pages into adjacent 64 KiB placeholders, then attempted one heap import across those views. Both WARP and W7800 returned E_INVALIDARG (0x80070057) from OpenExistingHeapFromAddress1. The hardware test task completed with exit 101. This rejects that composite-view approach; it is not proof that all ways of representing scattered pages are impossible.

The prototype and capability probe were archived outside the repository and withdrawn. The observed mapping must be supported before further tuning this path would be meaningful. Normal gameplay retains the original stable executable and settings; enhanced image quality and PORT_CONSTANTS=0 are unchanged. A new additive dual save snapshot (`user-progress-20261203-045538`) was verified before testing. The normal window was restored at 2026-12-03T13:08:58Z, and all nine save files still matched that snapshot. No test input was sent to normal gameplay. Walking 60 fps and sustained driving 30 fps remain unfinished.

## Refresh nesting, lookup misses and copying ranges

Four independent short walking trials retained enhanced native 1920x1080, Series X, grass 1.25, LOD 1.5, texture updates 12, FSR 3.1.6 frame generation, PORT_CONSTANTS=0, Hyper-V/VBS off and 1080p/120 Hz. Each completed with 64 title samples and no missed accumulated desktop frames. No screenshots or stack sampling were used. The latest stable comparison remains 54.36 displayed / 27.30 native fps, minimum five-second average 48.8 fps.

| Trial | Display average | Native average | Lowest 5-second average | Lowest 1-second bucket |
| --- | ---: | ---: | ---: | ---: |
| Run nested refresh callbacks locally | 48.00 | 23.99 | 43.4 | 40 |
| Cache missing title-buffer lookups | 53.82 | 26.78 | 48.2 | 46 |
| Keep distant front-refresh ranges separate | 53.48 | 26.85 | 48.4 | 46 |
| Dispatch large refresh ranges individually first | 53.73 | 26.87 | 47.6 | 46 |

None demonstrated an improvement and all four source candidates were archived outside the repository and withdrawn. No candidate was installed. The nested-callback experiment retained outer parallelism and completion ordering, but ran nested callbacks on their current thread to avoid queuing them back into the occupied pool. Nine pool tests passed, including concurrent nested batches and scope restoration on unwind, with one existing benchmark ignored. The slowdown favors retaining the original nested parallelism.

The lookup candidate cached only the absence of an exact address/length in the title-buffer registry; loose-window lookup and lifetime checks still ran. Registry mutation invalidated cached absence. Two tests covered cross-thread registration, exact keys and expired positive answers. It did not improve the gameplay result.

The range candidate retained every eligible refresh and shader-write/part boundary, joining ranges only across gaps of at most 64 KiB. Its ahead bookkeeping retained the individual covered intervals so unrefreshed gaps could not count as current. Five span tests passed, including coverage of 4,096 mixed operations and separated ranges around part writes. The first launch was stopped when the user paused optimization, before motion sampling; its loading title is not a performance result. After the user resumed the goal, a fresh independent seed completed the reported trial.

The final candidate gave refresh ranges of at least 1 MiB individual claims, ordered by descending size, ahead of the remaining small-range batches. Both front and fallback refresh paths retained nested copy parallelism and all existing waits. Seven pool tests passed, with one existing benchmark ignored. All four candidates passed release compilation, diagnostics checking, asset policy and diff checks.

During the pause the user advanced the normal save to SARC0015/v265 at 2026-12-03T13:40:35Z. Before resumed testing, an additive dual snapshot was verified at user-progress-20261203-054417, and all nine save files were checked again afterward. The stable executable remains e72532085b8b5f120295142d655262f68167e963dd467b4dd1d1a425d2192404. Walking 60 fps and sustained driving 30 fps remain unfinished.

## Exact write parts and asynchronous frame generation

Two more isolated walking trials retained the enhanced native-1080p profile and the same 30..63-second measurement window. Both collected all 64 title samples with no missed accumulated desktop frames. No screenshots were taken or viewed. The stable post-reboot reference is 54.36 displayed / 27.30 native fps; an earlier stable run reached 55.30 / 27.70.

| Trial | Display average | Native average | Lowest 5-second average | Lowest 1-second bucket |
| --- | ---: | ---: | ---: | ---: |
| Exact 4 KiB parts for known writes and aliases | 54.42 | 27.23 | 48.6 | 46 |
| Asynchronous FSR frame generation with buffered HUDless inputs | 55.24 | 27.68 | 49.4 | 48 |

Neither establishes a gain over the stable release, so both patches were archived outside the repository and withdrawn. The write candidate narrowed known writes and alias notifications to their intersecting 4 KiB parts while preserving older whole-page history and descriptor remap notifications. Forty-two watch tests passed, including unaligned writes, cross-block ranges, reverse alias writes and history retention. An initial fixture failure was corrected by using a private MEM_WRITE_WATCH allocation to obtain a kept kernel answer; guarded views alone do not provide one.

The FSR candidate enabled the SDK's asynchronous context flag and compute-queue workload setting together. Dedicated HUDless snapshots alternated by presented frame, independently of the title's HUD-copy count, and survived until the SDK's outstanding presents completed. Snapshot allocation failure fell back to the graphics queue. Three tests passed, including a WARP readback test that changed the source between frames, checked both retained outputs and verified reuse of only the older slot. Release builds, diagnostics checks, asset policy and diff checks passed for both source candidates. The normal executable and FSR scheduling setting were not replaced.

Read-only AMD ADL samples during the FSR trial's measurement window reported 95.76% average graphics activity, 2,844.5 MHz average core clock, 2,238 MHz memory clock, 61 C average hotspot and 226.2 W average board power (33 samples). These describe that candidate's walking run, not the stable release. A host query confirmed PCIe 16 GT/s x16. No clock or voltage tuning was performed. An exact-hash shader compiler trial unrolled only the final 63 combine steps; the isolated W7800 microbenchmark showed negligible differences (18.14 versus 18.11 ms for 400 passes over 500 pieces). It was not installed or given another gameplay trial.

A separate diagnostics build of the stable source recorded two three-frame timelines at 115 and 130 seconds after launch. Submission timestamps occupied 64.4% and 78.4% of the marked windows; the longest individual stamped submissions took 11.06 and 9.86 ms. The causal reports also show CPU refresh, write-watch, landing and title-thread work. This does not isolate individual shader costs or establish one permanent bottleneck. The first frame interval is a recording-boundary artifact, and events continue through a 250 ms closing grace period. Timeline frame averages are not gameplay FPS results. The raw traces and their bounded-window summary are archived outside the repository.

One final isolated trial enabled only VICTORY_PLACED_READS on the installed stable binary. It forwards eligible constant fills behind placed copies to the copy's original GPU source, using the existing ordering checks. It measured 53.15 displayed / 26.59 native fps, with minimum five-second and one-second output of 47.6 and 43 fps. All 64 title samples completed without missed accumulated desktop frames. This setting was rejected and remains absent from normal gameplay. Walking 60 fps and sustained driving 30 fps remain unfinished.


The normal stable game was resumed at 2026-12-03T14:57:23.456458+00:00 with the original executable and enhanced settings. All nine active save files matched the latest verified additive dual snapshot `user-progress-20261203-061710`, and `victory.toml` remained byte-identical. No test input was sent to the normal window. PORT_CONSTANTS and GPU keep-awake remain disabled.

## Texture alias copies and shader timing follow-up

A short command-timing diagnostic identified a large compute dispatch (about 2.7 ms per frame in the two motion-window groups), texture alias copies (about 1.3 ms), and a second compute dispatch (about 0.9 ms). Serial command timing changes scheduling and is not an FPS result. Shader containers, emitted DXIL, disassembly and raw timing logs remain outside the repository.

A within-list alias-history candidate retained a separate snapshot and reused it through read-only state changes. Source or destination writes, restored writable bindings, changed source identity and new recordings invalidated reuse. Three focused history tests, release compilation, diagnostics checking and asset policy passed. Its isolated walking trial measured 53.97 displayed / 27.08 native fps, minimum five-second 46.4 and minimum one-second 42. All 64 title samples completed with no missed accumulated desktop frames. The change was archived outside the repository and withdrawn; it did not improve the stable reference.

The W7800 supports relaxed format casting and ID3D12Device10. An isolated synthetic GPU probe created both 2D-array and 3D castable textures with multiple mip levels. It also uploaded a known packed shared-exponent colour, copied between matching integer-storage textures, sampled the destination in the original colour format and read back exactly (0.5, 0.25, 0.125, 1). Overwriting the producer after copying left that snapshot unchanged. This enables a separate alias snapshot with one texture copy instead of a texture-to-buffer-to-texture transfer; it does not require sharing writable storage between simultaneously bound views.

The castable-snapshot candidate used R32_UINT storage with R9G9B9E5 sampling explicitly permitted at creation. Identical source and destination copy descriptions allowed a single whole-resource copy, retaining independent storage and the existing barriers and writable-source restoration. Unsupported devices or failed allocations kept the previous path. Explicit and implicit SRVs retained the title format, mip levels and array dimensions. Release compilation, diagnostics checking and asset policy passed, and the game log confirmed the direct-copy path was used. The isolated walking run nevertheless measured 53.27 displayed / 26.64 native fps, minimum five-second 46.2 and minimum one-second 44, with all 64 title samples and no missed accumulated desktop frames. It was archived and withdrawn without installation. Neither candidate established a performance gain. No screenshots were captured or viewed in these trials. The local release build now contains the rejected candidate and must not be installed as the stable binary.

## Earlier driving work

At the user's request, extended route validation was stopped in favor of direct CPU optimization. The latest build additionally keeps one refresh job on the submitting thread, replaces per-job completion mutexes with an atomic completion counter and a final-worker notification, walks sorted dirty-page history once, updates block bitmaps a word at a time, and avoids releasing/reacquiring the guard lock when no Windows query is needed. These change bookkeeping and scheduling, not rendering settings or synchronization requirements. Twenty targeted tests passed, including overlapping batches, copied bytes, page-history equivalence, bitmap boundaries and aliased view writes; the release build passed. No measured driving FPS gain is claimed for these latest changes.

The shipped profile enables 32 retirement shards and disables GPU keep-awake. Test input is disabled in the normal profile. The accepted resolution, Series X preset and runtime quality parameters are retained.

The accepted quality reference uses native 1920Ãƒâ€”1080 rendering and output, Series X, runtime grass 1.25, LOD 1.5 and texture updates 12, with the PC FSR 3.1.6 provider and frame generation. The accepted executable SHA-256 is `889848585656bc884392a419fe471125a015c81c6c0567a069f1285126d8a736`. The user confirmed the corrected image and tree visibility.

The dynamic list-view descriptor fix passed both targeted tests on W7800, including the actual descriptor layout correction. The analog test controller passed expiry, focus-loss and malformed-input tests. The sharded retirement queue passed concurrent producers, completion ordering and exactly-once release tests. GPU completion numbering and the existing safety lag are unchanged.

In two diagnostic samples of approximately 35,000 stacks each, retirement lock contention appeared in 2045 samples before sharding and 17 afterward. Scenes were not identical; this demonstrates removal of the targeted contention, not an FPS improvement percentage. The switch is optional (`VICTORY_RETIRE_SHARDS`, 1Ã¢â‚¬â€œ32, default 1).

During startup investigation, three launches with GPU keep-awake enabled lost the device, including the accepted executable. Disabling the pipeline library did not fix it. Subsequent launches with keep-awake disabled entered gameplay successfully. This implicates that path but does not establish the driver-level root cause.

A 90-second road diagnostic with frame generation averaged about 33.2 desktop updates per second, with a minimum one-second bucket of 29. It included profiling and periods blocked by an obstacle, so it is excluded from driving acceptance. No 30 fps driving guarantee or deployment is claimed from it.

Rollback: restore the previously backed-up executable and matching settings. The native quality and descriptor fix should remain. Setting `VICTORY_RETIRE_SHARDS=1` selects a single producer queue; the normal profile does not enable file-driven test input.


## Windows xmem prototype (2026-12-03)

The Windows VM can import a stable composite view through vkd3d-proton 3.1
and VK_EXT_external_memory_host. A synthetic probe verified reversed 64 KiB
pages, CPU-to-GPU reads, compute UAV writes visible without copyback, source
address remapping before submission, and early closure of the original section
handle. The new optional backend imported 193,986,560 bytes in the game. Three
focused composite tests passed in the Windows VM.

Two converter failures were addressed by preserving a single guarded-loop
exit merge and giving unrelated loop guards independent return blocks. The
standalone corrected samples passed SPIR-V validation and W7800 PSO creation.
Two CPU interpreter tests passed, including normal/limited exits, write traces,
exit phis, optimization, and rejection when values do not dominate both exits.
The next game launch progressed to another compute PSO and then overflowed the
converter stack, even with 32 MiB per worker. LLVM loop simplification made that
standalone sample compile, but it still failed SPIR-V structural validation;
that workaround was not integrated.

The subsequent Windows build of vkd3d-proton development commit `0959f0e`
and dxil-spirv `7ce4a2d` resolves all three isolated converter failures. Actual
W7800 pipeline creation and Vulkan 1.3 SPIR-V validation passed for each, as did
the shared-memory compute/remap probe. The game then completed a 30-second
walking test, mostly around 2 fps with compilation still in progress. A second
fresh-seed diagnostic walk averaged 232.625 ms over 20 caption samples
(approximately 4.30 fps), with later warmer idle intervals around 7–8 fps.
These intervals are not comparable speedup measurements. A separate restart
failed with a null write in title code while loading; the subsequent diagnosis
and runtime fix are described below.

Follow-up opt-in changes bind aligned shared table CBVs without scratch fills
and group lists that cannot publish title-memory writes before the next list's
preparation. CPU copies and callbacks form boundaries; groups remain fully
synchronous. The combined candidate reproduced the earlier loading exception
with diagnostic timing both enabled and disabled, so neither attempt supplies
performance evidence for these changes. Release compilation and the repository
asset-policy check passed. Neither option is installed in the normal profile.

All candidates used independent save copies, frame generation off, and the
existing enhanced 1080p settings. Loading rates are excluded. There is no
measured improvement over the installed renderer or native 45 fps result.
The shared-memory path and new optimizations remain default-off. See
[Windows xmem](windows-xmem.md) for implementation and reproduction details.

During local follow-up, the VM host rebooted outside the issued test commands.
The previous boot journal shows an orderly system shutdown, but the initiating
cause has not been established. The existing VM launcher restored the same
W7800 passthrough and CPU scheduling. All nine current save files matched both
protected snapshots after recovery. No normal executable or configuration was
replaced, and no game test input was sent to normal gameplay.

### Windows runtime budget lock and native shared import

The loading null write was the title watchdog's deliberate termination after
vkd3d-proton stopped submitting. The same failure reproduced with xmem off.
Stack sampling resolved the stall to upload allocation's ReBAR budget lock.
In the pinned runtime, failed budgeted allocation candidates released the lock,
then accounting cleanup released it again. The local fix reacquires it before
that cleanup when allocation failed; successful allocation accounting is unchanged.

A standalone VM reproducer hung on allocation 12 after holding 3072 MiB with
the original DLL (20-second watchdog, exit 124). Both disabling ReBAR uploads
and the corrected DLL passed all sixteen 256 MiB allocations, content checks
and resource release. The patch script validates exact before/after source
hashes and is idempotent. The source-only reproducer and patch are in
`scripts/windows-upload-budget-probe.cpp` and `scripts/patch-vkd3d-budget.ps1`.
No game shaders or third-party runtime binaries are included in Git.

The corrected runtime then completed an xmem/CBV/batching walking trial without
the watchdog. Short caption measurements below all have frame generation off
and retain enhanced 1920x1080, Series X, grass 1.25, LOD 1.5 and texture updates
12. Sampling starts after the route's initial three-second reverse movement.

| Path | Seconds | Mean ms | Native fps |
| --- | ---: | ---: | ---: |
| Installed stable native D3D12, FG off | 30 | 38.893 | 25.71 |
| Patched Vulkan runtime, xmem off | 20 | 242.825 | 4.12 |
| Patched Vulkan runtime, xmem/CBV/batching on | 20 | 107.080 | 9.34 |
| Dependency-aware shared batching experiment | 20 | 564.185 | 1.77 |
| Native D3D12 shared-memory mode after host recovery | 20 | 113.500 | 8.81 |

Different cache and seed histories prevent interpreting these figures as
controlled improvement percentages. The dependency-aware candidate reduced
one observed 21-list submission to nine waits, preserved CPU/GPU ordering in
6,561 modeled sequences, and passed alias-boundary checks and both release
and diagnostics compilation. It did not improve gameplay and was withdrawn;
its source remains outside this repository. No screenshots were viewed.

An alternative `VICTORY_WINDOWS_XMEM=native` mode reuses the existing arrangement
of never-committed low graphics pages before their first mapping. This makes
the shared mirror one contiguous section view, accepted by Windows D3D12
without Vulkan. The VM game launch rearranged 2,944 fresh slices, refused no
used slices, and imported 193,986,560 bytes. The synchronous backend, one
resource per region, mirror lifetime, invalidations, and default-off status
are retained. `VICTORY_PORT_CONSTANTS` remains zero. A host reboot outside the
issued commands interrupted the first launch; the previous journal records an
orderly reboot, but its initiating cause is unknown. The original VM, console
login and display mode were restored. A new isolated seed completed the native
trial above, with D3D12, D3D12Core and DXGI verified as the System32 modules.
This establishes a functional native import and completed gameplay, but no
performance gain or image-correctness result. The experimental mode is not
installed in the normal profile. All nine active saves matched both protected
snapshots after host recovery.

### Windows xmem range-batching follow-up

A new default-off candidate allowed preparation reads of disjoint memory
ranges after shared GPU writes, with mapping epochs checked before sending
GPU work. It passed 32,768 two-memory scheduling sequences and the earlier
3,125 sequence regression. The independent-seed VM trial completed with no
mapping-proof abort and no screenshots: enhanced 1920x1080, Series X, grass
1.25, LOD 1.5, texture updates 12, frame generation off, 20 motion samples.
Mean caption time was 118.885 ms (**8.41 native fps**). This showed no gain
over previous shared candidates or the 25.71 fps stable reference. Source
was archived and withdrawn; normal binaries, settings and user saves were
preserved. See [the implementation record](windows-xmem.md#withdrawn-range-batching-experiment)
for submission counts and limits. The 45-native-fps objective remains unmet.

GPU-copy eligibility trials then measured 8.45 and 8.10 native fps with the
same enhanced image settings, each on a separate seed for 20 seconds. Neither
converted any buffer copies: the second candidate still encountered other
CPU preparation, unimported source/destination memory and reads of copied
results. Both were archived and withdrawn. The GPU prelude itself was not
exercised by these gameplay tests. A direct read-only WDDM capability query
confirmed hardware GPU scheduling already enabled on the W7800; no registry
or driver change was made. Normal gameplay was restored without test input,
and all nine saves matched both protected backups again. See
[GPU-copy eligibility trials](windows-xmem.md#gpu-copy-eligibility-trials).
