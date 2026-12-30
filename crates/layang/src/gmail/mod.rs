// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Development harness for real Gmail.
//!
//! `gmail check`, `gmail signin`, then `gmail sync [THREADS]`, `gmail watch` (Linux), `gmail resync`,
//! `gmail backfill [STEPS]`, `gmail bodies [N] [LABEL]`, `gmail search QUERY…`, and `gmail star-test`.
//! The refresh token lives in the platform credential store; `$XDG_DATA_HOME/layang-dev`
//! (default `~/.local/share/layang-dev`) holds only the account's Google `sub`, `mail.db`,
//! and the consent URL while signing in. Nothing here prints mail content.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::engine_heap::{self, live_bytes, peak_bytes, reset_peak};
use engine::http::Http;
use engine::model::{AccountKey, HistoryChange, INBOX, Intent, StoreEvent, ThreadKey, UNREAD, View};
use engine::oauth::{self, AccountAccess, OAuthClient};
use engine::quota::{Priority, TokenBucket};
use engine::store::{Reader, Store};
use engine::sync::{self, ApiError, Backfill, GMAIL_BASE, Request, SyncError};
use engine::vault::Vault;
use zeroize::Zeroizing;

#[cfg(target_os = "linux")]
mod push;
#[cfg(target_os = "linux")]
mod watch;

#[cfg(feature = "desktop")]
pub mod desktop;
#[cfg(feature = "desktop")]
pub mod settings;

const ACCOUNT: AccountKey = AccountKey(1);

pub fn cli() -> ExitCode {
    engine_heap::tag_thread();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, default: usize| args.get(i).and_then(|n| n.parse().ok()).unwrap_or(default);
    let result = match args.first().map(String::as_str) {
        Some("check") => check(),
        Some("signin") => signin(),
        #[cfg(target_os = "linux")]
        Some("watch") => watch::run(),
        #[cfg(target_os = "linux")]
        Some("unregister-push") => Session::open().and_then(push::unregister),
        Some("sync") => Session::open().and_then(|mut s| s.sync(u32::try_from(num(1, 50)).unwrap_or(50), |_, _| {})),
        Some("resync") => Session::open().and_then(|mut s| s.resync()),
        Some("backfill") => Session::open().and_then(|mut s| s.backfill(num(1, 3))),
        Some("bodies") => {
            Session::open().and_then(|mut s| s.bodies(num(1, 20), args.get(2).map_or(INBOX, String::as_str)))
        }
        Some("search") if args.len() > 1 => Session::open().and_then(|mut s| s.search(&args[1..].join(" "))),
        Some("star-test") => Session::open().and_then(|mut s| s.star_test()),
        _ => Err("usage: gmail check | signin | sync [THREADS] | watch | unregister-push (Linux) | resync | backfill [STEPS] | bodies [N] [LABEL] | \
                  search QUERY | star-test"
            .to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("gmail: {e}");
            ExitCode::FAILURE
        }
    }
}

fn client() -> Result<OAuthClient, String> {
    match (option_env!("LAYANG_GOOGLE_CLIENT_ID"), option_env!("LAYANG_GOOGLE_CLIENT_SECRET")) {
        (Some(id), Some(secret)) if !id.is_empty() && !secret.is_empty() => {
            Ok(OAuthClient::new(id.to_owned(), secret.to_owned()))
        }
        _ => Err("this build has no OAuth client; set LAYANG_GOOGLE_CLIENT_ID and _SECRET and rebuild".to_owned()),
    }
}

fn state_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or("neither XDG_DATA_HOME nor HOME is set")?;
    let dir = base.join("layang-dev");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(dir)
}

/// Writes a file only the owner can read.
fn write_private(path: &PathBuf, contents: &str) -> Result<(), String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(contents.as_bytes()).map_err(|e| e.to_string())
}

/// `a…@example.com`, so the harness never prints a whole address.
fn mask(email: &str) -> String {
    match email.split_once('@') {
        Some((user, domain)) => format!("{}…@{domain}", user.chars().next().unwrap_or('?')),
        None => "…".to_owned(),
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Checks HTTPS and the compiled-in client without signing in: Google answers a bad refresh
/// token with `invalid_grant` when it accepts the client, and `invalid_client` when it doesn't.
fn check() -> Result<(), String> {
    let http = Http::new().map_err(err)?;
    match oauth::refresh(&http, &client()?, "not-a-refresh-token") {
        Err(oauth::OAuthError::Rejected(e)) if e == "invalid_grant" => {
            println!("token endpoint reached over HTTPS; client accepted (invalid_grant for a bad token)");
            Ok(())
        }
        Err(e) => Err(format!("unexpected: {e}")),
        Ok(_) => Err("a bad refresh token was accepted".to_owned()),
    }
}

fn signin() -> Result<(), String> {
    let client = client()?;
    let dir = state_dir()?;
    // Check availability before browser consent, without keeping the vault unlocked while we wait.
    drop(Vault::open().map_err(err)?);
    let http = Http::new().map_err(err)?;
    let auth = oauth::begin(&client, false).map_err(err)?;
    let url_file = dir.join("auth-url");
    write_private(&url_file, &auth.url)?;
    println!("open the URL in {} in a browser on this machine; waiting up to 15 minutes", url_file.display());
    let result = auth.finish(&http, &client, Duration::from_mins(15), |signed| save_account(&dir, signed));
    let _ = fs::remove_file(&url_file);
    let signed_in = result.map_err(err)?;
    println!("signed in as {}; refresh token saved in the credential store", mask(&signed_in.email));
    Ok(())
}

fn save_account(dir: &std::path::Path, signed: &oauth::SignedIn) -> Result<(), oauth::OAuthError> {
    use oauth::OAuthError::{Storage, WrongAccount};
    let path = dir.join("account");
    let new = match fs::read_to_string(&path) {
        Ok(sub) if sub.trim() == signed.sub => false,
        Ok(_) => return Err(WrongAccount),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if dir.join("mail.db").try_exists()? || dir.join("refresh-token").try_exists()? {
                return Err(WrongAccount);
            }
            true
        }
        Err(_) => return Err(Storage),
    };
    Vault::open().and_then(|vault| vault.save(&signed.sub, &signed.refresh_token)).map_err(|_| Storage)?;
    if new {
        fs::write(path, &signed.sub).map_err(|_| Storage)?;
    }
    let (store, _) = Store::open(&dir.join("mail.db"), engine_heap::tag_thread).map_err(|_| Storage)?;
    store.add_account(ACCOUNT).map_err(|_| Storage)?;
    store.save_scopes(ACCOUNT, &signed.scopes).map_err(|_| Storage)
}

/// Moves a refresh token saved by the first prototype, as a 0600 file, into the credential
/// store under the account's `sub`, then deletes the file.
fn migrate_token_file(dir: &std::path::Path, client: &OAuthClient) -> Result<(), String> {
    #[derive(serde::Deserialize)]
    struct UserInfo {
        sub: String,
    }
    let file = dir.join("refresh-token");
    let Ok(token) = fs::read_to_string(&file) else { return Ok(()) };
    let token = Zeroizing::new(token);
    let http = Http::new().map_err(err)?;
    let access = oauth::refresh(&http, client, token.trim()).map_err(err)?;
    let body = http
        .get("https://openidconnect.googleapis.com/v1/userinfo", &access.token)
        .and_then(engine::http::Response::ok);
    let info: UserInfo = serde_json::from_str(&body.map_err(err)?).map_err(err)?;
    Vault::open().map_err(err)?.save(&info.sub, token.trim()).map_err(err)?;
    drop(token);
    fs::write(dir.join("account"), &info.sub).map_err(err)?;
    fs::remove_file(&file).map_err(err)?;
    println!("moved the refresh token from its file into the credential store");
    Ok(())
}

#[derive(Default)]
struct SyncTiming {
    history: Duration,
    metadata: Duration,
}

/// Both one-shot and background sessions retain only the account id and short-lived access.
struct Gmail {
    client: OAuthClient,
    http: Http,
    sub: String,
    access: AccountAccess,
    bucket: TokenBucket,
    started: Instant,
    priority: Priority,
    calls: u32,
    // Keep the typed cause even when dispatch converts a failure into a journal retry.
    failure: Option<ApiError>,
    timing: Option<SyncTiming>,
}

impl Gmail {
    /// One Gmail call: waits for quota, refreshes the access token once on 401.
    fn fetch(&mut self, req: &Request) -> Result<String, ApiError> {
        let started = self.timing.as_ref().map(|_| Instant::now());
        loop {
            let now = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
            match self.bucket.try_take(req.cost(), self.priority, now) {
                Ok(()) => break,
                Err(wait_ms) => std::thread::sleep(Duration::from_millis(wait_ms)),
            }
        }
        self.calls += 1;
        let url = format!("{GMAIL_BASE}{}", req.path());
        let response = self.access.request(
            || oauth::renew_access(&self.http, &self.client, &self.sub),
            |token| {
                let res = match req.body() {
                    Some(json) if matches!(req, Request::SignaturePatch { .. }) => {
                        self.http.patch_json(&url, token, json)
                    }
                    Some(json) if matches!(req, Request::SaveDraft { id: Some(_), .. }) => {
                        self.http.put_json(&url, token, json)
                    }
                    None if matches!(req, Request::DiscardDraft { .. } | Request::FilterDelete { .. }) => {
                        self.http.delete_json(&url, token, String::new())
                    }
                    Some(json) => self.http.post_json(&url, token, json),
                    None => self.http.get(&url, token),
                }?;
                if self.timing.is_none() && std::env::var_os("LAYANG_DEV_TRACE").is_some() {
                    eprintln!("  {} -> {} ({} bytes)", req.path(), res.status, res.body.len());
                }
                res.ok()
            },
        );
        if let Err(error) = response
            && error != ApiError::NotFound
        {
            self.failure = Some(error);
        }
        if let (Some(timing), Some(start)) = (&mut self.timing, started) {
            match req {
                Request::HistoryList { .. } => timing.history += start.elapsed(),
                Request::MessageGet { .. } => timing.metadata += start.elapsed(),
                _ => (),
            }
        }
        response
    }
}

/// One signed-in account: its Gmail connection and the store.
struct Session {
    account: AccountKey,
    gmail: Gmail,
    store: Arc<Store>,
    events: Option<Receiver<StoreEvent>>,
    reader: Reader,
    new_mail: Option<i64>,
}

impl Session {
    fn open() -> Result<Session, String> {
        Self::connect(client()?, &state_dir()?)
    }

    fn connect(client: OAuthClient, dir: &std::path::Path) -> Result<Session, String> {
        migrate_token_file(dir, &client)?;
        let sub = fs::read_to_string(dir.join("account")).map_err(|_| "not signed in; run `gmail signin`")?;
        let db = dir.join("mail.db");
        let (store, events) = Store::open(&db, engine_heap::tag_thread).map_err(err)?;
        store.add_account(ACCOUNT).map_err(err)?;
        let reader = Reader::open(&db).map_err(err)?;
        let mut session = Self::new(client, ACCOUNT, sub.trim().to_owned(), Arc::new(store), reader)?;
        session.events = Some(events);
        Ok(session)
    }

    #[cfg(feature = "desktop")]
    fn for_account(account: AccountKey, sub: String, store: Arc<Store>, reader: Reader) -> Result<Session, String> {
        Self::new(client()?, account, sub, store, reader)
    }

    fn new(
        client: OAuthClient,
        account: AccountKey,
        sub: String,
        store: Arc<Store>,
        reader: Reader,
    ) -> Result<Session, String> {
        let gmail = Gmail {
            client,
            http: Http::new().map_err(err)?,
            sub,
            access: AccountAccess::default(),
            bucket: TokenBucket::full(0),
            started: Instant::now(),
            priority: Priority::Incremental,
            calls: 0,
            failure: None,
            timing: None,
        };
        Ok(Session { account, gmail, store, events: None, reader, new_mail: None })
    }

    fn sync(&mut self, threads: u32, mut progress: impl FnMut(usize, usize)) -> Result<(), String> {
        let store = &self.store;
        let mut emit = |batch, done, total| {
            store.apply_sync(batch)?;
            progress(done, total);
            Ok(())
        };
        let before = self.gmail.calls;
        reset_peak();
        let base = live_bytes();
        let cursor = self.reader.history_cursor(self.account).map_err(err)?;
        let cursor = if let Some(cursor) = cursor {
            cursor
        } else {
            let t = Instant::now();
            let (cursor, units) =
                sync::bootstrap(self.account, threads, &mut |r| self.gmail.fetch(r), &mut emit).map_err(err)?;
            println!("bootstrap: {units} units, {:.2} s", t.elapsed().as_secs_f64());
            cursor
        };
        let t = Instant::now();
        let mut apply_history = |batch: engine::model::SyncBatch| {
            let incoming = batch
                .changes
                .iter()
                .filter_map(|change| match change {
                    HistoryChange::Added(m)
                        if m.labels.contains(INBOX) && m.labels.contains(UNREAD) && !m.labels.contains("SENT") =>
                    {
                        Some(m.internal_ts)
                    }
                    _ => None,
                })
                .min();
            store.apply_sync(batch)?;
            if let Some(ts) = incoming {
                self.new_mail = Some(self.new_mail.map_or(ts, |old| old.min(ts)));
            }
            Ok(())
        };
        match sync::incremental(self.account, cursor, &mut |r| self.gmail.fetch(r), &mut apply_history) {
            Ok((new, units)) => println!(
                "incremental: cursor advanced by {}, {units} units, {:.2} s",
                new.0.saturating_sub(cursor.0),
                t.elapsed().as_secs_f64()
            ),
            Err(SyncError::CursorExpired) => {
                println!("incremental: cursor expired, resyncing");
                return self.resync();
            }
            Err(e) => return Err(e.to_string()),
        }
        self.flush_ops()?;
        println!(
            "calls: {}; engine heap peak: {} KB",
            self.gmail.calls - before,
            peak_bytes().saturating_sub(base) / 1024
        );
        self.report()
    }

    fn resync(&mut self) -> Result<(), String> {
        let store = &self.store;
        let local = self.reader.server_labels(self.account).map_err(err)?;
        store.clear_search_hits(self.account).map_err(err)?;
        let cached = local.len();
        let t = Instant::now();
        let (_, units) = sync::resync(self.account, local, &mut |r| self.gmail.fetch(r), &mut |b| store.apply_sync(b))
            .map_err(err)?;
        let after = self.reader.server_labels(self.account).map_err(err)?.len();
        println!(
            "resync: {cached} cached messages checked, {after} after, {units} units, {:.2} s",
            t.elapsed().as_secs_f64()
        );
        self.report()
    }

    fn backfill(&mut self, steps: usize) -> Result<(), String> {
        let key = format!("backfill/{}", self.account.0);
        let mut state = Backfill::decode(&self.reader.setting(&key).map_err(err)?.unwrap_or_default());
        self.gmail.priority = Priority::Backfill;
        for _ in 0..steps {
            if state == Backfill::Done {
                break;
            }
            let t = Instant::now();
            let store = &self.store;
            let reader = &self.reader;
            let known = |id: &str| reader.thread_key(self.account, id).ok().flatten().is_some();
            let (next, units) =
                sync::backfill_step(self.account, &state, 50, known, &mut |r| self.gmail.fetch(r), &mut |b| {
                    store.apply_sync(b)
                })
                .map_err(err)?;
            if matches!(state, Backfill::Inbox { .. }) && matches!(next, Backfill::Recent { .. }) {
                self.store.mark_complete(self.account).map_err(err)?;
                println!("backfill: Inbox complete; counts are exact");
            }
            self.store.set_setting(&key, &next.encode()).map_err(err)?;
            let cached = self.reader.server_labels(self.account).map_err(err)?.len();
            println!(
                "backfill step: {units} units, {:.2} s, {cached} messages cached, next stage {}",
                t.elapsed().as_secs_f64(),
                next.encode().split(' ').next().unwrap_or("")
            );
            state = next;
        }
        self.report()
    }

    fn bodies(&mut self, n: usize, label: &str) -> Result<(), String> {
        let ids = self.reader.missing_bodies(self.account, label, n).map_err(err)?;
        let t = Instant::now();
        let mut units = 0;
        let mut rows = Vec::new();
        reset_peak();
        let base = live_bytes();
        for id in &ids {
            rows.push(sync::fetch_body(id, &mut |r| self.gmail.fetch(r), &mut units).map_err(err)?);
        }
        let fetch_s = t.elapsed().as_secs_f64();
        let html = rows.iter().filter(|r| r.html_z.is_some()).count();
        let zipped: usize = rows.iter().map(|r| r.html_z.as_ref().map_or(0, Vec::len) + r.text_z.len()).sum();
        let attachments: usize = rows.iter().map(|r| r.attachments.len()).sum();
        let t = Instant::now();
        self.store.store_bodies(self.account, rows, now_ms()).map_err(err)?;
        let store_ms = t.elapsed().as_secs_f64() * 1e3;
        let mut read_back = 0;
        for id in &ids {
            if let Some((h, text)) = self.reader.body(self.account, id).map_err(err)? {
                read_back += usize::from(!text.is_empty() || h.is_some());
            }
        }
        println!(
            "bodies: {} fetched ({html} with HTML, {attachments} attachments), {units} units, {fetch_s:.2} s; \
             {zipped} bytes compressed, stored in {store_ms:.1} ms, {read_back} read back; heap peak {} KB",
            ids.len(),
            peak_bytes().saturating_sub(base) / 1024
        );
        Ok(())
    }

    fn search(&mut self, query: &str) -> Result<(), String> {
        let t = Instant::now();
        let local = self.reader.search_page(&[self.account], query, engine::store::SEARCH_PAGE).map_err(err)?;
        let local_ms = t.elapsed().as_secs_f64() * 1e3;
        println!("local: {} threads in {local_ms:.2} ms", local.rows.len());
        if local.first.is_empty() {
            return Ok(());
        }
        let t = Instant::now();
        let (count, units) =
            sync::server_search(self.account, query, None, &self.reader, &self.store, &mut |r| self.gmail.fetch(r))
                .map_err(err)?;
        let merged = self.reader.search(&[self.account], query, 50).map_err(err)?.unwrap_or_default();
        println!(
            "server: {count} messages, {} cached threads after merging, {units} units, {:.2} s",
            merged.len(),
            t.elapsed().as_secs_f64()
        );
        Ok(())
    }

    /// Sends every due op once and records the outcome.
    fn flush_ops(&mut self) -> Result<usize, String> {
        let due = self.store.take_due(self.account, now_ms()).map_err(err)?;
        for op in &due {
            let outcome = sync::dispatch(op, op.attempts, now_ms(), &mut |r| self.gmail.fetch(r));
            self.store.complete(op.op_id, outcome, now_ms()).map_err(err)?;
            println!("  sent op {}: {outcome:?}", op.op_id.0);
        }
        Ok(due.len())
    }

    /// Whether the newest Inbox thread is starred, from the visible labels.
    fn starred(&self, thread: ThreadKey) -> Result<bool, String> {
        let rows = self.reader.search(&[self.account], "is:starred in:inbox", 500).map_err(err)?.unwrap_or_default();
        Ok(rows.iter().any(|r| r.thread == thread))
    }

    /// Stars and unstars the newest Inbox thread through the journal, covering a sent op,
    /// undo of a queued op, undo of a sent op, and the history echo. Ends as it started.
    fn star_test(&mut self) -> Result<(), String> {
        let row =
            self.reader.page(self.account, INBOX, None, 1).map_err(err)?.into_iter().next().ok_or("Inbox is empty")?;
        let t = row.thread;
        let was = self.starred(t)?;
        let (on, off) = if was { (Intent::Unstar, Intent::Star) } else { (Intent::Star, Intent::Unstar) };
        let wait = || std::thread::sleep(Duration::from_millis(300));
        println!("newest Inbox thread starred: {was}");

        let op = self.store.intent(self.account, t, on.clone(), now_ms()).map_err(err)?.ok_or("no op")?;
        println!("1. {on:?} journaled as op {}; visible now: {}", op.0, self.starred(t)?);
        wait();
        self.flush_ops()?;
        self.sync(50, |_, _| {})?;
        println!("   after the history echo: {}", self.starred(t)?);

        let op = self.store.intent(self.account, t, off.clone(), now_ms()).map_err(err)?.ok_or("no op")?;
        let inverse = self.store.undo(op).map_err(err)?;
        println!("2. {off:?} undone while queued: inverse op {inverse:?}, pending {}", self.pending()?);

        let op = self.store.intent(self.account, t, on.clone(), now_ms()).map_err(err)?;
        let _ = op; // Already in that state on Gmail: a no-op modify.
        wait();
        self.flush_ops()?;
        let op = self.store.intent(self.account, t, off.clone(), now_ms()).map_err(err)?.ok_or("no op")?;
        wait();
        self.flush_ops()?;
        let inverse = self.store.undo(op).map_err(err)?.ok_or("expected an inverse op")?;
        println!("3. {off:?} sent, then undone: inverse op {} queued", inverse.0);
        wait();
        self.flush_ops()?;
        let op = self.store.intent(self.account, t, off.clone(), now_ms()).map_err(err)?;
        let _ = op;
        wait();
        self.flush_ops()?;
        self.sync(50, |_, _| {})?;
        let now = self.starred(t)?;
        println!("4. back to the start: starred {now} (was {was}); pending {}", self.pending()?);
        if now == was { Ok(()) } else { Err("the thread did not return to its starting state".into()) }
    }

    fn pending(&self) -> Result<i64, String> {
        self.reader.pending_ops(self.account).map_err(err)
    }

    fn report(&self) -> Result<(), String> {
        let changes = self.events.as_ref().map_or(0, |events| events.try_iter().count());
        let inbox = self.reader.count(self.account, View::Inbox).map_err(err)?;
        let primary = self.reader.count(self.account, View::Primary).map_err(err)?;
        let t = Instant::now();
        let page = self.reader.page(self.account, INBOX, None, 1_000).map_err(err)?;
        println!(
            "cached Inbox: {} threads, {} unread (complete: {}); Primary: {} threads; first page {} rows in {:.2} ms; \
             {changes} count events",
            inbox.threads,
            inbox.unread,
            inbox.complete,
            primary.threads,
            page.len(),
            t.elapsed().as_secs_f64() * 1e3
        );
        Ok(())
    }
}
