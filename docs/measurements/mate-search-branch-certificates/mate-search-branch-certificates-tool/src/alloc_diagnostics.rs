use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::{c_int, c_void};
use std::fmt::{self, Write};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

struct Diagnostics;

#[global_allocator]
static ALLOCATOR: Diagnostics = Diagnostics;
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static REPORTED: AtomicBool = AtomicBool::new(false);

pub(crate) fn bytes() -> (usize, usize) {
    (CURRENT.load(Relaxed), PEAK.load(Relaxed))
}

pub(crate) fn reset_peak() {
    PEAK.store(CURRENT.load(Relaxed), Relaxed);
}

fn added(bytes: usize) {
    let now = CURRENT.fetch_add(bytes, Relaxed) + bytes;
    PEAK.fetch_max(now, Relaxed);
}

// Linux libc interfaces; the header uses neither Rust heap allocation nor
// stdio locks, since the caller can already be holding one of those locks.
unsafe extern "C" {
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    fn backtrace(buffer: *mut *mut c_void, size: c_int) -> c_int;
    fn backtrace_symbols_fd(buffer: *const *mut c_void, size: c_int, fd: c_int);
}

struct Stderr;

impl Write for Stderr {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let mut bytes = text.as_bytes();
        while !bytes.is_empty() {
            // SAFETY: the slice is valid for the entire write.
            let count = unsafe { write(2, bytes.as_ptr().cast(), bytes.len()) };
            if count <= 0 {
                return Err(fmt::Error);
            }
            bytes = &bytes[count as usize..];
        }
        Ok(())
    }
}

#[cold]
fn failed(size: usize, align: usize) {
    if REPORTED.swap(true, Relaxed) {
        return;
    }
    let _ = writeln!(
        Stderr,
        "allocation failed: size={size} align={align} heap_bytes={}",
        CURRENT.load(Relaxed),
    );
    let mut frames = [null_mut(); 32];
    // SAFETY: the array can hold the supplied number of addresses, and only
    // the initialized entries are passed to libc for best-effort symbolization.
    unsafe {
        let count = backtrace(frames.as_mut_ptr(), frames.len() as c_int);
        if count > 0 {
            backtrace_symbols_fd(frames.as_ptr(), count, 2);
        }
    }
}

// SAFETY: all allocation and freeing is delegated to System with the caller's
// original layout. The non-allocating counters do not affect pointer validity.
unsafe impl GlobalAlloc for Diagnostics {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded from the allocator caller.
        let ptr = unsafe { System.alloc(layout) };
        if ptr.is_null() {
            failed(layout.size(), layout.align());
        } else {
            added(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: forwarded from the allocator caller.
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if ptr.is_null() {
            failed(layout.size(), layout.align());
        } else {
            added(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Relaxed);
        // SAFETY: forwarded from the allocator caller.
        unsafe { System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: forwarded from the allocator caller.
        let replacement = unsafe { System.realloc(ptr, layout, new_size) };
        if replacement.is_null() {
            failed(new_size, layout.align());
        } else if new_size >= layout.size() {
            added(new_size - layout.size());
        } else {
            CURRENT.fetch_sub(layout.size() - new_size, Relaxed);
        }
        replacement
    }
}
