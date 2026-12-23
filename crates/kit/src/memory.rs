#![allow(unsafe_code)]

use std::ffi::c_void;

pub fn return_free_memory() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }
    let freed = unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
    log::debug!("returned {freed} bytes of free memory to the system");
}
