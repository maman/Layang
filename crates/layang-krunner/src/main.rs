// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! The `KRunner` helper, as a stub that opens the cache read-only. Its D-Bus side is not built yet.

use std::path::PathBuf;
use std::process::ExitCode;

use engine::model::{AccountKey, View};
use engine::store::Reader;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: layang-krunner MAIL_DB");
        return ExitCode::FAILURE;
    };
    match Reader::open(&path).and_then(|r| r.count(AccountKey(1), View::Inbox)) {
        Ok(c) => {
            println!("account 1 Inbox: {} threads, {} unread", c.threads, c.unread);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("layang-krunner: {e}");
            ExitCode::FAILURE
        }
    }
}
