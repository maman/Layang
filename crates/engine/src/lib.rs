// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Layang's mail engine: Gmail sync, the SQLite store, and the write journal. No Qt.

pub mod body;
pub mod http;
pub mod model;
pub mod oauth;
pub mod quota;
pub mod search;
pub mod store;
pub mod sync;
pub mod vault;
