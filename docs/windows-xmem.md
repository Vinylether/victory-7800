# Windows xmem prototype

This is an experimental Windows port of the shared-memory approach described
by [VIctory-xmem](https://github.com/lobomfz/VIctory-xmem). It is disabled by
default. It now reaches a walking scene, but **has not demonstrated an FPS gain**.
The tested development runtime resolves the three isolated shader conversion
failures. A subsequent upload-budget deadlock fix permits another complete
walking test. A native D3D12 mode also imports the shared heap and reaches
gameplay without Vulkan. Both remain far below the installed renderer.

## Memory path

Native AMD D3D12 does not accept a composite allocation made from separate
section views. Two experimental modes address this differently:

- `VICTORY_WINDOWS_XMEM=native` enables the existing physical-page arrangement
  before the title first maps its low graphics heap. Only fresh, uncommitted
  slices of the same section are exchanged; used pages retain their backing.
  Consecutive section offsets then form one mirror view that Windows D3D12
  accepts directly. A W7800 VM launch imported 193,986,560 bytes this way,
  without replacement D3D12/DXGI libraries. Later scattered ranges can still
  fall back to copies. This mode retains the ordered shared backend and
  does not enable the legacy asynchronous `VICTORY_PORT_CONSTANTS` path.
- `VICTORY_WINDOWS_XMEM=1` preserves scattered physical layouts and uses
  vkd3d-proton with Vulkan `VK_EXT_external_memory_host` (host alignment:
  4096 bytes). This is required for the general composite import below.

`VICTORY_WINDOWS_XMEM=1` selects a separate backend:

1. Inspect the registered 64 KiB title views while holding the registry lock.
   Collect consecutive virtual ranges even if their section offsets are
   scattered, reversed, or belong to different sections.
2. Reserve an independent CPU address range with `VirtualAlloc2`, split its
   placeholders, and map each section range with `MapViewOfFile3`.
3. Import this stable mirror with `OpenExistingHeapFromAddress1`. Use a single
   placed buffer per imported region, including overlapping title views.
4. Keep the mirror alive with the resource and every in-flight shadow. When
   the title remaps its original address, old GPU work retains the old pages.
   Release resource, heap, then CPU mappings.
5. Complete each command list before preparing the next list's CPU reads.
   Publish GPU write invalidations after the fence, without copying shared
   bytes back. Completion is synchronous by default; the asynchronous readback
   relay stays off even with the deferred-wait experiment below.

Further experimental switches are off by default:

- `VICTORY_WINDOWS_XMEM_CBV=1` binds aligned table constant-buffer views directly
  to imported memory. Both GPU alignment and coverage of the 256-byte-rounded
  view are checked; other views retain scratch fills. The list holds the shadow,
  heap and mirror through retirement.
- `VICTORY_WINDOWS_XMEM_BATCH=1` groups read-only lists into a synchronous
  submission. A list with shader writes, readbacks, bottom-of-pipe writes or an
  arbitrary CPU callback ends the group. CPU copies, placed copies and callbacks
  in the next list start a new group, so preparation cannot overwrite bytes an
  earlier list still reads. Every group still waits and publishes invalidations
  before preparing the next one. This does not enable the old asynchronous port.
- `VICTORY_WINDOWS_XMEM_DEFER=1` sends these same conservative groups as retained
  flights and returns to title work while the GPU runs. Before **any** preparation
  of the next submission, it waits for the previous flight and publishes its
  writes. This includes early descriptor synchronization and write-watch asking;
  CPU copies cannot overwrite pending GPU reads, and physical aliases need no
  repeated page-table scan to decide a dependency. A helper completes flights
  even when no further submission arrives. Shared write declarations, common
  resources and direct CBVs remain enabled independently of this scheduling
  choice. Relay, split sending and late stages 2/3 remain off. Repeated lists
  crossing a group boundary fall back to synchronous execution. A failed fence
  wait aborts without publishing completion. This permits CPU/title overlap,
  not simultaneous preparation of multiple shared submissions.
- `VICTORY_WINDOWS_XMEM_BATCH=2` also groups dependent shared GPU writes until
  a CPU read, CPU write or completion publication requires a boundary. Every
  CPU read is a boundary after shared writes, regardless of its virtual address.
  The entire written shadow must still belong to its current imported region,
  have no physical aliases (including heavily aliased pages), and not overlap
  shader-descriptor memory. These proofs are cached once per distinct shadow
  during each group's classification, then checked again before submission.
  They never survive a group. Separate `ExecuteCommandLists` calls preserve
  GPU ordering and buffer-state decay; only CPU fence waits are combined.
  Ordinary GPU copyback, texture readback and bottom-of-pipe publications end
  the group. This is an experimental replacement for the costly earlier
  per-declaration alias scan, not a demonstrated improvement over the stable
  renderer.

With `VICTORY_GPU_TIMINGS=0`, the shared backend logs once-per-second preparation,
wait and copyback totals already collected around submissions. It does not
enable the resource census or per-operation telemetry clocks. The scheduling
regression checks 3,125 CPU/GPU operation sequences without creating a device:

```text
cargo test --locked -p victory-gpu host::shared_schedule_tests::deferred_groups_preserve_cpu_reads_overwrites_and_completion -- --exact
```

The initial scope is buffers below 4 GiB, limited to 512 MiB per region. One
game launch imported 193,986,560 bytes. Textures and other allocations retain
their existing paths. This is not a port of RADV's complete VRAM residency
management; synchronization and host-memory bandwidth can outweigh copy savings.

The recorded W7800 Windows Vulkan census exposes host-visible device-local
memory, `VK_EXT_external_memory_host` and `VK_EXT_pageable_device_local_memory`,
but not `VK_EXT_map_memory_placed`. The original port uses a private RADV alias
ABI to map/migrate title pages at fixed CPU and GPU addresses. Merely selecting
host-visible VRAM on Windows does not reproduce that mapping contract. This
capability evidence rules out using that standard placed-map extension with
the tested driver; it is not proof that every possible Windows driver route is
impossible. The current prototype imports system-memory sections instead.

The separate legacy `VICTORY_PORT_CONSTANTS` and `VICTORY_CARD_AWAKE` switches
remain zero in the normal profile. Do not use the prototype as the stable build.

### Withdrawn range-batching experiment

A subsequent `BATCH=3` candidate allowed CPU reads after shared GPU writes
when their ranges were disjoint. Ordinary refresh/snapshot reads used the
entire shadow span. Whole-shadow generation and alias proofs were captured
under a short mapping read lock. Per-import epochs tracked virtual remaps,
new physical aliases and section-handle reuse before the actual mapping or
lazy-view publication; preparation held no mapping lock. Changed proofs
aborted before GPU submission. CPU copies remained single-list groups.

The candidate passed 32,768 two-memory CPU/GPU ordering sequences, the existing
3,125 ordering sequences, a physical-alias/ABA test, release compilation,
diagnostics compilation and asset policy. Its isolated Windows VM walking
trial retained enhanced 1080p and disabled frame generation. Twenty caption
samples averaged 118.885 ms, or **8.41 native fps**. Nineteen log intervals
covering the route counted 39,861 lists in 20,577 groups (1.94 lists/group),
with mean logged per-frame preparation 41.61 ms, fence wait 54.18 ms and
copyback 10.53 ms. No mapping-proof abort occurred. Counts are submission
counts, not milliseconds saved or a controlled speedup measurement.

There was no demonstrated improvement over the earlier shared candidates,
and performance remained far below the stable 25.71 fps reference. The
candidate was archived outside the repository and withdrawn; **BATCH=3 is
not implemented in this tree**. No experimental binary was installed. The
normal game and unchanged configuration were restored, all nine user saves
matched both backups, and no screenshots were viewed. Further work needs
to address preparation/copy dependencies and the Windows memory path; this
result does not establish that range checks alone can approach 45 fps.

### GPU-copy eligibility trials

Two further candidates attempted to move shared-to-shared CPU buffer copies
into GPU preludes interleaved with their original lists. They retained mirrors
through fence completion and checked mapping epochs before submission. The
first required a list with no other CPU reads or writes. The second allowed
disjoint CPU read ranges (whole shadows for refreshes/snapshots) and normal
completion publications; arbitrary CPU work and placed-copy preparation still
prevented conversion. A changed classification fell back to single-list
submission before preparation. The model checked 32,768 operation sequences,
including dependent copy chains and preceding shader writes; copy bounds and
physical-alias/ABA checks also passed. Release/diagnostics builds and policy
checks passed.

Both independent-seed Windows VM walking trials retained enhanced 1080p and
disabled frame generation, with 20 caption samples and no screenshots:

| Candidate | Mean ms | Native fps | Converted copies in motion log intervals |
| --- | ---: | ---: | ---: |
| No CPU reads in a copied list | 118.275 | 8.45 | 0 |
| Disjoint CPU reads allowed | 123.405 | 8.10 | 0 |

For the second candidate, 19 motion log intervals recorded 1,935 refusals for
other CPU preparation, 438 for missing shared imports and 167 for reads of a
copy's destination. These counts include repeated classification of the same
list. Preparation/fence wait/copyback averaged 42.72/55.47/11.44 ms per logged
frame. No copy was converted, so these trials **do not validate the new GPU
command path or measure its speed**. Both candidate patches were archived
outside the repository and withdrawn. No GPU-copy switch is implemented in
this tree. Further copy offloading must handle the actual CPU dependencies
and source allocations, not just shared-to-shared copies in isolated lists.

A read-only native WDDM query then reported hardware GPU scheduling already
supported and enabled on the passed-through W7800 (`KMTQAITYPE_WDDM_2_7_CAPS`,
raw flags 11). The registry had no explicit `HwSchMode` value; that absence
was not evidence that scheduling was disabled. No scheduling setting or
driver was changed. The source is `scripts/windows-gpu-scheduler-probe.cpp`:
build with MSVC and link `dxgi.lib gdi32.lib`, then run **in the VM** with
`VICTORY_WINDOWS_XMEM_TEST=1`. It creates no D3D12 workload and prints JSON.

The normal executable/configuration were restored and all nine user saves
matched both protected snapshots. The 45-native-fps target remains unmet.

## Isolated setup

Build `cargo build --locked --release -p victory`. Copy the executable into a
separate candidate directory in the Windows game VM. For `native`, use the
system D3D12/DXGI runtime, with no replacement DLLs beside the executable.
For mode `1`, place these x64 libraries beside it:

- The pinned vkd3d-proton development build below: `d3d12.dll`, `d3d12core.dll`.
- DXVK 3.2: `dxgi.dll`.

Use a disposable save copy and a private pipeline cache and Vulkan driver cache.
Never point the experiment at normal gameplay saves. Set
`VICTORY_WINDOWS_XMEM=native` or `1`, `VICTORY_PORT_CONSTANTS=0`, `VICTORY_CARD_AWAKE=0`,
`VICTORY_FSR_FRAMEGEN=0`, and `RUST_MIN_STACK=33554432`.
Setting `VICTORY_PIPELINE_BOOK=0` alone does not isolate the native pipeline
library: the candidate needs its own `cache/pipelines` directory.

GPU probes and gameplay were run only inside the Windows VM. Host-side builds,
CPU-only compiler tests and SPIR-V validation do not run the game or use a GPU.

## Tested development runtime

The working shader converter is newer than official vkd3d-proton 3.1. Tested
source revisions (apply the budget-lock fix below before building):

| Component | Commit |
| --- | --- |
| vkd3d-proton | `0959f0e49d67d28d02f3dcc529435dfbeefb5d1c` |
| dxil-spirv | `7ce4a2d2aae92fd4a078c10a59178bafa0668af0` |
| dxbc-spirv | `ffb2ce3d07acbeebcc0599a6de97c6972a5cea4e` |
| glslang | `d1af4663be4afac702c852479b233a93272165b9` |
| Vulkan-Headers | `d277a0a3cda9c682708c93279f0c72cd6b0ae3f3` |

The vkd3d source needs its `subprojects/dxil-spirv` and Khronos header trees;
dxil-spirv needs `subprojects/dxbc-spirv` and `third_party/spirv-headers`.
Build in an x64 MSVC environment with Meson, Ninja, glslang and widl on PATH:

```text
powershell -ExecutionPolicy Bypass -File scripts\patch-vkd3d-budget.ps1 -SourceRoot <vkd3d-proton-directory>
set CC=cl
set CXX=cl
meson setup build vkd3d-proton --buildtype release -Db_vscrt=mt -Denable_tests=false -Denable_extras=false --backend ninja
meson compile -C build -j 16
```

The tested build used MSVC 14.44.35207, static CRT, and MSYS2 UCRT64 widl
14.0.0.r770.g7e515116e. The DLLs identify as 3.2.0 development. Their SHA-256s:

```text
d3d12.dll      205d20e255a81f2c51ba5571a548294384325911ab62c75a772a473b32e93751
d3d12core.dll  e06ee0e0315183d967a181ab3e424143549cb2e785d680673324cb7be9c0557b
```

The original unpatched core hash was
`3db3b27b5bf0d220dc2a568135fe7e0e2689a6ad25bfd929bfa721c9ccdb6ede`.
DLLs and third-party build trees are not committed here.

## Upload-budget deadlock fix

The scene-loading null write was the title's deliberate watchdog termination.
The same failure occurred with xmem disabled. CPU stack sampling identified
`vkd3d_try_allocate_device_memory` waiting for its budget lock while creating
an upload buffer. Relinking with a linker map left the entire code section
byte-identical, allowing those stack addresses to be resolved without guessing.

In the pinned upstream source, exhausted or failed ReBAR allocation candidates
release the budget lock. The accounting cleanup then assumes a budgeted
attempt still owns it, and releases it a second time. On Windows this corrupts
the SRW lock state; a later allocation waits indefinitely. The patch reacquires
the lock on failed attempts before accounting cleanup releases it. Successful
budgeted allocations retain the existing path and budget accounting.

`scripts/patch-vkd3d-budget.ps1` checks the exact source hashes and is idempotent.
The synthetic reproducer is `scripts/windows-upload-budget-probe.cpp`:

```text
cl /O2 /EHsc /MT scripts\windows-upload-budget-probe.cpp /Fe:target\windows-upload-budget-probe.exe
```

Copy the probe beside the runtime DLLs in the Windows VM, then set
`VICTORY_WINDOWS_XMEM_TEST=1` and run it there. It allocates sixteen 256 MiB
upload buffers, checks their contents and releases them, with a 20-second
process timeout. On the W7800 VM:

| Runtime | Result |
| --- | --- |
| Original core | Hangs starting allocation 12, with 3072 MiB already held; exit 124 |
| Original core, `VKD3D_CONFIG=no_upload_hvv` | PASS |
| Patched core, default memory selection | 4096 MiB allocated; content and release checks PASS |

The probe contains no game data or shaders. Disabling ReBAR uploads was used
only to isolate the failure; the patched candidate retains them. The patch
targets vkd3d-proton, an LGPL-2.1-or-later project, and preserves its notices.

## Evidence and remaining work

The synthetic Windows VM probe confirmed CPU-to-GPU reads and compute UAV
writes visible to the CPU without copyback. It remapped the original title
address and closed the old section handle before submitting GPU work: the GPU
still accessed the original pages, while replacement pages stayed unchanged.
The source is `scripts/windows-xmem-probe.cpp`; build from an x64 MSVC prompt:

```text
cl /O2 /EHsc /MT scripts\windows-xmem-probe.cpp /Fe:target\windows-xmem-probe.exe /link onecore.lib d3dcompiler.lib
```

Copy that executable beside the private runtime libraries in the Windows VM,
set `VICTORY_WINDOWS_XMEM_TEST=1`, and run it there.

Three focused composite-layout/lifetime/import tests passed in the VM. The
shader interpreter regression compares writes, return behavior and exit phi
values before and after guarded-loop restructuring and optimization. A second
case rejects a transformation when a value is missing on the abort path.

Two isolated shader failures have fixes in the experimental translator:

- Merge normal loop exit and iteration-limit exit before selecting their
  original destinations. This keeps the existing iteration cap and writes.
- Give each guard a separate discard/return block. A shared return across
  unrelated selections made the converter produce an unterminated SPIR-V block.

The corrected standalone samples passed SPIR-V validation and W7800 PSO
creation. The next game launch advanced beyond them, then encountered recursive
stack overflow in `d3d12core.dll` during a later compute PSO. That failure also
reproduces with standalone PSO creation, without shared allocations or gameplay.
LLVM loop simplification and LCSSA let that standalone PSO compile, but its
SPIR-V still fails structured-exit validation, so that workaround was not
integrated. The newer converter listed above replaces the failing structurizer:
all three isolated samples now pass actual W7800 pipeline creation in the VM
(0.460, 0.066 and 0.585 seconds), and their emitted SPIR-V passes
`spirv-val --target-env vulkan1.3`. The shared-memory/remap compute probe also
passes with this runtime. These tests establish compilation and memory-sharing
behavior, not full shader semantic equivalence or rendering correctness.

The first game run completed a 30-second walking test with frame generation
off, but mostly reported about 2 fps while pipelines were still being made.
A fresh-seed diagnostic run subsequently completed 20 seconds of walking:
caption samples averaged 232.625 ms (approximately 4.30 fps); later, warmer idle
scene intervals were about 7–8 fps. These are separate measurements, not a
controlled speedup. Around those warmer intervals, CPU preparation took about
40 ms/frame and submission waits 60–80 ms/frame. One intervening restart failed
in title code with a watchdog null write during loading.
The combined batching/direct-CBV candidate reproduced that loading exception
both with diagnostic timing enabled and disabled. Neither attempt reached a
walking measurement, so no performance benefit is established for these flags.
With the budget-lock fix, the combined candidate completed a fresh 20-second
walking trial: 107.08 ms average caption time, approximately 9.34 native fps,
with frame generation off. This establishes a completed trial, not a controlled
improvement percentage: shader-cache state and the earlier profiling differ.
An FG-off native D3D12 baseline measured 38.893 ms (25.71 fps) over 30 seconds
of walking. The patched Vulkan runtime with xmem disabled completed 20 seconds
at 242.825 ms (4.12 fps). These are short caption-based measurements with
different cache/seed histories, not a controlled speedup ratio. They show that
the translation path itself needs attention, beyond the shared-memory waits.

A dependency-aware grouping experiment reduced one observed 21-list batch
to nine waits. CPU observation/order simulations and alias-boundary checks
passed, but the 20-second walking result was 564.185 ms (1.77 fps). Its source
was archived outside the repository and withdrawn. The replacement batch mode
`2` described above caches the full-shadow proof within each group.

The native shared-memory mode subsequently completed 20 seconds of walking
at 113.5 ms (8.81 fps), with the same enhanced settings and frame generation
off. Its D3D12, D3D12Core and DXGI modules were all verified under Windows
System32. The first native launch had been interrupted by an external host
reboot before gameplay; the completed run used a new seed after restoring the
VM and console login. There is no demonstrated native-backend performance
gain, and no visual correctness claim from these screenshot-free tests.

Two follow-up native trials used the same enhanced 1920x1080 Series X settings,
grass 1.25, LOD 1.5, texture updates 12 and frame generation off. Both completed
20 seconds of walking from independent test-save copies:

| Scheduling | Mean caption time | Native FPS |
| --- | ---: | ---: |
| Deferred completion, batch 1 | 120.435 ms | 8.30 |
| Deferred completion, cached dependency batch 2 | 115.385 ms | 8.67 |

These are short caption measurements with different cache/launch histories,
not a controlled speedup. Neither beats the prior 8.81 FPS synchronous native
trial or the 25.71 FPS installed-renderer baseline. Coarse live frame totals
still show roughly 33-43 ms preparing, 48-58 ms waiting and 9-12 ms handling
write publication/copyback, depending on scene/time. Moving completion alone
and avoiding repeated alias scans do not solve the cost. Both switches remain
experimental and disabled by default; neither was installed in the normal
profile. No screenshot was taken or viewed in these two trials.

A further experiment overlapped earlier read-only flights with preparation that
did not write title memory. Every pending shader write, copyback, readback or
completion publication retained the barrier, as did any new CPU copy or callback,
regardless of virtual-address overlap. A CPU-only simulation of 7,776 sequences,
including physical aliases, preserved serial observations and publication order.
Release compilation, diagnostics checking and asset policy passed.

The same enhanced FG-off 20-second walking trial measured 125.110 ms (7.99 FPS).
In 19 coarse log intervals covering the sampled motion, 1,121 preparations
overlapped readers while 13,749 retained barriers: about 7.5% avoided a wait.
Those are submission counts, not milliseconds saved. Logged per-frame costs
averaged 44.73 ms preparing, 56.35 ms waiting and 11.64 ms handling copyback/write
publication. Cache and launch histories still differ, so these measurements do
not isolate a causal slowdown. They do not establish an FPS gain either. The
experiment was archived outside the repository and withdrawn; there is no
defer mode `2` in the retained source. Normal gameplay and saves were restored.
Further work needs to address the dominant writer dependencies or the memory
backend, rather than assuming overlap of read-only batches will reach 45 FPS.

### Withdrawn bounded fence polling

A native candidate first checked the fence value and then polled for at most
500 microseconds before registering the original event wait. The helper,
synchronous submission and deferred settlement paths used it. An exact CPU
test rejected `UINT64_MAX` (device removal) as successful completion; release,
diagnostics and asset checks passed.

The enhanced FG-off 20-second walking trial measured 115.620 ms, or 8.65 FPS.
Across 19 log intervals in the sampled motion, 1,643 checks found an already
completed fence, 18,051 completed during polling and 6,781 used events. Summed
polling time across helper and submission threads was 6.30 seconds; this is
thread time spent, not wall time saved. Coarse per-frame averages were 41.35 ms
preparation, 52.63 ms waits and 10.16 ms write publication/copyback. The result
does not establish a gain over the previous cached-batch trial (8.67 FPS),
and remains far below the installed renderer's 25.71 FPS reference. Cache and
launch histories differ. The polling experiment was archived and withdrawn.

### Withdrawn explicit conditional CPU copies

`CopyMemoryToMemoryX` previously fell back to an opaque `Step::Run` callback.
Its addresses were known at recording, but submission treated it as an
arbitrary write anywhere: every callback ended the write-watch asking and a
shared group. An experimental `VICTORY_WINDOWS_XMEM_TYPED_COPIES=1` instead
recorded `Step::CheckedCopy(destination, source, length)`. This remained a CPU
copy, retained both full-range committed checks at submission, and permitted
overlapping ranges, exactly like the original fallback. The ordinary card-step
planner did not lift it to GPU copy commands.

The destination was journaled explicitly. A destination without a complete
physical non-alias proof still reset the journal; descriptor invalidation,
refresh ordering and CPU-write group boundaries stayed conservative. An exact
CPU-only regression checked both overlap directions and verified that a
partially uncommitted source or destination left the committed destination
bytes unchanged.

The enhanced FG-off 20-second walking trial measured 124.800 ms (8.01 FPS).
The 19 sampled log intervals reported zero successful conditional copies and
zero bytes. These counters do not distinguish absent calls from copies skipped
by the committed-range guard. No benefit was established; the source was
archived and withdrawn. Preparation, waits and copyback/publication averaged
44.33, 55.22 and 11.90 ms per logged frame respectively.

### Direct comparison after placed copies

`VICTORY_WINDOWS_XMEM_COMPARE=1` replaces the extra allocation and readback
copy used to check a placed copy's CPU destination with a guarded AVX2 equality
comparison. It retains the original byte-equality check and does not assume
that a successful write proves later equality. Missing pages or disabled safe
copy/AVX2 support fall back to the original read-and-compare path. The assembly
touches only the requested bytes, modifies no memory and uses the existing
exception-handler redirection mechanism. This experimental flag is off by
default and requires Windows xmem.

An exact CPU-only regression covers lengths and unaligned starts, differences
in the first/middle/final bytes, ranges ending at a protected page, and faults
on either comparison operand in both scalar and vector instructions.

The enhanced FG-off 20-second walking trial measured 130.120 ms (7.69 FPS).
Its 19 sampled log intervals completed 2,996 direct comparisons over 13,362,142
requested bytes, with zero fallbacks. This confirms that the game exercised
the path and avoided those temporary allocations and copies. The volume is
small compared with the frame's remaining work: coarse averages were 47.68 ms
preparation, 56.98 ms waits and 11.10 ms copyback/publication. No FPS improvement
is established, and different cache/launch histories prevent attributing the
difference to this change alone. The guarded primitive remains opt-in for
further backend work; it was not installed in the normal game. All three trials
in this continuation were screenshot-free and used independent save copies.

### Withdrawn private-copy batching

Two further native candidates tried to remove waits for CPU copies whose
destinations were outside the imported memory. Both used per-region mapping
epochs, including notification before physical alias creation and section
handle reuse. Whole-import uniqueness was cached by epoch. GPU reads as well
as writes required a current import proof, and ordinary writeback/completion
publications retained group boundaries. CPU-only ordering simulations and
physical-alias/ABA checks, release builds and diagnostics checking passed.

The first candidate required CPU destinations above 4 GiB. The second used
the actual imported envelope, protected earlier buffer/texture/staging reads
from later CPU overwrites, and separately monitored private destinations
through preparation. Its 32,768-sequence test modeled mutable private GPU
inputs instead of assuming every CPU snapshot was independent. In both trials
the new private-copy path admitted zero operations, so the game did not
exercise that relaxation of ordering.

| Candidate | Mean caption ms | Native FPS | Lists/group |
| --- | ---: | ---: | ---: |
| Above-4-GiB destinations | 128.420 | 7.79 | 1.307 |
| Actual import envelope and prior-read checks | 121.550 | 8.23 | 1.318 |

Each used the same enhanced settings, FG off and a 20-second independent-seed
walking sample. In the second trial's 19 sampled log intervals, 8,944 repeated
copy classifications were refused by the mapping proof, zero by the shared
envelope and zero by descriptor overlap. Mapping refusal includes missing
registry coverage, multiple aliases, non-contiguous sections, busy mapping
locks or invalidated proofs; these counters do not distinguish them. There
was no preparation-proof abort. Coarse frame averages were 44.14 ms preparing,
52.20 ms waiting and 10.06 ms handling copyback/publications. Neither trial
establishes an FPS gain; launch/cache histories differ. Both were archived
outside the repository and withdrawn, including experimental batch mode `4`.

A ten-sample, per-process Windows GPU Engine counter query during the second
trial's **scene warmup**, before its walking window, reported mean 3D utilization
36.8% (maximum 44%) and copy-engine utilization 1.4%. It is additional scheduling
evidence, not a measurement of GPU load across the walking trial and not proof
of a single bottleneck. No screenshot was taken or viewed. The next useful
step is to distinguish the mapping-proof refusals before attempting to relax
CPU-write boundaries again; treating all of them as physical aliases would
not be supported by this evidence.

The normal installed renderer remains faster than the shared candidates. Do not interpret loading FPS
as gameplay FPS or install this experimental runtime into the normal profile.

For local diagnosis, `VICTORY_PIPELINE_TRACE=1` records driver call/return pairs;
`VICTORY_PIPELINE_EXPORT_DIR` optionally exports compute root signatures and DXIL.
Exports are refused inside this repository. All game-derived shader files,
disassembly, driver caches, screenshots and dumps must stay outside Git.

Next: reduce shared-memory synchronization without losing CPU/GPU ordering.
Simply removing Vulkan did not establish a gain. Any trial targeting more than
30 native fps must also revisit the title's frame limiter once rendering cost
is low enough; the earlier 60 Hz title-rate trial did not improve the stable
renderer. There is no native 45 fps result yet.
