// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

use layang::engine_heap::EngineAlloc;

#[global_allocator]
static GLOBAL: EngineAlloc = EngineAlloc;

fn main() {
    std::process::exit(layang::gmail::desktop::run());
}
