//! Prototype measurements: `probe heap`, `probe ammonia [FILE...]`, `probe store [MESSAGES]`.
//! With no argument it runs all three.

use std::hint::black_box;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use engine::model::{
    AccountKey, CATEGORY_PERSONAL, HistoryChange, HistoryId, INBOX, Intent, Labels, MessageMeta, SyncBatch, UNREAD,
    View,
};
use engine::store::{Reader, Store};
use layang::engine_heap::{self, EngineAlloc, in_engine, live_bytes, owns, peak_bytes, reset_peak};

#[global_allocator]
static GLOBAL: EngineAlloc = EngineAlloc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("heap") => heap(),
        Some("ammonia") => ammonia(&args[1..]),
        Some("store") => store(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(100_000)),
        None => heap().and_then(|()| ammonia(&[])).and_then(|()| store(100_000)),
        Some(other) => Err(format!("unknown probe {other:?}; use heap, ammonia, or store")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("probe failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn check(ok: bool, what: &str) -> Result<(), String> {
    println!("  [{}] {what}", if ok { "ok" } else { "FAIL" });
    if ok { Ok(()) } else { Err(what.to_owned()) }
}

/// Cross-thread accounting: tagged allocations land in the engine heap and are
/// uncounted when freed by any thread, tagged or not.
fn heap() -> Result<(), String> {
    println!("== engine heap (mimalloc {}) ==", layang::engine_heap::mimalloc_version());
    let base = live_bytes();
    let (tx, rx) = mpsc::channel();
    let producer = thread::spawn(move || {
        engine_heap::tag_thread();
        let blocks: Vec<Vec<u8>> = (0..10_000).map(|i| vec![u8::try_from(i % 251).unwrap_or(0); 1_000]).collect();
        let in_heap = blocks.iter().all(|b| owns(b.as_ptr()));
        let live = live_bytes();
        // Sending moves ownership only; the blocks stay in the engine heap.
        let _ = tx.send((blocks, in_heap, live));
    });
    let (blocks, in_heap, live_in_producer) = rx.recv().map_err(|e| e.to_string())?;
    producer.join().map_err(|_| "producer panicked")?;
    let after_exit = live_bytes();
    let seen_from_main = blocks.iter().all(|b| owns(b.as_ptr()));
    drop(blocks);
    let after_free = live_bytes();
    println!("  live after 10,000 × 1,000 B on a tagged thread: {} B", live_in_producer - base);
    println!(
        "  live after that thread exited: {} B; after an untagged thread freed them: {} B",
        after_exit - base,
        after_free.saturating_sub(base)
    );
    check(in_heap && seen_from_main, "blocks belong to the engine heap, seen from both threads")?;
    check(live_in_producer - base >= 10_000_000, "tagged allocations are counted")?;
    // The producer's channel send allocates one more tagged node after it measured.
    check(
        after_exit >= live_in_producer && after_exit - live_in_producer < 64 * 1024,
        "blocks outlive the allocating thread and stay counted",
    )?;
    check(after_free.saturating_sub(base) < 64 * 1024, "an untagged thread's free uncounts them")?;

    let before = live_bytes();
    let untagged = thread::spawn(|| black_box(vec![0u8; 10 << 20]).len()).join().map_err(|_| "panicked")?;
    check(untagged > 0 && live_bytes() == before, "untagged threads don't touch the engine counter")?;

    let foreign = vec![1u8; 4_096];
    let before = live_bytes();
    in_engine(|| drop(foreign));
    check(live_bytes() == before, "a tagged thread freeing an untagged block leaves the counter alone")?;

    // Cost per alloc+free pair; both paths pay the TLS read and the heap check on free.
    let n = 2_000_000;
    let untagged = time_per_op(n, || drop(black_box(Box::new(black_box(7u64)))));
    let tagged = in_engine(|| time_per_op(n, || drop(black_box(Box::new(black_box(7u64))))));
    println!("  alloc+free of 8 B: untagged {untagged:.1} ns, tagged {tagged:.1} ns");
    Ok(())
}

fn time_per_op(n: u32, mut f: impl FnMut()) -> f64 {
    let start = Instant::now();
    for _ in 0..n {
        f();
    }
    start.elapsed().as_secs_f64() * 1e9 / f64::from(n)
}

/// ammonia's peak heap per byte of input HTML, measured in the engine heap.
fn ammonia(files: &[String]) -> Result<(), String> {
    println!("== ammonia peak heap per input byte ==");
    let mut inputs: Vec<(String, String)> = Vec::new();
    for f in files {
        let html = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        inputs.push((PathBuf::from(f).file_name().map_or_default(|n| n.to_string_lossy().into_owned()), html));
    }
    if inputs.is_empty() {
        for kb in [20, 100, 1_000] {
            inputs.push((format!("synthetic newsletter {kb} KB"), synthetic_newsletter(kb * 1_000)));
        }
    }
    let mut builder = ammonia::Builder::default();
    builder
        .add_generic_attributes([
            "style",
            "class",
            "width",
            "height",
            "align",
            "valign",
            "bgcolor",
            "border",
            "cellpadding",
            "cellspacing",
        ])
        .add_url_schemes(["cid"]);
    println!("  {:<44} {:>10} {:>12} {:>8} {:>10} {:>8}", "input", "bytes", "peak heap", "×input", "output", "ms");
    let mut worst = 0.0f64;
    for (name, html) in &inputs {
        // One fresh tagged thread per input, so nothing else is in the measurement.
        let (peak, out_len, ms) = thread::scope(|s| {
            s.spawn(|| {
                engine_heap::tag_thread();
                let start_live = live_bytes();
                reset_peak();
                let start = Instant::now();
                let out = builder.clean(html).to_string();
                let ms = start.elapsed().as_secs_f64() * 1e3;
                (peak_bytes() - start_live, out.len(), ms)
            })
            .join()
        })
        .map_err(|_| "ammonia panicked")?;
        #[allow(clippy::cast_precision_loss)]
        let ratio = peak as f64 / html.len() as f64;
        worst = worst.max(ratio);
        println!(
            "  {:<44} {:>10} {:>12} {:>8.1} {:>10} {:>8.1}",
            truncate(name, 44),
            html.len(),
            peak,
            ratio,
            out_len,
            ms
        );
    }
    println!("  worst peak/input: {worst:.1}× (design charges 8×)");
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// A table-heavy newsletter like the ones mail clients receive, repeated to `bytes`.
fn synthetic_newsletter(bytes: usize) -> String {
    let block = r#"<tr><td class="article" style="padding:24px 32px;font-family:Helvetica,Arial,sans-serif;font-size:16px;line-height:24px;color:#333333" align="left" valign="top">
<table role="presentation" width="100%" cellpadding="0" cellspacing="0" border="0"><tr>
<td width="160" valign="top"><a href="https://example.com/a?utm_source=newsletter&amp;utm_medium=email"><img src="https://cdn.example.com/img/a.jpg" width="160" height="120" alt="Story" style="display:block;border:0"></a></td>
<td style="padding-left:16px" valign="top"><h2 style="margin:0 0 8px;font-size:20px;color:#111">A headline about something that happened this week</h2>
<p style="margin:0 0 12px">Lorem ipsum dolor sit amet, <b>consectetur</b> adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. <a href="https://example.com/b" style="color:#1a73e8">Read more</a></p>
<span style="font-size:12px;color:#888">5 min read</span><script>track()</script></td></tr></table></td></tr>
"#;
    let mut html = String::from(
        r##"<!DOCTYPE html><html><head><meta charset="utf-8"><style>.article{color:#333}</style></head><body style="margin:0;background:#f4f4f4"><center><table role="presentation" width="600" cellpadding="0" cellspacing="0" border="0" bgcolor="#ffffff">"##,
    );
    while html.len() + block.len() < bytes {
        html.push_str(block);
    }
    html.push_str("</table></center></body></html>");
    html
}

/// Store speed and engine memory on a synthetic mailbox.
fn store(messages: usize) -> Result<(), String> {
    println!("== store with {messages} messages ==");
    let dir = std::env::temp_dir().join(format!("layang-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("mail.db");
    let result = store_run(&path, messages);
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn store_run(path: &std::path::Path, messages: usize) -> Result<(), String> {
    let e = |e: engine::store::StoreError| e.to_string();
    let (store, events) = Store::open(path, engine_heap::tag_thread).map_err(e)?;
    let accounts = [AccountKey(1), AccountKey(2)];
    for a in accounts {
        store.add_account(a).map_err(e)?;
    }
    let base_live = live_bytes();
    reset_peak();
    let start = Instant::now();
    let mut batch = Vec::with_capacity(100);
    for i in 0..messages {
        // Built tagged, as the sync thread would; the store thread frees it.
        in_engine(|| batch.push(HistoryChange::Added(synthetic_message(i))));
        if batch.len() == 100 || i + 1 == messages {
            // 4 of 5 messages go to account 1.
            let account = if (i / 100) % 5 == 4 { accounts[1] } else { accounts[0] };
            let changes = std::mem::take(&mut batch);
            store.apply_sync(SyncBatch { account, changes, cursor: Some(HistoryId(i as u64)) }).map_err(e)?;
        }
        while events.try_recv().is_ok() {}
    }
    let insert = start.elapsed();
    let peak_sync = peak_bytes() - base_live;
    #[allow(clippy::cast_precision_loss)]
    let rate = messages as f64 / insert.as_secs_f64();
    println!("  sync apply: {:.1} s, {rate:.0} msgs/s in batches of 100", insert.as_secs_f64());
    for a in accounts {
        store.mark_complete(a).map_err(e)?;
    }

    let reader = Reader::open(path).map_err(e)?;
    println!("  page plan: {}", reader.page_plan().map_err(e)?);
    reset_peak();
    let first = in_engine(|| median(50, || reader.page(accounts[0], INBOX, None, 1_000).map(|r| r.len())));
    let cursor = reader.page(accounts[0], INBOX, None, 1_000).map_err(e)?.last().map(engine::model::ThreadRow::cursor);
    let next = in_engine(|| median(50, || reader.page(accounts[0], INBOX, cursor, 500).map(|r| r.len())));
    let unified = in_engine(|| median(50, || reader.unified_page(&accounts, INBOX, None, 500).map(|r| r.len())));
    let page_peak = peak_bytes().saturating_sub(base_live);
    println!(
        "  first page (1,000 rows): {:.2} ms; next page (500): {:.2} ms; unified 2 accounts (500): {:.2} ms",
        ms(first.0),
        ms(next.0),
        ms(unified.0)
    );
    if first.1.is_err() || next.1.is_err() || unified.1.is_err() {
        return Err("page query failed".into());
    }

    let rows = reader.page(accounts[0], INBOX, None, 60).map_err(e)?;
    let mut archive = Vec::new();
    let mut undo = Vec::new();
    for row in &rows {
        let t = Instant::now();
        let op = store.intent(accounts[0], row.thread, Intent::Archive, 0).map_err(e)?;
        archive.push(t.elapsed());
        let t = Instant::now();
        if let Some(op) = op {
            store.undo(op).map_err(e)?;
        }
        undo.push(t.elapsed());
        while events.try_recv().is_ok() {}
    }
    archive.sort();
    undo.sort();
    println!(
        "  archive intent committed with counts: p50 {:.2} ms, p95 {:.2} ms; undo p50 {:.2} ms",
        ms(archive[archive.len() / 2]),
        ms(archive[archive.len() * 95 / 100]),
        ms(undo[undo.len() / 2])
    );
    let inbox = reader.count(accounts[0], View::Inbox).map_err(e)?;
    println!("  account 1 Inbox: {} threads, {} unread", inbox.threads, inbox.unread);
    let db = std::fs::metadata(path).map_or(0, |m| m.len());
    let (sqlite_now, sqlite_peak) = layang::sqlite_memory();
    println!(
        "  engine heap (Rust): peak during sync {:.2} MB, during page reads {:.2} MB, live now {:.2} MB",
        mb(peak_sync),
        mb(page_peak),
        mb(live_bytes().saturating_sub(base_live))
    );
    println!(
        "  SQLite heap (glibc): now {:.2} MB, high-water {:.2} MB; database file {:.1} MB",
        mb(sqlite_now),
        mb(sqlite_peak),
        mb(usize::try_from(db).unwrap_or(0))
    );
    drop(store);
    Ok(())
}

fn median<T>(runs: usize, mut f: impl FnMut() -> T) -> (Duration, T) {
    let mut times = Vec::with_capacity(runs);
    let mut last = f();
    for _ in 0..runs {
        let t = Instant::now();
        last = f();
        times.push(t.elapsed());
    }
    times.sort();
    (times[runs / 2], last)
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

#[allow(clippy::cast_precision_loss)]
fn mb(bytes: usize) -> f64 {
    bytes as f64 / 1_048_576.0
}

/// Message `i`: threads of 1 to 3 messages, 40% in Inbox, a third of those unread.
fn synthetic_message(i: usize) -> MessageMeta {
    let thread = i - i % 2 - usize::from(i % 6 == 5) * 2;
    let mut labels = Labels::new();
    if (thread / 2) % 5 < 2 {
        labels.insert(INBOX.to_owned());
        labels.insert(if thread % 3 == 0 { "CATEGORY_PROMOTIONS" } else { CATEGORY_PERSONAL }.to_owned());
        if i % 3 == 0 {
            labels.insert(UNREAD.to_owned());
        }
    } else {
        labels.insert(format!("Label_{}", thread % 40));
    }
    MessageMeta {
        gm_id: format!("{i:016x}"),
        gm_thread_id: format!("t{thread:015x}"),
        internal_ts: 1_700_000_000_000 + i64::try_from(i).unwrap_or(0) * 60_000,
        from: format!("Sender {} <sender{}@example.com>", thread % 997, thread % 997),
        to: String::new(),
        cc: String::new(),
        mailing_list: false,
        failed_sender_domain: None,
        subject: format!("Subject line for conversation number {thread}"),
        snippet: "Short preview text of the message body, about a hundred characters long, as Gmail returns it."
            .to_owned(),
        labels,
    }
}
