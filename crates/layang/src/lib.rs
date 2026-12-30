// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! The Layang desktop and command-line clients share one Gmail session implementation.

pub mod engine_heap;
pub mod gmail;

/// SQLite's current and high-water heap use in bytes, the other half of the engine gauge.
#[must_use]
#[allow(unsafe_code)]
pub fn sqlite_memory() -> (usize, usize) {
    // SAFETY: both functions only read SQLite's global memory counters.
    let (now, peak) = unsafe { (rusqlite::ffi::sqlite3_memory_used(), rusqlite::ffi::sqlite3_memory_highwater(0)) };
    (usize::try_from(now).unwrap_or(0), usize::try_from(peak).unwrap_or(0))
}
