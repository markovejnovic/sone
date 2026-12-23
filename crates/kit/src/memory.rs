#![allow(unsafe_code)]

#[cfg(target_vendor = "apple")]
pub fn return_free_memory() {
    use std::ffi::c_void;

    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }
    let freed = unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    log::debug!("returned {freed} bytes of free memory to the system");
}

#[cfg(not(target_vendor = "apple"))]
pub const fn return_free_memory() {}
