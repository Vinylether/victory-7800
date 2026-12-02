# Validation record

The current target is 60 displayed fps while walking, including FSR frame generation, with native fps recorded separately. It has not been achieved. The earlier driving 30 fps target also remains unverified.

## Walking optimization, December 1, 2026

All trials keep native 1920x1080, Series X, grass 1.25, LOD 1.5, texture updates 12, PC FSR 3.1.6 and the accepted AMD descriptor fix. Each starts from a separate copy of the same save and walks forward/backward with camera sweeps for 60 seconds. DXGI desktop duplication measures actual desktop updates; title FPS is not multiplied by two. The reported window is seconds 30 through 63, excluding the initial optional 20-second stack sample. No accumulated desktop frames were missed in the recorded windows. Small single-run differences are not proof of a speedup.

| Trial | Display average | Lowest 5-second average | Native average | Decision |
| --- | ---: | ---: | ---: | --- |
| Installed synchronization baseline | 40.36 | 36.8 | 20.18 | Reference |
| Four refresh workers, no early wake, alias range scan | 39.88 | 35.4 | 19.97 | No average gain |
| Bitmap batching, hot pages kept open 200 ms | 28.42 | 25.2 | 14.01 | Rejected; more copying |
| Bitmap batching, 16 joined parts / 96 lists | 40.30 | 32.0 | 19.85 | No gain; retain 8 / 48 |
| Bitmap batching, hot-page interval disabled | 31.30 | 27.0 | 15.84 | Rejected; retain 50 ms |
| Atomic pool, eight refresh workers, no early wake | 41.06 | 38.2 | 20.60 | Small single-run difference; below target |
| Atomic pool, 128-byte copy loop, 12 translation workers | 39.00 | 28.4 | 19.32 | Rejected; restore original copy loop and 8 translation workers |

The selected configuration uses the atomic-pool build, eight translation workers and the default eight refresh workers, a 50 ms hot-page interval, 8 joined parts / 48 lists, and `VICTORY_PASSES_HOT=0`. The 41.06 fps result is a short trial, not a sustained guarantee or an established percentage improvement over 40.36 fps. Its lowest one-second bucket was 35 fps.

Source changes for this work replace repeated physical-page tree lookups with an ordered range scan, publish protection bits one word at a time, and update wholly lazy protection spans as ranges. The landing/descriptor pool claims jobs with an atomic counter instead of a mutex for each job, retaining the mutex for batch publication, participant lifetime and completion. The wider copy-loop experiment was removed along with the 12-worker setting.

Twelve targeted correctness tests passed for the retained changes: alias lookup equivalence, bitmap and lazy-view boundaries, concurrent guarded writes, pool exactly-once execution, completion before borrowed callbacks expire (including panics), and memory landing/merge behavior. The release build and asset policy check passed. These tests establish those properties, not the 60 fps performance target.

## Earlier driving work

At the user's request, extended route validation was stopped in favor of direct CPU optimization. The latest build additionally keeps one refresh job on the submitting thread, replaces per-job completion mutexes with an atomic completion counter and a final-worker notification, walks sorted dirty-page history once, updates block bitmaps a word at a time, and avoids releasing/reacquiring the guard lock when no Windows query is needed. These change bookkeeping and scheduling, not rendering settings or synchronization requirements. Twenty targeted tests passed, including overlapping batches, copied bytes, page-history equivalence, bitmap boundaries and aliased view writes; the release build passed. No measured driving FPS gain is claimed for these latest changes.

The shipped profile enables 32 retirement shards and disables GPU keep-awake. Test input is disabled in the normal profile. The accepted resolution, Series X preset and runtime quality parameters are retained.

The accepted quality reference uses native 1920×1080 rendering and output, Series X, runtime grass 1.25, LOD 1.5 and texture updates 12, with the PC FSR 3.1.6 provider and frame generation. The accepted executable SHA-256 is `889848585656bc884392a419fe471125a015c81c6c0567a069f1285126d8a736`. The user confirmed the corrected image and tree visibility.

The dynamic list-view descriptor fix passed both targeted tests on W7800, including the actual descriptor layout correction. The analog test controller passed expiry, focus-loss and malformed-input tests. The sharded retirement queue passed concurrent producers, completion ordering and exactly-once release tests. GPU completion numbering and the existing safety lag are unchanged.

In two diagnostic samples of approximately 35,000 stacks each, retirement lock contention appeared in 2045 samples before sharding and 17 afterward. Scenes were not identical; this demonstrates removal of the targeted contention, not an FPS improvement percentage. The switch is optional (`VICTORY_RETIRE_SHARDS`, 1–32, default 1).

During startup investigation, three launches with GPU keep-awake enabled lost the device, including the accepted executable. Disabling the pipeline library did not fix it. Subsequent launches with keep-awake disabled entered gameplay successfully. This implicates that path but does not establish the driver-level root cause.

A 90-second road diagnostic with frame generation averaged about 33.2 desktop updates per second, with a minimum one-second bucket of 29. It included profiling and periods blocked by an obstacle, so it is excluded from driving acceptance. No 30 fps driving guarantee or deployment is claimed from it.

Rollback: restore the previously backed-up executable and matching settings. The native quality and descriptor fix should remain. Setting `VICTORY_RETIRE_SHARDS=1` selects a single producer queue; the normal profile does not enable file-driven test input.
