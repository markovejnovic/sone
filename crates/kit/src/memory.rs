#[cfg(target_vendor = "apple")]
#[expect(unsafe_code, reason = "no crate wraps the allocator's relief call")]
pub fn return_free_memory() {
    use std::ffi::c_void;

    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }
    // SAFETY: a null zone means every zone, and a goal of 0 means as much as can be freed.
    let freed = unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    log::debug!("returned {freed} bytes of free memory to the system");
}

#[cfg(not(target_vendor = "apple"))]
pub const fn return_free_memory() {}
