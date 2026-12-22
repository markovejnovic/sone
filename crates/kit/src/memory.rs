//! Handing the allocator's free pages back to the system, on macOS and iOS alike.
#![allow(unsafe_code, reason = "one libSystem call")]

use std::ffi::c_void;

/// Hands the allocator's free pages back to the system.
///
/// The allocator keeps freed pages until the system is short of memory, and Activity Monitor
/// counts them against the app meanwhile: about 4 MB after a burst of drawing, 10 after launch.
pub fn return_free_memory() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }
    // SAFETY: libSystem's documented call: a null zone is every zone, a goal of 0 as much as it
    // can.
    let freed = unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    log::debug!("returned {freed} bytes of free memory to the system");
}
