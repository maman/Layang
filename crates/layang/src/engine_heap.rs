// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! The engine heap: a `GlobalAlloc` over mimalloc v3 that sends allocations made while
//! the current thread is tagged to a dedicated mimalloc heap and counts its live bytes,
//! so the engine's 24 MB budget is measured exactly, apart from Qt.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};

use libmimalloc_sys::{mi_free, mi_heap_malloc_aligned, mi_heap_new, mi_heap_t, mi_malloc_aligned, mi_usable_size};

unsafe extern "C" {
    // Exported by mimalloc v3 but not declared by libmimalloc-sys 0.1.49, whose
    // `mi_heap_contains_block` is a v2 symbol that the bundled v3 library lacks.
    fn mi_heap_contains(heap: *const mi_heap_t, p: *const c_void) -> bool;
}

thread_local! {
    static TAGGED: Cell<bool> = const { Cell::new(false) };
}

static HEAP: AtomicPtr<mi_heap_t> = AtomicPtr::new(ptr::null_mut());
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

/// The global allocator for `layang`.
#[derive(Debug)]
pub struct EngineAlloc;

/// Tags the calling thread as an engine thread for the rest of its life.
/// Engine threads call this first, through the engine's `on_thread_start` hook.
pub fn tag_thread() {
    TAGGED.set(true);
}

/// Runs `f` with the calling thread tagged, for engine calls on the GUI thread.
pub fn in_engine<R>(f: impl FnOnce() -> R) -> R {
    let was = TAGGED.replace(true);
    let out = f();
    TAGGED.set(was);
    out
}

/// mimalloc's version as `MAJOR*10000 + MINOR*100 + PATCH`, such as 30302 for 3.3.2.
#[must_use]
pub fn mimalloc_version() -> i32 {
    // SAFETY: reads a constant.
    unsafe { libmimalloc_sys::mi_version() }
}

/// Live bytes in the engine heap, by mimalloc's usable block size.
#[must_use]
pub fn live_bytes() -> usize {
    LIVE.load(Ordering::Relaxed)
}

#[must_use]
pub fn peak_bytes() -> usize {
    PEAK.load(Ordering::Relaxed)
}

/// Starts a new peak measurement from the current live bytes.
pub fn reset_peak() {
    PEAK.store(LIVE.load(Ordering::Relaxed), Ordering::Relaxed);
}

/// Whether `p` lies in the engine heap, for the probe.
#[must_use]
pub fn owns(p: *const u8) -> bool {
    let heap = HEAP.load(Ordering::Acquire);
    // SAFETY: `heap` is a live heap that is never deleted, and `p` is only compared.
    !heap.is_null() && unsafe { mi_heap_contains(heap, p.cast()) }
}

fn engine_heap() -> *mut mi_heap_t {
    let heap = HEAP.load(Ordering::Acquire);
    if !heap.is_null() {
        return heap;
    }
    // SAFETY: creating a heap has no preconditions; v3 heaps may be used from any thread.
    let new = unsafe { mi_heap_new() };
    match HEAP.compare_exchange(ptr::null_mut(), new, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => new,
        // Another thread won the race; the empty heap we made is simply never used.
        Err(winner) => winner,
    }
}

// SAFETY: every block comes from mimalloc, and `mi_free` frees blocks of any heap from any thread.
unsafe impl GlobalAlloc for EngineAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TAGGED.try_with(Cell::get).unwrap_or(false) {
            let heap = engine_heap();
            if !heap.is_null() {
                // SAFETY: `heap` is live; size and alignment come from a valid `Layout`.
                let p = unsafe { mi_heap_malloc_aligned(heap, layout.size(), layout.align()) };
                if !p.is_null() {
                    // SAFETY: `p` was just allocated by mimalloc.
                    let n = unsafe { mi_usable_size(p) };
                    let live = LIVE.fetch_add(n, Ordering::Relaxed) + n;
                    PEAK.fetch_max(live, Ordering::Relaxed);
                }
                return p.cast();
            }
        }
        // SAFETY: size and alignment come from a valid `Layout`.
        unsafe { mi_malloc_aligned(layout.size(), layout.align()) }.cast()
    }

    unsafe fn dealloc(&self, p: *mut u8, _layout: Layout) {
        let p = p.cast::<c_void>();
        let heap = HEAP.load(Ordering::Acquire);
        // SAFETY: `p` is a live mimalloc block, so querying its heap and size is valid.
        if !heap.is_null() && unsafe { mi_heap_contains(heap, p) } {
            LIVE.fetch_sub(unsafe { mi_usable_size(p) }, Ordering::Relaxed);
        }
        // SAFETY: `p` came from `alloc` and is freed once.
        unsafe { mi_free(p) };
    }
}
