//! Renderer port #1: the title's 32-bit graphics heap as the card's own
//! memory (`VICTORY_PORT_CONSTANTS`, off by default).
//!
//! What the title does (the title's executable, the routine at image
//! +0x1e86440, reached at its start): one `XMemVirtualAlloc` of the five
//! sizes it is given together (kind 0x42000: a reservation of 64 KiB
//! pages, flags 7: graphics memory below 4 GiB, 185 MB at 0x34310000 in
//! every run so far), split into five placeholders (`VirtualFree` with
//! `MEM_PRESERVE_PLACEHOLDER`), each turned into graphics memory of its own
//! protection (`XMemVirtualAlloc`, kind 0x20406000, flags 0x27); then ONE
//! `XMemAllocatePhysicalPages` for all their pages and five
//! `XMemMapPhysicalPages`, in order, each from the next page of that one
//! array. `xmem` makes one section of all the pages, so the whole
//! reservation is one stretch of one section: views that follow one
//! another in memory and in the section alike. The title's 174 MB buffer at
//! 0x34e10000 (where its ring of constants lies, and what the skinning
//! passes write through one view of all of it) is in it; it is never
//! tile-mapped (`CopyPageMappings` maps the GPU heap's pages, not these).
//!
//! What the layer did with it: a host copy in the card's memory, the title's
//! writes found and sent up (17 MB a frame in ~600 pieces), what shaders
//! wrote fetched back and merged, and every constant buffer read out of it
//! (~6,000 fills a frame) either waited for flights or done on the card
//! from the copy.
//!
//! What is done here instead: the stretch is mapped once more, at an
//! address of ours (a view of the same section: the same physical pages),
//! and opened as a host heap there (`OpenExistingHeapFromAddress1`); title
//! buffers and windows of title memory in it are buffers placed in that
//! heap ([`crate::shadow::Shadow`]'s in-place form): the card reads and
//! writes the title's bytes where the title wrote them. Nothing is tracked,
//! sent up, fetched back or compared for it, and no compare or hash pass
//! of ours ever runs over it (they are for copies in the card's memory:
//! one such pass over memory shared with the PC removed the device on
//! another tree). No tile mapping is ever made into this heap (that removes
//! the device).
//!
//! Why our own view: a heap opened from an address holds the pages it was
//! opened on: the title could not unmap, decommit or protect them while it
//! stands. Opened on our view, the title's own views stay free to change.
//! When the title maps other pages at such an address, what is in place
//! there is let go (`crate::inplace::title_memory_freeing`) and the region
//! forgotten; the view of ours stays (shortcut: it is never unmapped, a
//! few hundred MB of address space at most).
//!
//! What it assumes: the CPU steps of ours that read this memory at
//! submission (fills of constant buffers, the title's buffer copies done on
//! the CPU) read what the title's CPU wrote, not what a submission still in
//! the air writes there: in place nothing tells the flights' writes, so
//! nothing waits for them. The title's constants are its CPU's; how many
//! such steps there are is on the frame-rate line ([`log`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows_sys::Win32::System::Memory as mem;

use crate::inplace::{Placed, cover, stretch};

const K64: u64 = 64 << 10;

/// The ported memory lies below this: the title's graphics memory for
/// 32-bit addresses, which only that heap is.
const LOW: u64 = 1 << 32;

/// The most bytes of one region: its pages are locked into the PC's memory
/// while the heap stands.
const MOST: u64 = 512 << 20;

/// `VICTORY_PORT_CONSTANTS`: `1` turns renderer port #1 on (title buffers
/// and windows of title memory in the title's 32-bit graphics memory, view
/// memory that is one stretch of a section, used in place); unset or
/// anything else: off, everything as before.
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // Read once, here: the switch of renderer port #1.
    shared() || *ON.get_or_init(|| std::env::var("VICTORY_PORT_CONSTANTS").is_ok_and(|v| v.trim() == "1"))
}

/// Isolated shared backend, with one resource per region. This remains on
/// when a submission's completion is deferred; memory ownership and write
/// declarations must not depend on the scheduling policy.
pub(crate) fn shared() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(crate::windows_xmem::enabled)
}

/// Return to the title after sending a safe group, then finish it before
/// preparing another submission. No CPU preparation overlaps an older
/// shared flight, including implicit descriptor reads and physical aliases.
pub(crate) fn deferred_wait() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    shared() && *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOWS_XMEM_DEFER").is_some_and(|v| v == "1"))
}

/// A stretch of title memory opened as a heap through a view of ours.
struct Region {
    start: u64,
    end: u64,
    /// A single identity for overlapping buffer views of this region.
    /// Only the isolated shared backend uses this resource.
    buffer: Option<ID3D12Resource>,
    // Drop the placed resource before its heap, then release CPU views.
    heap: ID3D12Heap,
    mirror: Option<std::sync::Arc<crate::windows_xmem::Mirror>>,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Region {}

static REGIONS: Mutex<Vec<Region>> = Mutex::new(Vec::new());

pub(crate) fn current_generation(mirror: &std::sync::Arc<crate::windows_xmem::Mirror>) -> bool {
    REGIONS.lock().unwrap_or_else(|e| e.into_inner()).iter()
        .any(|region| region.mirror.as_ref().is_some_and(|current| std::sync::Arc::ptr_eq(current, mirror)))
}

/// The lowest start and highest end of every region (both 0: none), for a
/// quick look on the paths that run thousands of times a frame.
static BOUNDS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Since the start: regions opened, their bytes; title buffers and windows
/// placed; refused because the memory is not one stretch of a section,
/// not committed, refused by the host; regions forgotten because the title
/// mapped other pages there. Then, since the last line: fills read out of
/// ported memory on the CPU, their bytes, buffer copies on the CPU that
/// touch it, their bytes, and directly bound table CBVs.
static STATS: [AtomicU64; 14] = [const { AtomicU64::new(0) }; 14];

/// Whether `[at, at + len)` may be ported: in the title's 32-bit graphics
/// memory.
pub(crate) fn wanted(at: u64, len: u64) -> bool {
    on() && at.checked_add(len).is_some_and(|end| end <= LOW && len > 0)
}

/// Experimental zero-copy table CBVs. D3D12 requires 256-byte alignment
/// and coverage of the rounded view size; other views keep scratch fills.
/// The returned shadow owns the heap and composite mirror. The caller must
/// retain it in the command list with `refresh` until that list retires.
pub(crate) fn constant(address: u64, size: u32) -> Option<std::sync::Arc<crate::shadow::Shadow>> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !shared() || !*ON.get_or_init(|| std::env::var_os("VICTORY_WINDOWS_XMEM_CBV").is_some_and(|v| v == "1"))
        || size == 0 || size > 65536 || address % 256 != 0
    {
        return None;
    }
    let padded = u64::from(size).next_multiple_of(256);
    if !wanted(address, padded) {
        return None;
    }
    let shadow = crate::shadow::find(address, padded)?;
    if !shadow.in_place() || shadow.left(address) < padded || shadow.gpu(address) % 256 != 0 {
        return None;
    }
    STATS[13].fetch_add(1, Ordering::Relaxed);
    Some(shadow)
}

/// Title memory `[start, start + len)` in place, if [`wanted`] and the
/// memory is one stretch of a section: a buffer placed in the region's
/// heap. `None` leaves the caller to do what it did before.
pub(crate) fn place_for(start: u64, len: u64, window: bool) -> Option<Placed> {
    if !wanted(start, len) {
        return None;
    }
    let host = crate::host::host()?;
    match place_in(&host.device, start, len) {
        Ok(placed) => {
            crate::inplace::counted(window, len);
            let n = STATS[2].fetch_add(1, Ordering::Relaxed) + 1;
            if n <= 32 || n.is_power_of_two() {
                tracing::info!(
                    start = format_args!("{start:#x}"),
                    len,
                    window,
                    "renderer port 1: title memory in place, read and written by the card where the title has it"
                );
            }
            Some(placed)
        }
        Err((at, why)) => {
            let n = STATS[at].fetch_add(1, Ordering::Relaxed) + 1;
            if n <= 8 || n.is_power_of_two() {
                tracing::warn!(start = format_args!("{start:#x}"), len, window, why, "renderer port 1: title memory not in place, a copy as before");
            }
            None
        }
    }
}

/// [`place_for`]'s work: the region holding the pages of `[start, start +
/// len)`, opened if none does, and a buffer placed in it. `Err` with the
/// statistic to count and why.
pub(crate) fn place_in(device: &ID3D12Device, start: u64, len: u64) -> Result<Placed, (usize, String)> {
    place_in_with(device, start, len, shared())
}

fn place_in_with(device: &ID3D12Device, start: u64, len: u64, common: bool) -> Result<Placed, (usize, String)> {
    let at = start & !(K64 - 1);
    let end = (start + len.max(1)).next_multiple_of(K64);
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    let i = match regions.iter().position(|r| r.start <= at && end <= r.end) {
        Some(i) => i,
        None => {
            let region = open_region(device, at, end)?;
            regions.push(region);
            let n = regions.len() - 1;
            let r = &regions[n];
            STATS[0].fetch_add(1, Ordering::Relaxed);
            STATS[1].fetch_add(r.end - r.start, Ordering::Relaxed);
            bounds(&regions);
            n
        }
    };
    let region = &mut regions[i];
    if common {
        if region.buffer.is_none() {
            region.buffer = Some(crate::inplace::place(device, &region.heap, 0, region.end - region.start)
                .map_err(|e| (6, format!("no common buffer placed in the region: {e}")))?);
        }
        let buffer = region.buffer.as_ref().expect("made above").clone();
        let bias = start - region.start;
        // SAFETY: the region's live buffer covers the requested title bytes.
        let gpu = unsafe { buffer.GetGPUVirtualAddress() } + bias;
        return Ok(Placed { buffer, heap: region.heap.clone(), gpu, bias, mirror: region.mirror.clone() });
    }
    let buffer = crate::inplace::place(device, &region.heap, at - region.start, end - at).map_err(|e| (6, format!("no buffer placed in the region: {e}")))?;
    // SAFETY: a live buffer.
    let gpu = unsafe { buffer.GetGPUVirtualAddress() } + (start - at);
    Ok(Placed { buffer, heap: region.heap.clone(), gpu, bias: start - at, mirror: region.mirror.clone() })
}

/// Opens the stretch around `[at, end)` (64 KiB aligned) as a heap through
/// a view of ours of the same pages.
fn open_region(device: &ID3D12Device, at: u64, end: u64) -> Result<Region, (usize, String)> {
    if crate::windows_xmem::enabled() {
        let (first, mirror) = crate::inplace::composite_mirror(at as usize, (end - at) as usize)
            .map_err(|e| (3, e))?;
        if !committed(mirror.address, mirror.bytes) {
            return Err((4, "composite mirror contains uncommitted pages".to_owned()));
        }
        let heap = crate::inplace::open(device, crate::inplace::From::Part(mirror.address, mirror.bytes))
            .map_err(|e| (5, format!("host import refused (scattered views require vkd3d): {e}")))?;
        tracing::info!(start = format_args!("{first:#x}"), bytes = mirror.bytes,
            view = format_args!("{:#x}", mirror.address), "Windows xmem: composite mirror imported");
        return Ok(Region { start: first as u64, end: (first + mirror.bytes) as u64,
            heap, buffer: None, mirror: Some(std::sync::Arc::new(mirror)) });
    }
    let Some((first, bytes, section, offset)) = stretch(at as usize, (end - at) as usize) else {
        return Err((3, format!("not one stretch of a section: {:?}", cover(at as usize, (end - at) as usize))));
    };
    // The whole stretch, kept to what may be ported: the next buffer in it
    // finds the region made.
    let (mut first, mut bytes, mut offset) = (first as u64, bytes as u64, offset);
    if first < LOW && first + bytes > LOW {
        bytes = LOW.saturating_sub(first);
    }
    if bytes > MOST {
        // Only what was asked for.
        offset += at - first;
        (first, bytes) = (at, end - at);
    }
    if bytes > MOST {
        return Err((3, format!("{bytes:#x} bytes, over the most of a region")));
    }
    if first > at || first + bytes < end || offset % K64 != 0 {
        return Err((3, format!("the stretch {first:#x}+{bytes:#x} does not hold it")));
    }
    // SAFETY: the section of a view the title has; the runtime keeps its
    // handle open while a view of it is there, and the range is inside it.
    let view = unsafe { mem::MapViewOfFile(section as _, mem::FILE_MAP_WRITE, (offset >> 32) as u32, offset as u32, bytes as usize) }.Value as usize;
    if view == 0 {
        return Err((5, format!("no view of the stretch: {}", std::io::Error::last_os_error())));
    }
    let unmap = || {
        // SAFETY: our own view, nothing opened on it.
        unsafe { mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: view as *mut _ }) };
    };
    if !committed(view, bytes as usize) {
        unmap();
        return Err((4, "pages of the stretch are not committed".to_owned()));
    }
    match crate::inplace::open(device, crate::inplace::From::Part(view, bytes as usize)) {
        Ok(heap) => {
            tracing::info!(
                start = format_args!("{first:#x}"),
                bytes,
                section = format_args!("{section:#x}"),
                offset = format_args!("{offset:#x}"),
                view = format_args!("{view:#x}"),
                "renderer port 1: a stretch of the title's graphics memory opened as a host heap through a view of ours"
            );
            // shortcut: the view stays mapped for good (the heap holds its
            // pages while anything names it).
            Ok(Region { start: first, end: first + bytes, heap, buffer: None, mirror: None })
        }
        Err(e) => {
            unmap();
            Err((5, format!("refused by the host: {e}")))
        }
    }
}

/// Whether every page of `[at, at + len)` is committed.
fn committed(at: usize, len: usize) -> bool {
    let mut here = at;
    while here < at + len {
        // SAFETY: plain data filled in by the query.
        let mut info: mem::MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a valid out pointer of the right size.
        if unsafe { mem::VirtualQuery(here as *const _, &mut info, size_of_val(&info)) } == 0 || info.State != mem::MEM_COMMIT {
            return false;
        }
        here = (info.BaseAddress as usize).saturating_add(info.RegionSize);
    }
    true
}

fn bounds(regions: &[Region]) {
    let lo = regions.iter().map(|r| r.start).min().unwrap_or(0);
    let hi = regions.iter().map(|r| r.end).max().unwrap_or(0);
    BOUNDS[0].store(lo, Ordering::Relaxed);
    BOUNDS[1].store(hi, Ordering::Relaxed);
}

/// The title maps other pages at `[at, at + len)`: the regions over it are
/// forgotten (what is placed in them is let go by the caller).
pub(crate) fn forget(at: usize, len: usize) {
    let (at, end) = (at as u64, (at as u64).saturating_add(len as u64));
    if BOUNDS[1].load(Ordering::Relaxed) <= at || BOUNDS[0].load(Ordering::Relaxed) >= end {
        return;
    }
    let mut regions = REGIONS.lock().unwrap_or_else(|e| e.into_inner());
    let before = regions.len();
    regions.retain(|r| r.end <= at || r.start >= end);
    STATS[7].fetch_add((before - regions.len()) as u64, Ordering::Relaxed);
    bounds(&regions);
}

/// Whether `[at, at + len)` touches ported memory (a quick look).
fn touches(at: usize, len: usize) -> bool {
    let hi = BOUNDS[1].load(Ordering::Relaxed);
    hi != 0 && (at as u64) < hi && (at as u64).saturating_add(len as u64) > BOUNDS[0].load(Ordering::Relaxed)
}

/// A fill of upload memory read `len` bytes at `src` on the CPU.
pub(crate) fn filled(src: usize, len: usize) {
    if touches(src, len) {
        STATS[9].fetch_add(1, Ordering::Relaxed);
        STATS[10].fetch_add(len as u64, Ordering::Relaxed);
    }
}

/// A title buffer copy was done on the CPU.
pub(crate) fn copied(dst: usize, src: usize, len: usize) {
    if touches(dst, len) || touches(src, len) {
        STATS[11].fetch_add(1, Ordering::Relaxed);
        STATS[12].fetch_add(len as u64, Ordering::Relaxed);
    }
}

/// For the frame-rate line: what is in place, and what of ours read or
/// wrote it on the CPU per frame.
pub(crate) fn log(frames: f64) {
    if !on() {
        return;
    }
    let s: Vec<u64> = STATS.iter().map(|s| s.load(Ordering::Relaxed)).collect();
    let per: Vec<f64> = STATS[9..].iter().map(|s| s.swap(0, Ordering::Relaxed) as f64 / frames).collect();
    tracing::info!(
        "shared graphics memory: {} regions of the title's graphics memory in place ({} MB), {} title buffers and windows placed in them \
         (no host copy, nothing sent up or fetched back for them); per frame on the CPU: {:.0} fills read out of them ({:.1} KB), {:.1} buffer copies \
         touching them ({:.1} KB); since the start refused: {} not one stretch of a section, {} not committed, {} by the host, {} no buffer; {} regions \
         forgotten (other pages mapped there); {:.0} table CBVs bound directly per frame",
        s[0],
        s[1] >> 20,
        s[2],
        per[0],
        per[1] / 1024.0,
        per[2],
        per[3] / 1024.0,
        s[3],
        s[4],
        s[5],
        s[6],
        s[7],
        per[4],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_device() -> Option<ID3D12Device> {
        let Ok(name) = std::env::var("VICTORY_PORT_TEST_ADAPTER") else {
            return crate::inplace::tests::warp();
        };
        use windows::Win32::Graphics::{Direct3D::D3D_FEATURE_LEVEL_12_0, Dxgi::*};
        // SAFETY: enumeration and device creation for the explicitly named
        // test adapter. No title process or title allocations are involved.
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).expect("DXGI factory");
            for i in 0..64 {
                let Ok(adapter) = factory.EnumAdapters1(i) else { break };
                let desc = adapter.GetDesc1().expect("adapter description");
                if String::from_utf16_lossy(&desc.Description).contains(&name) {
                    let mut device = None;
                    D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).expect("test device");
                    return device;
                }
            }
        }
        panic!("requested test adapter {name:?} not found");
    }

    /// Only the title's 32-bit memory is asked for.
    #[test]
    fn only_memory_below_4_gib_is_wanted_with_the_switch() {
        // The switch is read once from the environment; tests do not set
        // it, so nothing is wanted.
        if !on() {
            assert!(!wanted(0x3431_0000, 0x1000));
        }
        let low = |at: u64, len: u64| at.checked_add(len).is_some_and(|end| end <= LOW && len > 0);
        assert!(low(0x34e1_0000, 0xae0_0000));
        assert!(!low(0xffff_0000, 0x2_0000));
        assert!(!low(0x0000_000E_1C80_0000, 0x1000));
        assert!(!low(u64::MAX, 2));
    }

    /// A stretch of a reserved section, mapped as `xmem` maps physical
    /// pages (views of consecutive pages in turn, committed), is opened
    /// through a view of ours: the card reads the bytes the title's views
    /// show, at the buffer's offset, and its writes show in them; a second
    /// buffer in the stretch is placed in the same region.
    #[test]
    fn gpu_opens_a_composite_alias_of_nonconsecutive_section_pages() {
        // Native D3D12 rejects this mapping. Run explicitly with the
        // private vkd3d DLLs on the Windows gaming VM.
        if std::env::var_os("VICTORY_WINDOWS_XMEM_TEST").is_none_or(|v| v != "1") { return; }
        let _turn = crate::indirect::tests::warp_turn();
        let Some(device) = test_device() else { return };
        if windows::core::Interface::cast::<ID3D12Device13>(&device).is_err() {
            assert!(std::env::var_os("VICTORY_PORT_TEST_ADAPTER").is_none());
            return;
        }
        const K: usize = 64 << 10;
        // SAFETY: our own section, placeholder and two views. The imported
        // heap is released before those mappings are removed.
        unsafe {
            let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
            let section = mem::CreateFileMappingW(windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_RESERVE, 0, 4 * K as u32, std::ptr::null());
            assert!(!section.is_null());
            let hole = mem::VirtualAlloc2(process, std::ptr::null(), 2 * K,
                mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER, mem::PAGE_NOACCESS, std::ptr::null_mut(), 0).cast::<u8>();
            assert!(!hole.is_null());
            assert_ne!(mem::VirtualFree(hole.cast(), K, mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER), 0);
            let mut views = Vec::new();
            for (i, page) in [0usize, 3].into_iter().enumerate() {
                let view = mem::MapViewOfFile3(section, process, hole.add(i * K).cast(), (page * K) as u64,
                    K, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0);
                assert!(!view.Value.is_null());
                assert!(!mem::VirtualAlloc(view.Value, K, mem::MEM_COMMIT, mem::PAGE_READWRITE).is_null());
                std::ptr::write_bytes(view.Value.cast::<u8>(), (i + 0x31) as u8, K);
                views.push(view);
            }
            let heap = crate::inplace::open(&device, crate::inplace::From::Part(hole as usize, 2 * K))
                .expect("composite alias import across two nonconsecutive section ranges");
            let buffer = crate::inplace::place(&device, &heap, 0, 2 * K as u64).expect("composite buffer");
            let mut rig = crate::inplace::Rig::new(&device).unwrap();
            assert_eq!(rig.fetch(&buffer, K as u64 - 32, 64).unwrap(), [vec![0x31; 32], vec![0x32; 32]].concat());
            rig.store(&buffer, K as u64 - 16, &[0x5c; 32]).unwrap();
            assert!(std::slice::from_raw_parts(hole.add(K - 16), 32).iter().all(|&b| b == 0x5c));
            drop((rig, buffer, heap));
            for (i, view) in views.into_iter().enumerate() {
                assert_ne!(mem::UnmapViewOfFile2(process, view, mem::MEM_PRESERVE_PLACEHOLDER), 0);
                assert_ne!(mem::VirtualFree(hole.add(i * K).cast(), 0, mem::MEM_RELEASE), 0);
            }
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
    }

    #[test]
    fn warp_a_stretch_of_a_reserved_section_is_used_in_place_through_a_view_of_ours() {
        let _turn = crate::indirect::tests::warp_turn();
        let Some(device) = test_device() else { return };
        if windows::core::Interface::cast::<ID3D12Device13>(&device).is_err() {
            assert!(std::env::var_os("VICTORY_PORT_TEST_ADAPTER").is_none(), "requested adapter must support shared-memory import");
            eprintln!("shared-memory integration test skipped: WARP has no ID3D12Device13");
            return;
        }
        const K: usize = 64 << 10;
        for common in [false, true] {
        // SAFETY (the whole test): the section, placeholder and views made
        // here.
        unsafe {
            let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
            let section = mem::CreateFileMappingW(
                windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(),
                mem::PAGE_READWRITE | mem::SEC_RESERVE,
                0,
                8 * K as u32,
                std::ptr::null(),
            );
            assert!(!section.is_null());
            let hole = mem::VirtualAlloc2(process, std::ptr::null(), 8 * K, mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER, mem::PAGE_NOACCESS, std::ptr::null_mut(), 0)
                .cast::<u8>();
            assert!(!hole.is_null());
            // Two views, pages 0..3 and 3..8 of the section, in turn.
            mem::VirtualFree(hole.cast(), 3 * K, mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER);
            let mut views = Vec::new();
            for (page, n) in [(0usize, 3usize), (3, 5)] {
                let view = mem::MapViewOfFile3(section, process, hole.add(page * K).cast(), (page * K) as u64, n * K, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0);
                assert!(!view.Value.is_null(), "{}", std::io::Error::last_os_error());
                assert!(!mem::VirtualAlloc(view.Value, n * K, mem::MEM_COMMIT, mem::PAGE_READWRITE).is_null());
                crate::inplace::title_memory_view(view.Value as usize, n * K, section as usize, (page * K) as u64);
                views.push(view);
            }
            let base = hole as u64;
            let (start, len) = (base + K as u64 + 0x40, 5 * K as u64);
            let placed = place_in_with(&device, start, len, common).unwrap_or_else(|e| panic!("not placed: {e:?}"));
            assert_eq!(placed.bias, if common { K as u64 + 0x40 } else { 0x40 });
            let mut rig = crate::inplace::Rig::new(&device).unwrap();
            for (i, b) in std::slice::from_raw_parts_mut(start as *mut u8, len as usize).iter_mut().enumerate() {
                *b = (i * 7 + 3) as u8;
            }
            let got = rig.fetch(&placed.buffer, placed.bias, len as usize).unwrap();
            assert!(got == std::slice::from_raw_parts(start as *const u8, len as usize), "the card reads the title's bytes, across both views");
            rig.store(&placed.buffer, placed.bias + 3 * K as u64, &[0x5a; 256]).unwrap();
            assert!(std::slice::from_raw_parts((start + 3 * K as u64) as *const u8, 256).iter().all(|&b| b == 0x5a), "the card's write shows in the title's view");
            // Another buffer in the same stretch: the same region.
            let regions = REGIONS.lock().unwrap().len();
            let second = place_in_with(&device, base + 6 * K as u64, 100, common).unwrap_or_else(|e| panic!("not placed: {e:?}"));
            assert_eq!(REGIONS.lock().unwrap().len(), regions, "one region for the stretch");
            assert_eq!(second.bias, if common { 6 * K as u64 } else { 0 });
            if common {
                use windows::core::Interface;
                let overlap = place_in_with(&device, start + 256, 1024, true).expect("overlapping view");
                assert_eq!(placed.buffer.as_raw(), second.buffer.as_raw(), "one resource identity");
                assert_eq!(placed.buffer.as_raw(), overlap.buffer.as_raw(), "overlaps use that same resource");
                assert_eq!(overlap.gpu, placed.gpu + 256);
                assert_eq!(placed.buffer.GetDesc().Width, 8 * K as u64);
                rig.store(&overlap.buffer, overlap.bias, &[0xa7; 32]).unwrap();
                assert_eq!(rig.fetch(&placed.buffer, placed.bias + 256, 32).unwrap(), [0xa7; 32]);
            }
            // The title's views may change under the heap.
            forget(base as usize, 8 * K);
            for view in views {
                assert!(mem::UnmapViewOfFile2(process, view, mem::MEM_PRESERVE_PLACEHOLDER) != 0, "the title's own view can be unmapped");
            }
            crate::inplace::views_gone(base as usize, 8 * K);
            // Lists retaining the resources remain valid even after cache
            // eviction and title unmapping; our independent alias survives.
            assert_eq!(rig.fetch(&placed.buffer, placed.bias + 3 * K as u64, 256).unwrap(), [0x5a; 256]);
            rig.store(&second.buffer, second.bias, &[0xcc; 32]).unwrap();
            assert_eq!(rig.fetch(&second.buffer, second.bias, 32).unwrap(), [0xcc; 32]);
            drop((placed, second));
            mem::VirtualFree(hole.cast(), 0, mem::MEM_RELEASE);
            mem::VirtualFree(hole.add(3 * K).cast(), 0, mem::MEM_RELEASE);
            windows_sys::Win32::Foundation::CloseHandle(section);
        }
        }
    }
}
