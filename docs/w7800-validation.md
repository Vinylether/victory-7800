# Validation record

Driving 30 fps is still under validation. Historical stationary and walking measurements do not establish this target.

At the user's request, extended route validation was stopped in favor of direct CPU optimization. The latest build additionally keeps one refresh job on the submitting thread, replaces per-job completion mutexes with an atomic completion counter and a final-worker notification, walks sorted dirty-page history once, updates block bitmaps a word at a time, and avoids releasing/reacquiring the guard lock when no Windows query is needed. These change bookkeeping and scheduling, not rendering settings or synchronization requirements. Twenty targeted tests passed, including overlapping batches, copied bytes, page-history equivalence, bitmap boundaries and aliased view writes; the release build passed. No measured driving FPS gain is claimed for these latest changes.

The shipped profile enables 32 retirement shards and disables GPU keep-awake. Test input is disabled in the normal profile. The accepted resolution, Series X preset and runtime quality parameters are retained.

The accepted quality reference uses native 1920×1080 rendering and output, Series X, runtime grass 1.25, LOD 1.5 and texture updates 12, with the PC FSR 3.1.6 provider and frame generation. The accepted executable SHA-256 is `889848585656bc884392a419fe471125a015c81c6c0567a069f1285126d8a736`. The user confirmed the corrected image and tree visibility.

The dynamic list-view descriptor fix passed both targeted tests on W7800, including the actual descriptor layout correction. The analog test controller passed expiry, focus-loss and malformed-input tests. The sharded retirement queue passed concurrent producers, completion ordering and exactly-once release tests. GPU completion numbering and the existing safety lag are unchanged.

In two diagnostic samples of approximately 35,000 stacks each, retirement lock contention appeared in 2045 samples before sharding and 17 afterward. Scenes were not identical; this demonstrates removal of the targeted contention, not an FPS improvement percentage. The switch is optional (`VICTORY_RETIRE_SHARDS`, 1–32, default 1).

During startup investigation, three launches with GPU keep-awake enabled lost the device, including the accepted executable. Disabling the pipeline library did not fix it. Subsequent launches with keep-awake disabled entered gameplay successfully. This implicates that path but does not establish the driver-level root cause.

A 90-second road diagnostic with frame generation averaged about 33.2 desktop updates per second, with a minimum one-second bucket of 29. It included profiling and periods blocked by an obstacle, so it is excluded from driving acceptance. No 30 fps driving guarantee or deployment is claimed from it.

Rollback: restore the previously backed-up executable and matching settings. The native quality and descriptor fix should remain. Setting `VICTORY_RETIRE_SHARDS=1` selects a single producer queue; the normal profile does not enable file-driven test input.
