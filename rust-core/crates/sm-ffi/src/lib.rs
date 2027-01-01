//! Standalone C-ABI wrapper for SampiMath (`smapimath-core`).

use std::ffi::c_char;

// The release profile must use panic=unwind. Callers still own pointer validity.
/// Convert a Rust unwind to the failure sentinel of the individual C entry point.
fn boundary<T>(failure: T, work: impl FnOnce() -> T) -> T {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)) {
        Ok(value) => value,
        Err(payload) => {
            // A custom panic payload can itself panic in Drop.
            if !payload.is::<String>() && !payload.is::<&str>() {
                std::mem::forget(payload);
            }
            failure
        }
    }
}

pub mod json;
pub mod math_board;
mod free_geometry;

pub use math_board::*;

#[repr(C)]
#[derive(Default)]
pub struct SFBytesResult {
    pub ptr: *mut u8,
    pub len: usize,
}

#[no_mangle]
pub extern "C" fn sf_core_version() -> *const c_char {
    crate::boundary(Default::default(), || {
        b"sampimath-core 0.1.0\0".as_ptr().cast()
    })
}

/// Free a buffer previously returned by any `sf_math_*` function returning `SFBytesResult`.
///
/// # Safety
/// `res.ptr` must be null or a pointer returned by this library with the exact same `res.len`,
/// and must not be freed more than once.
#[no_mangle]
pub unsafe extern "C" fn sf_bytes_free(res: SFBytesResult) {
    crate::boundary(Default::default(), || {
        if !res.ptr.is_null() && res.len > 0 {
            let slice = std::ptr::slice_from_raw_parts_mut(res.ptr, res.len);
            drop(Box::from_raw(slice));
        }
    })
}
mod classroom;
