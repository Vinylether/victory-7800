# Windows xmem prototype

This is an experimental Windows port of the shared-memory approach described
by [VIctory-xmem](https://github.com/lobomfz/VIctory-xmem). It is disabled by
default and has **not yet loaded a playable scene or demonstrated an FPS gain**.
The current blocker is shader conversion, after successful memory import.

## Memory path

Native AMD D3D12 did not accept a composite allocation made from separate
section views. In the Windows W7800 VM, vkd3d-proton 3.1 imports those views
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

The initial scope is buffers below 4 GiB, limited to 512 MiB per region. One
game launch imported 193,986,560 bytes. Textures and other allocations retain
their existing paths. This is not a port of RADV's complete VRAM residency
management; synchronization and host-memory bandwidth can outweigh copy savings.

The separate legacy `VICTORY_PORT_CONSTANTS` and `VICTORY_CARD_AWAKE` switches
remain zero in the normal profile. Do not use the prototype as the stable build.

## Isolated setup

Build `cargo build --locked --release -p victory`. Copy the executable into a
separate candidate directory in the Windows game VM, with these official x64
libraries beside it:

- vkd3d-proton 3.1: `d3d12.dll`, `d3d12core.dll`.
- DXVK 3.2: `dxgi.dll`.

Use a disposable save copy and a private pipeline cache and Vulkan driver cache.
Never point the experiment at normal gameplay saves. Set
`VICTORY_WINDOWS_XMEM=1`, `VICTORY_PORT_CONSTANTS=0`, `VICTORY_CARD_AWAKE=0`,
`VICTORY_FSR_FRAMEGEN=0`, and `RUST_MIN_STACK=33554432`. The larger stack fixes
one conversion failure, but a later recursive conversion still overflows it.
Setting `VICTORY_PIPELINE_BOOK=0` alone does not isolate the native pipeline
library: the candidate needs its own `cache/pipelines` directory.

GPU probes and gameplay were run only inside the Windows VM. Host-side builds,
CPU-only compiler tests and SPIR-V validation do not run the game or use a GPU.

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
integrated. The failure remains unresolved. Do not interpret menu/loading FPS
as gameplay FPS.

For local diagnosis, `VICTORY_PIPELINE_TRACE=1` records driver call/return pairs;
`VICTORY_PIPELINE_EXPORT_DIR` optionally exports compute root signatures and DXIL.
Exports are refused inside this repository. All game-derived shader files,
disassembly, driver caches, screenshots and dumps must stay outside Git.

Next: resolve the remaining converter recursion, load one scene with frame
generation off, then optimize the conservative per-list fences using measured
CPU/GPU dependencies. There is no native 45 fps result yet.
