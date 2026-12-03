//! Windows host-pointer import backend for the xmem approach.
//!
//! vkd3d-proton imports these views through VK_EXT_external_memory_host.
//! The native experiment instead arranges unused physical pages before
//! their first mapping, allowing a single contiguous section view to be
//! imported by Windows D3D12 without the Vulkan translation layer.
//! Each generation owns independent CPU views: changing the title's views
//! never changes a live GPU import. Shadows retain the generation until the
//! command lists using it are retired. No Linux/RADV private API is needed.

use windows_sys::Win32::System::{Memory as mem, Threading::GetCurrentProcess};

pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOWS_XMEM").is_some_and(|v| v == "1" || v == "native"))
}

pub(crate) fn direct_compare() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    enabled() && *ON.get_or_init(|| std::env::var_os("VICTORY_WINDOWS_XMEM_COMPARE").is_some_and(|v| v == "1"))
}

// Completed direct comparisons, bytes, and fallbacks to read_into.
pub(crate) static COMPARES: [std::sync::atomic::AtomicU64; 3] =
    [const { std::sync::atomic::AtomicU64::new(0) }; 3];

struct View {
    address: usize,
    bytes: usize,
    mapped: bool,
}

/// Fields owning imported resources must be dropped before this owner.
pub(crate) struct Mirror {
    pub(crate) address: usize,
    pub(crate) bytes: usize,
    views: Vec<View>,
}

impl Mirror {
    /// Segments are (section handle, section offset, length), in title VA
    /// order. The caller holds the view registry lock throughout creation,
    /// keeping every section handle valid until our views retain its pages.
    pub(crate) fn new(segments: &[(usize, u64, usize)]) -> Result<Self, String> {
        const K: usize = 65536;
        let bytes = segments.iter().try_fold(0usize, |total, &(section, offset, len)| {
            if section == 0 || len == 0 || !len.is_multiple_of(K) || !offset.is_multiple_of(K as u64) {
                None
            } else {
                total.checked_add(len)
            }
        }).filter(|&n| n != 0).ok_or("invalid composite view layout")?;
        // SAFETY: creates a new private address reservation, without access.
        let address = unsafe {
            mem::VirtualAlloc2(GetCurrentProcess(), std::ptr::null(), bytes,
                mem::MEM_RESERVE | mem::MEM_RESERVE_PLACEHOLDER, mem::PAGE_NOACCESS,
                std::ptr::null_mut(), 0)
        } as usize;
        if address == 0 { return Err(std::io::Error::last_os_error().to_string()); }
        let mut mirror = Self { address, bytes, views: vec![View { address, bytes, mapped: false }] };
        // Split first, recording every placeholder for rollback on failure.
        for &(_, _, len) in &segments[..segments.len() - 1] {
            let tail = mirror.views.last_mut().expect("reservation");
            let remaining = tail.bytes - len;
            // SAFETY: a live placeholder wholly owned by this object.
            if unsafe { mem::VirtualFree(tail.address as _, len, mem::MEM_RELEASE | mem::MEM_PRESERVE_PLACEHOLDER) } == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            tail.bytes = len;
            let next = tail.address + len;
            mirror.views.push(View { address: next, bytes: remaining, mapped: false });
        }
        for (view, &(section, offset, len)) in mirror.views.iter_mut().zip(segments) {
            // SAFETY: the matching placeholder and section range are valid.
            let mapped = unsafe {
                mem::MapViewOfFile3(section as _, GetCurrentProcess(), view.address as _, offset,
                    len, mem::MEM_REPLACE_PLACEHOLDER, mem::PAGE_READWRITE, std::ptr::null_mut(), 0)
            }.Value as usize;
            if mapped == 0 { return Err(std::io::Error::last_os_error().to_string()); }
            view.mapped = true;
            debug_assert_eq!(mapped, view.address);
        }
        Ok(mirror)
    }
}

impl Drop for Mirror {
    fn drop(&mut self) {
        for view in &self.views {
            // SAFETY: all resources importing these views were dropped; each
            // entry is exactly one view or one remaining placeholder.
            unsafe {
                if view.mapped {
                    mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: view.address as _ });
                } else {
                    mem::VirtualFree(view.address as _, 0, mem::MEM_RELEASE);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_mirror_survives_source_view_and_handle_retirement() {
        const K: usize = 65536;
        // CPU-only lifecycle test; GPU import is checked by the separate
        // Windows VM probe against vkd3d and the passed-through adapter.
        unsafe {
            let section = mem::CreateFileMappingW(windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null(), mem::PAGE_READWRITE | mem::SEC_COMMIT, 0, (2 * K) as u32, std::ptr::null());
            assert!(!section.is_null());
            let source = mem::MapViewOfFile(section, mem::FILE_MAP_WRITE, 0, 0, 2 * K).Value as *mut u32;
            assert!(!source.is_null());
            source.write(0x12345678);
            source.add(K / 4).write(0x76543210);
            let mirror = Mirror::new(&[(section as usize, K as u64, K), (section as usize, 0, K)]).unwrap();
            assert_eq!((mirror.address as *const u32).read(), 0x76543210);
            assert_eq!(((mirror.address + K) as *const u32).read(), 0x12345678);
            mem::UnmapViewOfFile(mem::MEMORY_MAPPED_VIEW_ADDRESS { Value: source.cast() });
            windows_sys::Win32::Foundation::CloseHandle(section);
            ((mirror.address + K) as *mut u32).write(0xaabbccdd);
            assert_eq!(((mirror.address + K) as *const u32).read(), 0xaabbccdd);
            let addresses: Vec<_> = mirror.views.iter().map(|v| v.address).collect();
            drop(mirror);
            for address in addresses {
                let mut info: mem::MEMORY_BASIC_INFORMATION = std::mem::zeroed();
                assert_ne!(mem::VirtualQuery(address as _, &mut info, size_of_val(&info)), 0);
                assert_eq!(info.State, mem::MEM_FREE);
            }
        }
    }
}
