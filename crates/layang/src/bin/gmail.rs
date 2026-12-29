//! Development harness for real Gmail: `gmail check`, `gmail signin`, then `gmail sync [THREADS]`.
//!
//! State lives in `$XDG_DATA_HOME/layang-dev` (default `~/.local/share/layang-dev`): the
//! consent URL while signing in, the refresh token (mode 0600; the app will use the Secret
//! Service instead), and `mail.db`. The OAuth client is compiled in from
//! `LAYANG_GOOGLE_CLIENT_ID` and `LAYANG_GOOGLE_CLIENT_SECRET`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::http::Http;
use engine::model::{AccountKey, INBOX, View};
use engine::oauth::{self, AccessToken, OAuthClient};
use engine::quota::{Priority, TokenBucket};
use engine::store::{Reader, Store};
use engine::sync::{self, ApiError, GMAIL_BASE, Request, SyncError};
use layang::engine_heap::{self, EngineAlloc, live_bytes, peak_bytes, reset_peak};

#[global_allocator]
static GLOBAL: EngineAlloc = EngineAlloc;

const ACCOUNT: AccountKey = AccountKey(1);

fn main() -> ExitCode {
    engine_heap::tag_thread();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("signin") => signin(),
        Some("check") => check(),
        Some("sync") => sync(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(50)),
        _ => Err("usage: gmail check | gmail signin | gmail sync [THREADS]".to_owned()),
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

/// Checks HTTPS and the compiled-in client without signing in: Google answers a bad refresh
/// token with `invalid_grant` when it accepts the client, and `invalid_client` when it doesn't.
fn check() -> Result<(), String> {
    let http = Http::new().map_err(|e| e.to_string())?;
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
    let http = Http::new().map_err(|e| e.to_string())?;
    let auth = oauth::begin(&client).map_err(|e| e.to_string())?;
    let url_file = dir.join("auth-url");
    write_private(&url_file, &auth.url)?;
    println!("open the URL in {} in a browser on this machine; waiting up to 15 minutes", url_file.display());
    let result = auth.finish(&http, &client, Duration::from_mins(15));
    let _ = fs::remove_file(&url_file);
    let signed_in = result.map_err(|e| e.to_string())?;
    write_private(&dir.join("refresh-token"), &signed_in.refresh_token)?;
    println!("signed in as {} (sub {} digits)", mask(&signed_in.email), signed_in.sub.len());
    Ok(())
}

fn sync(threads: u32) -> Result<(), String> {
    let client = client()?;
    let dir = state_dir()?;
    let refresh_token =
        fs::read_to_string(dir.join("refresh-token")).map_err(|_| "not signed in; run `gmail signin`")?;
    let http = Http::new().map_err(|e| e.to_string())?;
    let mut access: AccessToken = oauth::refresh(&http, &client, refresh_token.trim()).map_err(|e| e.to_string())?;

    let db = dir.join("mail.db");
    let (store, events) = Store::open(&db, engine_heap::tag_thread).map_err(|e| e.to_string())?;
    store.add_account(ACCOUNT).map_err(|e| e.to_string())?;
    let reader = Reader::open(&db).map_err(|e| e.to_string())?;

    let start = Instant::now();
    let mut bucket = TokenBucket::full(0);
    let mut calls = 0u32;
    let mut fetch = |req: &Request| -> Result<String, ApiError> {
        let now = || u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        while let Err(wait_ms) = bucket.try_take(req.cost(), Priority::Incremental, now()) {
            std::thread::sleep(Duration::from_millis(wait_ms));
        }
        calls += 1;
        let url = format!("{GMAIL_BASE}{}", req.path());
        let res = http.get(&url, &access.token)?;
        if res.status != 401 {
            return res.ok();
        }
        // The access token expired or was revoked: refresh once and retry.
        access = oauth::refresh(&http, &client, refresh_token.trim()).map_err(|_| ApiError::Auth)?;
        http.get(&url, &access.token)?.ok()
    };
    let mut emit = |batch| store.apply_sync(batch);

    reset_peak();
    let base = live_bytes();
    let cursor = reader.history_cursor(ACCOUNT).map_err(|e| e.to_string())?;
    let cursor = if let Some(cursor) = cursor {
        cursor
    } else {
        let t = Instant::now();
        let (cursor, units) = sync::bootstrap(ACCOUNT, threads, &mut fetch, &mut emit).map_err(|e| e.to_string())?;
        println!("bootstrap: {threads} Inbox threads requested, {units} units, {:.2} s", t.elapsed().as_secs_f64());
        cursor
    };
    let t = Instant::now();
    match sync::incremental(ACCOUNT, cursor, &mut fetch, &mut emit) {
        Ok((new, units)) => println!(
            "incremental: cursor advanced by {}, {units} units, {:.2} s",
            new.0.saturating_sub(cursor.0),
            t.elapsed().as_secs_f64()
        ),
        Err(SyncError::CursorExpired) => println!("incremental: cursor expired; a resync is needed (not built yet)"),
        Err(e) => return Err(e.to_string()),
    }
    let changes = events.try_iter().count();

    let inbox = reader.count(ACCOUNT, View::Inbox).map_err(|e| e.to_string())?;
    let primary = reader.count(ACCOUNT, View::Primary).map_err(|e| e.to_string())?;
    let t = Instant::now();
    let page = reader.page(ACCOUNT, INBOX, None, 1_000).map_err(|e| e.to_string())?;
    let page_ms = t.elapsed().as_secs_f64() * 1e3;
    let newest_first = page.windows(2).all(|w| (w[0].time, w[0].thread.0) >= (w[1].time, w[1].thread.0));
    println!("calls: {calls}; count events: {changes}");
    println!(
        "cached Inbox: {} threads, {} unread; Primary: {} threads, {} unread",
        inbox.threads, inbox.unread, primary.threads, primary.unread
    );
    println!("first page: {} rows in {page_ms:.2} ms, newest first: {newest_first}", page.len());
    println!("engine heap peak: {} KB", peak_bytes().saturating_sub(base) / 1024);
    Ok(())
}
