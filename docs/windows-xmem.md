# Windows xmem prototype

This is an experimental Windows port of the shared-memory approach described
by [VIctory-xmem](https://github.com/lobomfz/VIctory-xmem). It is disabled by
default. It now reaches a walking scene, but **has not demonstrated an FPS gain**.
The tested development runtime resolves the three isolated shader conversion
failures. Performance and repeatable scene loading remain unfinished.

## Memory path

Native AMD D3D12 did not accept a composite allocation made from separate
section views. In the Windows W7800 VM, vkd3d-proton imports those views
using Vulkan `VK_EXT_external_memory_host` (host alignment: 4096 bytes).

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
   bytes back. Late submission and the asynchronous readback relay are off.

Two further experimental switches are off by default:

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

The initial scope is buffers below 4 GiB, limited to 512 MiB per region. One
game launch imported 193,986,560 bytes. Textures and other allocations retain
their existing paths. This is not a port of RADV's complete VRAM residency
management; synchronization and host-memory bandwidth can outweigh copy savings.

The separate legacy `VICTORY_PORT_CONSTANTS` and `VICTORY_CARD_AWAKE` switches
remain zero in the normal profile. Do not use the prototype as the stable build.

## Isolated setup

Build `cargo build --locked --release -p victory`. Copy the executable into a
separate candidate directory in the Windows game VM, with these x64
libraries beside it:

- The pinned vkd3d-proton development build below: `d3d12.dll`, `d3d12core.dll`.
- DXVK 3.2: `dxgi.dll`.

Use a disposable save copy and a private pipeline cache and Vulkan driver cache.
Never point the experiment at normal gameplay saves. Set
`VICTORY_WINDOWS_XMEM=1`, `VICTORY_PORT_CONSTANTS=0`, `VICTORY_CARD_AWAKE=0`,
`VICTORY_FSR_FRAMEGEN=0`, and `RUST_MIN_STACK=33554432`.
Setting `VICTORY_PIPELINE_BOOK=0` alone does not isolate the native pipeline
library: the candidate needs its own `cache/pipelines` directory.

GPU probes and gameplay were run only inside the Windows VM. Host-side builds,
CPU-only compiler tests and SPIR-V validation do not run the game or use a GPU.

## Tested development runtime

The working shader converter is newer than official vkd3d-proton 3.1. Tested
source revisions (upstream sources built without code changes):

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
set CC=cl
set CXX=cl
meson setup build vkd3d-proton --buildtype release -Db_vscrt=mt -Denable_tests=false -Denable_extras=false --backend ninja
meson compile -C build -j 16
```

The tested build used MSVC 14.44.35207, static CRT, and MSYS2 UCRT64 widl
14.0.0.r770.g7e515116e. The DLLs identify as 3.2.0 development. Their SHA-256s:

```text
d3d12.dll      205d20e255a81f2c51ba5571a548294384325911ab62c75a772a473b32e93751
d3d12core.dll  3db3b27b5bf0d220dc2a568135fe7e0e2689a6ad25bfd929bfa721c9ccdb6ede
```

DLLs and third-party build trees are not committed here.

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
in title code with a null-pointer write during loading; its cause is unknown.
The combined batching/direct-CBV candidate reproduced that loading exception
both with diagnostic timing enabled and disabled. Neither attempt reached a
walking measurement, so no performance benefit is established for these flags.
The normal installed renderer remains faster. Do not interpret loading FPS
as gameplay FPS or install this experimental runtime into the normal profile.

For local diagnosis, `VICTORY_PIPELINE_TRACE=1` records driver call/return pairs;
`VICTORY_PIPELINE_EXPORT_DIR` optionally exports compute root signatures and DXIL.
Exports are refused inside this repository. All game-derived shader files,
disassembly, driver caches, screenshots and dumps must stay outside Git.

Next: isolate the intermittent title-code loading failure, then measure batching
and direct CBVs, distinguish Vulkan backend cost from shared-memory bandwidth
cost, and reduce synchronization without losing CPU/GPU ordering. There is no
native 45 fps result yet.
