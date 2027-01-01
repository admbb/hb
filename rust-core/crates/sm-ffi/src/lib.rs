//! Standalone C-ABI wrapper for SampiMath (`smapimath-core`).

use std::ffi::c_char;

pub mod json;
pub mod math_board;
mod free_geometry;

pub use math_board::*;

#[repr(C)]
pub struct SFBytesResult {
    pub ptr: *mut u8,
    pub len: usize,
}

#[no_mangle]
pub extern "C" fn sf_core_version() -> *const c_char {
    b"sampimath-core 0.1.0\0".as_ptr().cast()
}

/// Free a buffer previously returned by any `sf_math_*` function returning `SFBytesResult`.
///
/// # Safety
/// `res.ptr` must be null or a pointer returned by this library with the exact same `res.len`,
/// and must not be freed more than once.
#[no_mangle]
pub unsafe extern "C" fn sf_bytes_free(res: SFBytesResult) {
    if !res.ptr.is_null() && res.len > 0 {
        let slice = std::ptr::slice_from_raw_parts_mut(res.ptr, res.len);
        drop(Box::from_raw(slice));
    }
}
mod classroom;
