# Source and attribution

The base is a source snapshot of [readmet3xt-lab/foxhound](https://github.com/readmet3xt-lab/foxhound), commit `297f58aee64f5141e6601909702ffeaf264565fc`. The downloaded archive's SHA-256 is `3e9a464200dfdfb9ec280539a9d9f80e1537cbc18b4e699fbadaa382e77a4e20`. The original local checkout used SHA-256 Git objects, so upstream's SHA-1 history was not fetched into it. The initial commit records the snapshot, followed by local changes. Publishing uses a SHA-1 checkout converted through Git fast-export/fast-import for GitHub compatibility. Original licenses and third-party notices remain in place.

Local work includes optional telemetry clocks, vector copies of guarded memory, a cache of immutable descriptor shapes, FSR initialization ordering, native 1080p output with the Series X preset, exact FSR provider selection, and on-demand stack sampling. Experimental switches are not evidence of a measured performance improvement.

Adapted work:

- Dynamic list-view raw descriptor ownership fix: [nazesaria/VIctory PR 55](https://github.com/nazesaria/VIctory/pull/55), head `cac3a76017f5d6f05f3dfe7d871ebab22d9d7715`, author pepebariri. Upstream references: NVIDIA `6b2ae8c7`, RB-404/VIctory-NVIDIA-AMD `1c07606b`. Retains the AMD descriptor layout guard and adds tests for the CPU-only list-view heap. It does not ask D3D12 to create unaligned raw views.
- Host PC FidelityFX path: [Marvisak/VIctory PR 2751](https://github.com/Marvisak/VIctory/pull/2751), adapted to foxhound's host interfaces; version override and validation added locally.
- Native output and UI layout: foxhound's existing DexNom-derived native output path, plus the PR3774 port previously tested in the AMD-FSR3-1080 candidate. Relevant source comments retain attribution.

All adaptations follow the original GPL-3.0-or-later source licensing. AMD DLLs, game files, caches, saves and gameplay screenshots are not distributed here.
