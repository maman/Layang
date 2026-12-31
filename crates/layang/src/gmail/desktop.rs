// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Qt owns the view and one transient document. Cache requests never wait for Gmail.
#![allow(unsafe_code, reason = "cxx-qt generates the C++ ABI boundary")]
#![allow(missing_debug_implementations, reason = "generated signal types and private mail content")]
use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtThread, CxxQtType, Initialize, Threading};
use cxx_qt_lib::QString;
use engine::model::{AccountKey, INBOX, Intent, LabelChange, Labels, OpId, StoreEvent, ThreadKey, ThreadRow};
use engine::oauth::{self, OAuthError};
use engine::store::calendar::{CalendarRequest, RSVP_DELAY_MS};
use engine::store::{Reader, SEARCH_PAGE, Store};
use engine::sync::{self, ApiError, Request};
use serde_json::{Value, json};

use super::{ACCOUNT, Session, engine_heap, err, now_ms, state_dir};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("shell.h");
        fn runLayang() -> i32;
        fn localZone() -> QString;
        fn localEventTime(value: &QString, zone: &QString, end: bool) -> QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Mailbox = super::MailboxRust;
        #[qsignal]
        fn update(self: Pin<&mut Mailbox>, json: &QString);
        #[qinvokable]
        fn folder(self: &Mailbox, label: &QString, account: i64);
        #[qinvokable]
        fn rename_account(self: &Mailbox, account: i64, name: &QString);
        #[qinvokable]
        fn page(self: &Mailbox, offset: u32);
        #[qinvokable]
        fn select_all(self: &Mailbox);
        #[qinvokable]
        fn selection_labels(self: &Mailbox, threads: &QString, moving: bool);
        #[qinvokable]
        fn open(self: &Mailbox, thread: i64);
        #[qinvokable]
        fn read(self: &Mailbox, id: &QString);
        #[qinvokable]
        fn change(self: &Mailbox, request: &QString);
        #[qinvokable]
        fn compose(self: &Mailbox, account: i64, key: &QString, mode: &QString, due: i64, snapshot: &QString);
        #[qinvokable]
        fn search(self: &Mailbox, query: &QString);
        #[qinvokable]
        fn preview(self: Pin<&mut Mailbox>, account: i64, query: &QString) -> u64;
        #[qinvokable]
        fn cancel_preview(self: Pin<&mut Mailbox>, id: u64);
        #[qsignal]
        fn preview_ready(self: Pin<&mut Mailbox>, id: u64, json: &QString);
        #[qinvokable]
        fn load_more(self: &Mailbox);
        #[qinvokable]
        fn suggest(self: &Mailbox, prefix: &QString, account: i64);
        #[qinvokable]
        fn rsvp(self: &Mailbox, account: i64, id: &QString, answer: &QString, undo: i64);
        #[qinvokable]
        fn edit_setting(self: &Mailbox, account: i64, request: &QString);
        #[qinvokable]
        fn undo(self: &Mailbox, op: i64);
        #[qinvokable]
        fn refresh(self: &Mailbox);
        #[qinvokable]
        fn signin(self: Pin<&mut Mailbox>, expected: i64, drive: bool);
        #[qinvokable]
        fn remove_account(self: Pin<&mut Mailbox>, account: i64);
        #[qinvokable]
        fn cancel_auth(self: &Mailbox);
        fn document(self: &Mailbox, url: &QString) -> QString;
    }
    impl cxx_qt::Threading for Mailbox {}
    impl cxx_qt::Initialize for Mailbox {}
}

enum Command {
    Folder(String, i64, u64),
    Rename(AccountKey, String),
    Search(String, u64),
    Preview(AccountKey, Preview),
    LoadMore(u64),
    Suggest(String, AccountKey),
    Rsvp(AccountKey, String, String, i64),
    EditSetting(AccountKey, String),
    Results(AccountKey, Option<ApiError>, u64),
    Connectivity(AccountKey, bool),
    Page(u32),
    SelectAll,
    SelectionLabels(Vec<i64>, bool),
    Open(ThreadKey),
    Read(String, u64),
    Change(String),
    Compose(AccountKey, String, String, i64, String),
    Undo(i64),
    SignIn {
        expected: AccountKey,
        sub: String,
        email: String,
        scopes: String,
        token: zeroize::Zeroizing<String>,
        reply: mpsc::Sender<Result<(), OAuthError>>,
    },
    Remove(AccountKey),
    Refresh,
    Reload,
}

#[derive(Default)]
pub struct MailboxRust {
    auth: Option<oauth::Cancellation>,
    commands: Option<mpsc::Sender<Command>>,
    preview_id: u64,
    previews: BTreeMap<u64, Arc<()>>,
    view: Arc<AtomicU64>,
    selection: Arc<AtomicU64>,
    document: Option<(String, QString)>,
}

impl Initialize for ffi::Mailbox {
    fn initialize(mut self: Pin<&mut Self>) {
        let (tx, rx) = mpsc::channel();
        self.as_mut().rust_mut().commands = Some(tx);
        let ui = self.qt_thread();
        let selection = self.selection.clone();
        let view = self.view.clone();
        std::thread::spawn(move || {
            engine_heap::tag_thread();
            if serve(&ui, &rx, selection, view).is_err() {
                emit(&ui, json!({"type":"error", "text":"Could not open the mailbox."}));
            }
        });
    }
}

impl ffi::Mailbox {
    fn send(&self, command: Command) {
        if let Some(tx) = &self.commands {
            let _ = tx.send(command);
        }
    }
    fn folder(&self, label: &QString, account: i64) {
        self.selection.fetch_add(1, Ordering::Relaxed);
        let view = self.view.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(Command::Folder(label.to_string(), account, view));
    }
    fn rename_account(&self, account: i64, name: &QString) {
        self.send(Command::Rename(AccountKey(account), name.to_string()));
    }
    fn search(&self, query: &QString) {
        self.selection.fetch_add(1, Ordering::Relaxed);
        let view = self.view.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(Command::Search(query.to_string(), view));
    }
    fn preview(mut self: Pin<&mut Self>, account: i64, query: &QString) -> u64 {
        let id = self.preview_id + 1;
        self.as_mut().rust_mut().preview_id = id;
        let active = Arc::new(());
        let preview = Preview { id, query: query.to_string(), active: Arc::downgrade(&active) };
        self.as_mut().rust_mut().previews.insert(id, active);
        self.send(Command::Preview(AccountKey(account), preview));
        id
    }
    fn cancel_preview(self: Pin<&mut Self>, id: u64) {
        self.rust_mut().previews.remove(&id);
    }
    fn load_more(&self) {
        self.send(Command::LoadMore(self.view.load(Ordering::Relaxed)));
    }
    fn suggest(&self, prefix: &QString, account: i64) {
        self.send(Command::Suggest(prefix.to_string(), AccountKey(account)));
    }
    fn rsvp(&self, account: i64, id: &QString, answer: &QString, undo: i64) {
        self.send(Command::Rsvp(AccountKey(account), id.to_string(), answer.to_string(), undo));
    }
    fn page(&self, offset: u32) {
        self.send(Command::Page(offset));
    }
    fn select_all(&self) {
        self.send(Command::SelectAll);
    }
    fn selection_labels(&self, threads: &QString, moving: bool) {
        if let Ok(ids) = serde_json::from_str(&threads.to_string()) {
            self.send(Command::SelectionLabels(ids, moving));
        }
    }
    fn open(&self, thread: i64) {
        self.selection.fetch_add(1, Ordering::Relaxed);
        self.send(Command::Open(ThreadKey(thread)));
    }
    fn read(&self, id: &QString) {
        let generation = self.selection.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(Command::Read(id.to_string(), generation));
    }
    fn change(&self, request: &QString) {
        self.send(Command::Change(request.to_string()));
    }
    fn compose(&self, account: i64, key: &QString, mode: &QString, due: i64, snapshot: &QString) {
        self.send(Command::Compose(AccountKey(account), key.to_string(), mode.to_string(), due, snapshot.to_string()));
    }
    fn undo(&self, op: i64) {
        self.send(Command::Undo(op));
    }
    fn edit_setting(&self, account: i64, request: &QString) {
        self.send(Command::EditSetting(AccountKey(account), request.to_string()));
    }
    fn refresh(&self) {
        self.send(Command::Refresh);
    }
    fn cancel_auth(&self) {
        if let Some(auth) = &self.auth {
            auth.cancel();
        }
    }
    fn remove_account(mut self: Pin<&mut Self>, account: i64) {
        self.selection.fetch_add(1, Ordering::Relaxed);
        self.as_mut().rust_mut().document = None;
        self.send(Command::Remove(AccountKey(account)));
    }
    fn signin(mut self: Pin<&mut Self>, expected: i64, drive: bool) {
        if self.auth.is_some() {
            return;
        }
        let ui = self.qt_thread();
        let Ok((client, auth)) = super::client().and_then(|c| oauth::begin(&c, drive).map(|a| (c, a)).map_err(err))
        else {
            emit(&ui, json!({"type":"authResult","state":"failed"}));
            return;
        };
        self.as_mut().rust_mut().auth = Some(auth.cancellation());
        let commands = self.commands.clone();
        emit(&ui, json!({"type":"browser","url":auth.url}));
        std::thread::spawn(move || {
            engine_heap::tag_thread();
            let result = super::Http::new().map_err(|_| OAuthError::Api(ApiError::Transient)).and_then(|http| {
                auth.finish(&http, &client, Duration::from_mins(15), |signed| {
                    if drive && !signed.scopes.split_whitespace().any(|s| s == oauth::DRIVE_SCOPE) {
                        return Err(OAuthError::Denied("Drive access was not granted".into()));
                    }
                    let (reply, result) = mpsc::channel();
                    commands
                        .ok_or(OAuthError::Storage)?
                        .send(Command::SignIn {
                            expected: AccountKey(expected),
                            sub: signed.sub.clone(),
                            email: signed.email.clone(),
                            scopes: signed.scopes.clone(),
                            token: signed.refresh_token.clone(),
                            reply,
                        })
                        .map_err(|_| OAuthError::Storage)?;
                    result.recv().map_err(|_| OAuthError::Storage)?
                })
            });
            let state = match result {
                Ok(_) => "ready",
                Err(OAuthError::Denied(_)) => "denied",
                Err(OAuthError::WrongAccount) => "wrongAccount",
                Err(OAuthError::Storage) => "storage",
                Err(OAuthError::Cancelled) => "cancelled",
                Err(_) => "failed",
            };
            let _ = ui.queue(move |mut mail| {
                mail.as_mut().rust_mut().auth = None;
                mail.update(&QString::from(json!({"type":"authResult","state":state}).to_string()));
            });
        });
    }
    fn document(&self, url: &QString) -> QString {
        self.document.as_ref().filter(|(key, _)| *key == url.to_string()).map_or_default(|(_, html)| html.clone())
    }
}

type Ui = CxxQtThread<ffi::Mailbox>;

fn emit(ui: &Ui, event: Value) {
    let _ = ui.queue(move |mail| mail.update(&QString::from(event.to_string())));
}

fn emit_view(ui: &Ui, view: u64, event: Value) {
    let _ = ui.queue(move |mail| {
        if mail.view.load(Ordering::Relaxed) == view {
            mail.update(&QString::from(event.to_string()));
        }
    });
}

fn status(ui: &Ui, account: AccountKey, state: &str) {
    emit(ui, json!({"type":"status","account":account.0,"state":state}));
    if matches!(state, "ok" | "offline") {
        let online = state == "ok";
        let _ = ui.queue(move |mail| mail.send(Command::Connectivity(account, online)));
    }
}

fn failure_state(error: ApiError) -> &'static str {
    match error {
        ApiError::Auth => "auth",
        ApiError::KeyringUnavailable | ApiError::DesktopInactive => "keyring",
        ApiError::PortalMissing => "portal",
        ApiError::Quota => "quota",
        _ => "offline",
    }
}

fn invitation(reader: &Reader, account: AccountKey, id: &str) -> engine::store::Result<Value> {
    let Some(mut event) = reader.invitation(account, id)? else { return Ok(Value::Null) };
    for (start, end, zone, end_zone) in [
        (&mut event.start, &mut event.end, &event.timezone, &event.end_timezone),
        (&mut event.previous_start, &mut event.previous_end, &event.previous_timezone, &event.previous_end_timezone),
    ] {
        let finish_zone = if end_zone.is_empty() { zone } else { end_zone };
        *start = ffi::localEventTime(&QString::from(start.as_str()), &QString::from(zone.as_str()), false).to_string();
        *end =
            ffi::localEventTime(&QString::from(end.as_str()), &QString::from(finish_zone.as_str()), true).to_string();
    }
    let mut data = json!(event);
    data["localZone"] = json!(ffi::localZone().to_string());
    data["photoUrl"] = json!(reader.photo_url(account, &event.organizer)?);
    Ok(data)
}

fn deliver(
    ui: &Ui,
    reader: &Reader,
    account: AccountKey,
    id: String,
    generation: u64,
    body: Option<(Option<String>, String)>,
) {
    let invite = invitation(reader, account, &id).ok();
    let attachments: Vec<_> = reader
        .attachments(account, &id)
        .unwrap_or_default()
        .into_iter()
        .filter(|a| !a.name.is_empty())
        .map(|a| json!({"id":a.part_id,"name":a.name,"mime":a.mime,"size":a.size}))
        .collect();
    let _ = ui.queue(move |mut mail| {
        if mail.selection.load(Ordering::Relaxed) != generation {
            return;
        }
        let event = if let Some((html, text)) = body {
            let url = format!("mail://body/{generation}");
            let content = match html.filter(|s| !s.trim().is_empty()) {
                Some(s) if s.contains(r#"<article id="m-body" class="m "#) => s,
                Some(legacy) => format!(r#"<article id="m-body" class="m none">{legacy}</article>"#),
                None => format!(
                    r#"<article id="m-body" class="m none"><pre>{}</pre></article>"#,
                    ammonia::clean_text(&text)
                ),
            };
            let blocked = content.contains(" data-blocked-image=\"");
            mail.as_mut().rust_mut().document = Some((url.clone(), QString::from(content)));
            json!({"type":"body", "id":id, "url":url, "attachments":attachments, "imagesBlocked":blocked,"invitation":invite})
        } else {
            json!({"type":"bodyError", "id":id})
        };
        mail.update(&QString::from(event.to_string()));
    });
}

struct Preview {
    id: u64,
    query: String,
    active: std::sync::Weak<()>,
}

impl Preview {
    fn start(self, ui: &Ui, cache: &Cache, account: AccountKey) {
        if self.active.strong_count() == 0 {
            return;
        }
        let rows = cache.reader.search(&[account], &self.query, 1001).ok().flatten().unwrap_or_default();
        let worker = cache.workers.get(&account).filter(|_| !cache.offline.contains(&account));
        let state = if worker.is_some() { "pending" } else { "offline" };
        self.deliver(ui, state, &rows, rows.len().min(1000), rows.len() > 1000);
        if let Some((tx, _)) = worker
            && let Err(mpsc::SendError(Network::Preview(p))) = tx.send(Network::Preview(self))
        {
            p.deliver(ui, "failed", &[], 0, false);
        }
    }

    fn check_gmail(&self, ui: &Ui, session: &mut Session) {
        let result = sync::filter_preview(session.account, &self.query, &session.reader, &session.store, &mut |req| {
            if self.active.strong_count() == 0 {
                return Err(ApiError::Transient);
            }
            session.gmail.fetch(req)
        });
        match result {
            Ok((rows, count, more)) => self.deliver(ui, "gmail", &rows, count, more),
            Err(_) => self.deliver(ui, "failed", &[], 0, false),
        }
    }

    fn deliver(&self, ui: &Ui, state: &'static str, rows: &[ThreadRow], count: usize, more: bool) {
        let id = self.id;
        let rows: Vec<_> = rows
            .iter()
            .take(3)
            .map(|t| {
                let from = t.participants.split(',').next().unwrap_or_default();
                let from = from.split_once('<').map_or(from, |(name, _)| name).trim();
                json!({"from":from,"subject":t.subject,"time":t.time})
            })
            .collect();
        let result = json!({"state":state,"rows":rows,"count":count,"more":more});
        let _ = ui.queue(move |mut mail| {
            if mail.previews.contains_key(&id) {
                if state != "pending" {
                    mail.as_mut().cancel_preview(id);
                }
                mail.preview_ready(id, &QString::from(result.to_string()));
            }
        });
    }
}

enum Network {
    SignedIn,
    RsvpDue,
    Fetch(String, u64),
    Search(String, u64, Option<String>),
    Preview(Preview),
    Refresh,
    Flush,
}

fn serve(
    ui: &Ui,
    commands: &mpsc::Receiver<Command>,
    selection: Arc<AtomicU64>,
    view: Arc<AtomicU64>,
) -> Result<(), String> {
    let dir = state_dir()?;
    if dir.join("refresh-token").exists() {
        super::migrate_token_file(&dir, &super::client()?)?;
    }
    let db = dir.join("mail.db");
    let (store, events) = Store::open(&db, engine_heap::tag_thread).map_err(err)?;
    let reader = Reader::open(&db).map_err(err)?;
    if dir.join("account").try_exists().map_err(err)? {
        let sub = std::fs::read_to_string(dir.join("account")).map_err(err)?;
        store.add_account(ACCOUNT).map_err(err)?;
        store.bind_account(ACCOUNT, sub.trim()).map_err(err)?;
    }
    let mut cache = Cache {
        reader,
        store: Arc::new(store),
        events,
        label: String::new(),
        view: 0,
        matches: Vec::new(),
        search_limit: SEARCH_PAGE,
        searches: BTreeMap::new(),
        offline: std::collections::BTreeSet::new(),
        names: std::collections::BTreeMap::new(),
        scope: None,
        accounts: Vec::new(),
        opened: ACCOUNT,
        undo: Batch::default(),
        workers: BTreeMap::new(),
        selection,
        current_view: view,
    };
    let accounts = cache.reader.accounts().map_err(err)?;
    if accounts.is_empty() {
        status(ui, AccountKey(0), "firstRun");
    }
    for (key, _) in accounts {
        if let Some(sub) = cache.reader.account_sub(key).map_err(err)? {
            cache.start(ui, key, sub);
        }
    }
    let mut next_wake = Instant::now();
    loop {
        let command = if Instant::now() >= next_wake {
            next_wake = Instant::now() + Duration::from_secs(15);
            match cache.store.wake_due(now_ms()) {
                Ok(n) if n > 0 && cache.view != 0 => Command::Reload,
                Ok(_) => continue,
                Err(_) => {
                    emit(ui, json!({"type":"error","text":"Could not wake snoozed conversations."}));
                    continue;
                }
            }
        } else {
            match commands.recv_timeout(next_wake.saturating_duration_since(Instant::now())) {
                Ok(command) => command,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        };
        if cache.handle(ui, command).is_err() {
            emit(ui, json!({"type":"error","text":"Could not update the mailbox. Try refreshing."}));
        }
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct Change {
    threads: Vec<i64>,
    action: String,
    #[serde(default)]
    add: Labels,
    #[serde(default)]
    remove: Labels,
    #[serde(default)]
    wake: i64,
}

impl Change {
    fn intent(&self, ids: &Labels, now: i64) -> Option<Intent> {
        let mut change = match self.action.as_str() {
            "archive" if ids.contains(INBOX) => return Some(Intent::Archive),
            "read" if ids.contains("UNREAD") => return Some(Intent::MarkRead),
            "unread" if !ids.contains("UNREAD") => return Some(Intent::MarkUnread),
            "star" if !ids.contains("STARRED") => return Some(Intent::Star),
            "unstar" if ids.contains("STARRED") => return Some(Intent::Unstar),
            "snooze" if self.wake > now && ids.contains(INBOX) => return Some(Intent::Snooze { wake_ts: self.wake }),
            "delete" | "spam" | "notSpam" => {
                let (add, remove) = match self.action.as_str() {
                    "delete" => ("TRASH", [INBOX, "SPAM"]),
                    "spam" => ("SPAM", [INBOX, "TRASH"]),
                    _ => (INBOX, ["SPAM", "TRASH"]),
                };
                LabelChange { add: Labels::from([add.to_owned()]), remove: remove.map(str::to_owned).into() }
            }
            "labels" | "move" => {
                if (self.action == "move" && self.add.is_empty())
                    || self
                        .add
                        .iter()
                        .chain(&self.remove)
                        .any(|id| id.is_empty() || id.starts_with('~') || id.contains(char::is_whitespace))
                {
                    return None;
                }
                let mut remove = self.remove.clone();
                if self.action == "move" {
                    remove.extend([INBOX, "SPAM", "TRASH"].map(str::to_owned));
                }
                LabelChange { add: self.add.clone(), remove }
            }
            _ => return None,
        };
        // A dispatched Undo inverts the payload. Don't invert labels we didn't change.
        change.remove.retain(|id| ids.contains(id) && !change.add.contains(id));
        change.add.retain(|id| !ids.contains(id));
        (!change.add.is_empty() || !change.remove.is_empty()).then_some(Intent::Labels(change))
    }
}

#[derive(Default)]
struct Batch {
    id: i64,
    // Local snoozes have no journal id; undo them with Unsnooze.
    ops: Vec<(ThreadKey, Option<OpId>)>,
}

struct Cache {
    reader: Reader,
    store: Arc<Store>,
    events: mpsc::Receiver<StoreEvent>,
    label: String,
    view: u64,
    matches: Vec<ThreadRow>,
    search_limit: usize,
    searches: BTreeMap<AccountKey, &'static str>,
    offline: std::collections::BTreeSet<AccountKey>,
    names: std::collections::BTreeMap<AccountKey, Vec<(String, String)>>,
    scope: Option<AccountKey>,
    accounts: Vec<AccountKey>,
    opened: AccountKey,
    undo: Batch,
    workers: BTreeMap<AccountKey, (mpsc::Sender<Network>, std::thread::JoinHandle<()>)>,
    selection: Arc<AtomicU64>,
    current_view: Arc<AtomicU64>,
}

impl Cache {
    fn start(&mut self, ui: &Ui, key: AccountKey, sub: String) {
        if let Some((tx, _)) = self.workers.get(&key) {
            let _ = tx.send(Network::SignedIn);
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (selection, view) = (self.selection.clone(), self.current_view.clone());
        let store = self.store.clone();
        let target = ui.clone();
        let worker = std::thread::spawn(move || {
            engine_heap::tag_thread();
            #[cfg(debug_assertions)]
            if let Ok(script) = std::env::var("LAYANG_FIXTURE") {
                return fixture_network(&target, key, &rx, &script);
            }
            let session = state_dir()
                .and_then(|dir| Reader::open(&dir.join("mail.db")).map_err(err))
                .and_then(|reader| Session::for_account(key, sub, store, reader));
            match session {
                Ok(session) => network(session, &target, &rx, &selection, &view),
                Err(_) => status(&target, key, "auth"),
            }
        });
        self.workers.insert(key, (tx, worker));
    }

    fn sign_in(
        &mut self,
        ui: &Ui,
        expected: AccountKey,
        sub: String,
        email: &str,
        token: &str,
        scopes: &str,
    ) -> Result<(), OAuthError> {
        if expected.0 != 0 && self.reader.account_sub(expected).map_err(|_| OAuthError::Storage)?.as_ref() != Some(&sub)
        {
            return Err(OAuthError::WrongAccount);
        }
        super::Vault::open().and_then(|vault| vault.save(&sub, token)).map_err(|_| OAuthError::Storage)?;
        let key = self.store.register_account(&sub, email).map_err(|_| OAuthError::Storage)?;
        self.store.save_scopes(key, scopes).map_err(|_| OAuthError::Storage)?;
        self.start(ui, key, sub);
        Ok(())
    }

    fn remove(&mut self, ui: &Ui, key: AccountKey) -> engine::store::Result<()> {
        let sub = self.reader.account_sub(key)?;
        if let Some((tx, worker)) = self.workers.remove(&key) {
            drop(tx);
            let _ = worker.join();
        }
        if let Some(sub) = sub
            && super::Vault::open().and_then(|vault| vault.delete(&sub)).is_err()
        {
            self.start(ui, key, sub);
            emit(ui, json!({"type":"error","text":"Unlock the keyring to remove this account."}));
            return Ok(());
        }
        if key == ACCOUNT {
            let path = state_dir().map_err(|_| engine::store::StoreError::Closed)?.join("account");
            if let Err(e) = std::fs::remove_file(path)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                return Err(engine::store::StoreError::Corrupt(e));
            }
        }
        self.store.remove_account(key)?;
        self.undo.ops.clear();
        self.searches.remove(&key);
        self.offline.remove(&key);
        if self.scope == Some(key) {
            self.scope = None;
        }
        emit(ui, json!({"type":"removed","account":key.0}));
        if self.reader.accounts()?.is_empty() {
            status(ui, AccountKey(0), "firstRun");
        }
        Ok(())
    }

    fn selection_labels(&self, ui: &Ui, threads: &[i64], moving: bool) -> engine::store::Result<()> {
        let Some(&first) = threads.first() else { return Ok(()) };
        let owner = self.reader.thread_account(ThreadKey(first))?;
        let mut counts = BTreeMap::new();
        for &key in threads {
            if self.reader.thread_account(ThreadKey(key))? != owner {
                emit_view(
                    ui,
                    self.view,
                    json!({"type":"error","text":"Select conversations in one account to change labels."}),
                );
                return Ok(());
            }
            if moving {
                continue;
            }
            for id in self.reader.thread_labels(owner, ThreadKey(key))? {
                *counts.entry(id).or_insert(0_usize) += 1;
            }
        }
        emit_view(
            ui,
            self.view,
            json!({"type":"selectionLabels","threads":threads,"counts":counts,"account":owner.0,"moving":moving}),
        );
        Ok(())
    }

    fn select_all(&self, ui: &Ui) -> engine::store::Result<()> {
        let ids: Vec<_> = if self.label.starts_with("~search:") {
            self.matches.iter().map(|row| row.thread.0).collect()
        } else {
            let mut ids = Vec::new();
            for &account in &self.accounts {
                ids.extend(self.reader.folder_threads(account, &self.label)?.into_iter().map(|key| key.0));
            }
            ids
        };
        emit_view(ui, self.view, json!({"type":"selection","threads":ids}));
        Ok(())
    }

    fn rsvp(&self, ui: &Ui, account: AccountKey, id: &str, answer: &str, undo: i64) -> engine::store::Result<()> {
        let mut op = None;
        if undo > 0 {
            self.store.undo_rsvp(OpId(undo), now_ms())?;
        } else if !answer.is_empty() {
            op = Some(self.store.rsvp(account, id, answer, now_ms())?.0);
            if let Some((tx, _)) = self.workers.get(&account) {
                let _ = tx.send(Network::RsvpDue);
            }
        }
        emit(
            ui,
            json!({"type":"invitation","account":account.0,"id":id,"op":op,"undone":undo>0,
                    "invitation":invitation(&self.reader,account,id)?}),
        );
        Ok(())
    }

    fn suggest(&self, ui: &Ui, prefix: &str, account: AccountKey) -> engine::store::Result<()> {
        let mut matches = Vec::new();
        let keys = if account.0 == 0 { &self.accounts[..] } else { std::slice::from_ref(&account) };
        for &key in keys {
            matches.extend(self.reader.suggestions(key, prefix)?);
        }
        matches.sort_by_key(|m| std::cmp::Reverse((m.frequency, m.recent)));
        let mut seen = std::collections::BTreeSet::new();
        let items: Vec<_> = matches
            .into_iter()
            .filter(|m| seen.insert(m.address.to_ascii_lowercase()))
            .take(8)
            .map(|m| json!({"email":m.address,"name":m.name,"photoUrl":m.photo}))
            .collect();
        let event = json!({"type":"suggestions","prefix":prefix,"account":account.0,"items":items});
        if account.0 == 0 {
            emit_view(ui, self.view, event);
        } else {
            emit(ui, event);
        }
        Ok(())
    }

    fn handle(&mut self, ui: &Ui, command: Command) -> engine::store::Result<()> {
        match command {
            Command::Folder(label, account, view) => {
                self.scope = (account != 0).then_some(AccountKey(account));
                self.view = view;
                self.label = label;
                self.searches.clear();
                self.matches.clear();
            }
            Command::Rsvp(account, id, answer, undo) => return self.rsvp(ui, account, &id, &answer, undo),
            Command::Suggest(prefix, account) => return self.suggest(ui, &prefix, account),
            Command::Preview(account, preview) => {
                preview.start(ui, self, account);
                return Ok(());
            }
            Command::Search(query, view) => {
                self.view = view;
                self.label = format!("~search:{query}");
                self.searches.clear();
                self.matches.clear();
                self.search_limit = SEARCH_PAGE;
                return self.search_page(ui, &query, SearchAction::Start);
            }
            Command::LoadMore(view) => {
                if self.view == view
                    && !self.searches.values().any(|s| *s == "pending")
                    && let Some(query) = self.label.strip_prefix("~search:").map(str::to_owned)
                {
                    self.search_limit = self.matches.len() + SEARCH_PAGE;
                    self.searches.clear();
                    return self.search_page(ui, &query, SearchAction::More);
                }
                return Ok(());
            }
            Command::Results(key, error, view) => {
                if self.view != view || !self.accounts.contains(&key) {
                    return Ok(());
                }
                if let Some(error) = error {
                    self.searches.insert(key, if error == ApiError::Transient { "offline" } else { "failed" });
                } else {
                    self.searches.remove(&key);
                }
                if let Some(query) = self.label.strip_prefix("~search:").map(str::to_owned) {
                    return self.search_page(ui, &query, SearchAction::Received);
                }
            }
            Command::Connectivity(key, online) => {
                let changed = if online { self.offline.remove(&key) } else { self.offline.insert(key) };
                if changed && let Some(query) = self.label.strip_prefix("~search:").map(str::to_owned) {
                    if !online || self.searches.get(&key) != Some(&"offline") {
                        return self.search_page(ui, &query, SearchAction::Reload);
                    }
                    self.searches.remove(&key);
                    return self.search_page(ui, &query, SearchAction::Reconnect(key));
                }
                return Ok(());
            }
            Command::Reload => (),
            Command::SignIn { expected, sub, email, scopes, token, reply } => {
                let result = self.sign_in(ui, expected, sub, &email, &token, &scopes);
                drop(token);
                let _ = reply.send(result);
            }
            Command::Remove(key) => self.remove(ui, key)?,
            Command::Refresh => {
                for (tx, _) in self.workers.values() {
                    let _ = tx.send(Network::Refresh);
                }
                return Ok(());
            }
            Command::Rename(account, name) => self.store.rename_account(account, &name)?,
            Command::SelectAll => return self.select_all(ui),
            Command::SelectionLabels(threads, moving) => return self.selection_labels(ui, &threads, moving),
            Command::Page(offset) => return self.page(ui, offset),
            Command::Open(thread) => return self.open(ui, thread),
            Command::Read(id, generation) => {
                if let Some(body) = self.reader.body(self.opened, &id)? {
                    deliver(ui, &self.reader, self.opened, id, generation, Some(body));
                } else if let Some((tx, _)) = self.workers.get(&self.opened)
                    && self.reader.has_message(self.opened, &id)?
                {
                    let _ = tx.send(Network::Fetch(id, generation));
                } else {
                    deliver(ui, &self.reader, self.opened, id, generation, None);
                }
                return Ok(());
            }
            Command::Compose(account, key, mode, due, snapshot) => {
                let result = self.compose(account, &key, &mode, due, &snapshot);
                emit(ui, json!({"type":"compose","key":key,"mode":mode,"error":result.err()}));
                return Ok(());
            }
            Command::Change(request) => self.change(ui, &request),
            Command::EditSetting(account, request) => {
                self.edit_setting(ui, account, &request);
                return Ok(());
            }
            Command::Undo(op) => self.undo(ui, op),
        }
        self.folders(ui)
    }

    fn edit_setting(&self, ui: &Ui, account: AccountKey, request: &str) {
        let data: Value = serde_json::from_str(request).unwrap_or_default();
        match self.queue_setting(account, &data) {
            Ok(op) => {
                emit(ui, json!({"type":"settingChange","account":account.0,"kind":data["kind"],"op":op.map(|id|id.0)}));
                if !self.offline.contains(&account)
                    && let Some((tx, _)) = self.workers.get(&account)
                {
                    let _ = tx.send(Network::Flush);
                }
            }
            Err(_) => emit(ui, json!({"type":"settingError"})),
        }
    }

    fn queue_setting(&self, account: AccountKey, data: &Value) -> engine::store::Result<Option<OpId>> {
        let invalid = || engine::store::StoreError::InvalidSetting;
        let op = match data["kind"].as_str() {
            Some("undo") => {
                self.store.undo(OpId(data["op"].as_i64().ok_or_else(invalid)?))?;
                return Ok(None);
            }
            Some("signature") => {
                let email = data["email"].as_str().ok_or_else(invalid)?;
                let html = data["html"].as_str().ok_or_else(invalid)?;
                let alias = self
                    .reader
                    .settings_rows(account, "sendAs")?
                    .into_iter()
                    .find(|a| a["email"] == email)
                    .ok_or_else(invalid)?;
                let original = alias["signature"].as_str().unwrap_or_default();
                if original == html {
                    return Ok(None);
                }
                self.store.edit_signature(account, email, original, html)?
            }
            Some("create") => self.store.create_filter(account, &data["spec"].to_string())?,
            Some("delete" | "edit") => {
                let id = data["id"].as_str().ok_or_else(invalid)?;
                let mut old = self
                    .reader
                    .settings_rows(account, "filters")?
                    .into_iter()
                    .find(|f| f["id"] == id && f["pending"] != true)
                    .ok_or_else(invalid)?;
                old.as_object_mut().ok_or_else(invalid)?.remove("id");
                if data["kind"] == "delete" {
                    self.store.delete_filter(account, id, &old.to_string())?
                } else if old == data["spec"] {
                    return Ok(None);
                } else {
                    self.store.edit_filter(account, id, &old.to_string(), &data["spec"].to_string())?
                }
            }
            _ => return Err(invalid()),
        };
        Ok(Some(op))
    }

    fn compose(
        &self,
        account: AccountKey,
        key: &str,
        mode: &str,
        due: i64,
        snapshot: &str,
    ) -> Result<(), &'static str> {
        let draft = engine::store::compose::Draft::prepare(account, key.to_owned(), mode, due, snapshot)?;
        self.store.queue_compose(draft).map_err(|_| "Could not save this message locally.")?;
        if !self.offline.contains(&account)
            && let Some((tx, _)) = self.workers.get(&account)
        {
            let _ = tx.send(Network::Flush);
        }
        Ok(())
    }

    fn page(&self, ui: &Ui, offset: u32) -> engine::store::Result<()> {
        let mut rows = Vec::new();
        let page = if self.label.starts_with("~search:") {
            self.matches.iter().skip(offset as usize).take(64).cloned().collect()
        } else {
            self.reader.page_at(&self.accounts, &self.label, offset, 64)?
        };
        for row in page {
            let owner = self.reader.thread_account(row.thread)?;
            let ids = self.reader.thread_labels(owner, row.thread)?;
            let labels: Vec<_> = self
                .names
                .get(&owner)
                .into_iter()
                .flatten()
                .filter(|(key, _)| ids.contains(key))
                .map(|(_, name)| name)
                .collect();
            let mut quoted = false;
            let first = row
                .participants
                .split(|c| {
                    if c == '"' {
                        quoted = !quoted;
                    }
                    c == ',' && !quoted
                })
                .next()
                .unwrap_or_default();
            let email = first.rsplit('<').next().unwrap_or_default().trim_end_matches('>');
            rows.push(json!({"account":owner.0,"thread":row.thread.0, "subject":row.subject, "time":row.time,
                        "photoUrl":self.reader.photo_url(owner,email)?,
                        "participants":row.participants,"snippet":row.snippet,"count":row.msg_count,
                        "unread":row.unread,"starred":ids.contains("STARRED"),"labels":labels,
                        "inbox":ids.contains(INBOX),"labelIds":ids,"woken":row.woken}));
        }
        emit_view(ui, self.view, json!({"type":"page","label":self.label,"offset":offset,"rows":rows}));
        Ok(())
    }

    fn open(&mut self, ui: &Ui, thread: ThreadKey) -> engine::store::Result<()> {
        self.opened = self.reader.thread_account(thread)?;
        let headers = self.reader.conversation(self.opened, thread)?;
        let account = self.account_setting(self.opened, "email")?.unwrap_or_default();
        let messages: Vec<_> = headers
            .iter()
            .map(|m| {
                let (from, email) = m.from.trim().strip_suffix('>').and_then(|s| s.rsplit_once('<')).map_or_else(
                    || (m.from.as_str(), if m.from.contains('@') { m.from.as_str() } else { "" }),
                    |(name, email)| (name.trim().trim_matches('"'), email.trim()),
                );
                json!({"id":m.gm_id,"from":if from.is_empty() {email} else {from},"email":email,
                            "photoUrl":self.reader.photo_url(self.opened,email).ok().flatten(),
                            "isMe":!email.is_empty() && email.eq_ignore_ascii_case(&account),"to":m.to,"cc":m.cc,
                            "mailingList":m.mailing_list,"starred":m.labels.contains("STARRED"),
                            "failedSenderDomain":m.failed_sender_domain,
                            "time":m.internal_ts,"snippet":m.snippet})
            })
            .collect();
        emit(
            ui,
            json!({"type":"thread","thread":thread.0,"messages":messages,
                    "gone":headers.is_empty(),"spam":headers.iter().any(|m| m.labels.contains("SPAM")),
                    "mailingList":headers.iter().any(|m| m.mailing_list),
                    "subject":headers.last().map(|m| &m.subject)}),
        );
        Ok(())
    }

    fn change(&mut self, ui: &Ui, request: &str) {
        let Ok(change) = serde_json::from_str::<Change>(request) else {
            emit(ui, json!({"type":"error","text":"Invalid mailbox change."}));
            return;
        };
        // A Gmail label ID can mean different things in two accounts.
        let owners: Result<BTreeMap<_, _>, _> = change
            .threads
            .iter()
            .map(|&key| self.reader.thread_account(ThreadKey(key)).map(|owner| (key, owner)))
            .collect();
        let Ok(owners) = owners else {
            emit(ui, json!({"type":"error","text":"The selection changed. Please select the conversations again."}));
            return;
        };
        if matches!(change.action.as_str(), "labels" | "move")
            && owners.values().any(|key| Some(key) != owners.values().next())
        {
            emit(ui, json!({"type":"error","text":"Select conversations in one account to change labels."}));
            return;
        }
        let mut batch = Batch { id: self.undo.id + 1, ops: Vec::new() };
        let mut seen = std::collections::BTreeSet::new();
        let mut threads = Vec::new();
        let mut failed = false;
        let now = now_ms();
        for &key in &change.threads {
            if !seen.insert(key) {
                continue;
            }
            let thread = ThreadKey(key);
            let Some(&owner) = owners.get(&key) else { continue };
            let Ok(mut ids) = self.reader.thread_labels(owner, thread) else {
                failed = true;
                continue;
            };
            if ids.contains("~snoozed") && change.action != "snooze" {
                ids.insert(INBOX.to_owned());
            }
            let Some(intent) = change.intent(&ids, now) else { continue };
            if let Ok(op) = self.store.intent(owner, thread, intent, now) {
                batch.ops.push((thread, op));
                threads.push(key);
            } else {
                failed = true;
            }
        }
        if !threads.is_empty() {
            self.undo = batch;
            emit(ui, json!({"type":"changed","action":change.action,"threads":threads,"op":self.undo.id}));
            for (tx, _) in self.workers.values() {
                let _ = tx.send(Network::Flush);
            }
        }
        if failed || threads.is_empty() {
            emit(ui, json!({"type":"error","text":"Some conversations could not be changed."}));
        }
    }

    fn undo(&mut self, ui: &Ui, op: i64) {
        if self.undo.id != op || self.undo.ops.is_empty() {
            return;
        }
        let mut threads = Vec::new();
        let count = self.undo.ops.len();
        for (thread, journal) in self.undo.ops.drain(..) {
            let result = match journal {
                Some(id) => self.store.undo(id),
                None => self
                    .reader
                    .thread_account(thread)
                    .and_then(|owner| self.store.intent(owner, thread, Intent::Unsnooze, now_ms())),
            };
            if result.is_ok() {
                threads.push(thread.0);
            }
        }
        if !threads.is_empty() {
            emit(ui, json!({"type":"undone","threads":threads,"thread":threads[0],"op":op}));
            for (tx, _) in self.workers.values() {
                let _ = tx.send(Network::Flush);
            }
        }
        if threads.len() != count {
            emit(ui, json!({"type":"error","text":"Some changes could not be undone."}));
        }
    }

    fn account_setting(&self, account: AccountKey, key: &str) -> engine::store::Result<Option<String>> {
        if account == ACCOUNT { self.reader.setting(key) } else { self.reader.setting(&format!("{}:{key}", account.0)) }
    }

    fn folders(&mut self, ui: &Ui) -> engine::store::Result<()> {
        for event in self.events.try_iter() {
            if let StoreEvent::ViewEmptied { account, view, .. } = event
                && account == self.scope
            {
                emit_view(ui, self.view, json!({"type":"emptied","label":view.label_id()}));
            }
        }
        self.accounts.clear();
        self.names.clear();
        let mut directory = Vec::new();
        let mut total = 0;
        let system = [
            ("INBOX", "Inbox"),
            ("~primary", "Primary"),
            ("~social", "Social"),
            ("~promotions", "Promotions"),
            ("~updates", "Updates"),
            ("~forums", "Forums"),
            ("STARRED", "Starred"),
            ("~snoozed", "Snoozed"),
            ("DRAFT", "Drafts"),
            ("SENT", "Sent"),
            ("~all", "All Mail"),
            ("SPAM", "Spam"),
            ("TRASH", "Trash"),
            ("IMPORTANT", "Important"),
        ];
        for (account, name) in self.reader.accounts()? {
            let counts = self.reader.label_counts(account)?;
            if self.scope.is_none_or(|key| key == account) {
                self.accounts.push(account);
                total += counts.get(&self.label).map_or(0, |c| c.0);
            }
            let email = self.account_setting(account, "email")?.unwrap_or_else(|| "Gmail".to_owned());
            let names: Vec<(String, String)> = self
                .account_setting(account, "labels")?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            let labels: Vec<_> = system
                .into_iter()
                .chain(names.iter().map(|(id, name)| (id.as_str(), name.as_str())))
                .map(|(id, name)| {
                    let (total, unread) = counts.get(id).copied().unwrap_or_default();
                    json!({"id":id,"name":name,"total":total,"unread":unread})
                })
                .collect();
            self.names.insert(account, names);
            let mut aliases: Vec<Value> = self
                .account_setting(account, "sendAs")?
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
            for alias in &mut aliases {
                if let Some(address) = alias["email"].as_str() {
                    alias["photoUrl"] = json!(self.reader.photo_url(account, address)?);
                }
            }
            let scopes = self.reader.setting(&format!("{}:scopes", account.0))?;
            let grants = oauth::Grants::from_scopes(scopes.as_deref().unwrap_or_default());
            directory.push(json!({"key":account.0,"email":email,"displayName":name.as_ref().unwrap_or(&email),
                "needsConsent":scopes.is_none(),"contacts":grants.contacts,"otherContacts":grants.other_contacts,"calendar":grants.calendar,
                "photoUrl":self.reader.photo_url(account,&email)?,
                "localName":name,"labels":labels,"aliases":aliases}));
        }
        emit_view(ui, self.view, json!({"type":"folders","accounts":directory}));
        if let Some(query) = self.label.strip_prefix("~search:").map(str::to_owned) {
            return self.search_page(ui, &query, SearchAction::Reload);
        }
        emit_view(ui, self.view, json!({"type":"folder","label":self.label,"count":total}));
        Ok(())
    }

    fn search_page(&mut self, ui: &Ui, query: &str, action: SearchAction) -> engine::store::Result<()> {
        let mut page = self.reader.search_page(&self.accounts, query, self.search_limit)?;
        let more =
            page.local_more || page.next.keys().any(|k| self.workers.contains_key(k) && !self.offline.contains(k));
        // Keep the prefix in place even when Gmail returns a newer thread on a later page.
        if matches!(action, SearchAction::More | SearchAction::Received) {
            let seen: std::collections::BTreeSet<_> = self.matches.iter().map(|r| r.thread).collect();
            self.matches.extend(
                page.rows
                    .into_iter()
                    .filter(|r| !seen.contains(&r.thread))
                    .take(self.search_limit - self.matches.len()),
            );
        } else {
            self.matches = page.rows;
        }
        for &key in &self.accounts {
            if self.offline.contains(&key) && self.searches.get(&key) == Some(&"pending") {
                self.searches.insert(key, "offline");
            }
            if self.searches.contains_key(&key)
                || matches!(action, SearchAction::Reload)
                || matches!(action, SearchAction::Reconnect(k) if k != key)
            {
                continue;
            }
            let token = if matches!(action, SearchAction::Start | SearchAction::Reconnect(_))
                && self.search_limit == SEARCH_PAGE
                && page.first.contains(&key)
            {
                None
            } else if self.search_limit > SEARCH_PAGE
                && self.matches.len() < self.search_limit
                && let Some(token) = page.next.remove(&key)
            {
                Some(token)
            } else {
                continue;
            };
            let state = if !self.offline.contains(&key)
                && let Some((tx, _)) = self.workers.get(&key)
            {
                let _ = tx.send(Network::Search(query.to_owned(), self.view, token));
                "pending"
            } else {
                "offline"
            };
            self.searches.insert(key, state);
        }
        let state = ["pending", "offline", "failed"].into_iter().find(|s| self.searches.values().any(|v| v == s));
        emit_view(
            ui,
            self.view,
            json!({"type":"folder","label":self.label,"count":self.matches.len(),"searchState":state,"more":more}),
        );
        Ok(())
    }
}

/// Debug builds only: `LAYANG_FIXTURE` stands in for Gmail so screenshots never reach a real account.
/// Each account's sync ends in the given status: `download` (first download, 1,240 of about 5,000),
/// `quota`, `portal`, or anything else for a healthy sync. Refresh reloads the cached view.
#[cfg(debug_assertions)]
fn fixture_network(ui: &Ui, account: AccountKey, rx: &mpsc::Receiver<Network>, script: &str) {
    match script {
        "download" => {
            status(ui, account, "downloading");
            emit(ui, json!({"type":"progress", "account":account.0, "done":1240, "total":5000}));
        }
        "quota" => status(ui, account, failure_state(ApiError::Quota)),
        "offline" => status(ui, account, "offline"),
        "portal" => status(ui, account, failure_state(ApiError::PortalMissing)),
        _ => status(ui, account, "ok"),
    }
    while let Ok(event) = rx.recv() {
        match event {
            Network::Refresh => {
                let _ = ui.queue(|mail| mail.send(Command::Reload));
            }
            Network::Preview(p) => p.deliver(ui, "failed", &[], 0, false),
            _ => (),
        }
    }
}

#[derive(Clone, Copy)]
enum SearchAction {
    Start,
    More,
    Received,
    Reconnect(AccountKey),
    Reload,
}

fn network(mut session: Session, ui: &Ui, rx: &mpsc::Receiver<Network>, selection: &AtomicU64, view: &AtomicU64) {
    let account = session.account;
    let mut next = Instant::now();
    let mut flush = None;
    let mut directory = true;
    let mut people_due = Instant::now();
    let mut reply_due = None;
    loop {
        session.gmail.failure = None;
        let deadline = flush.unwrap_or(next).min(next).min(reply_due.unwrap_or(next));
        let mut outgoing = false;
        let reload = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Network::Fetch(id, generation)) => {
                if selection.load(Ordering::Relaxed) != generation {
                    continue;
                }
                let body = sync::fetch_body(&id, &mut |req| session.gmail.fetch(req), &mut 0)
                    .ok()
                    .and_then(|row| session.store.store_bodies(account, vec![row], now_ms()).ok())
                    .and_then(|()| session.reader.body(account, &id).ok().flatten());
                deliver(ui, &session.reader, account, id, generation, body);
                false
            }
            Ok(Network::Preview(p)) => {
                p.check_gmail(ui, &mut session);
                continue;
            }
            Ok(Network::Search(query, generation, token)) => {
                let current = || view.load(Ordering::Relaxed) == generation;
                if !current() {
                    continue;
                }
                let result = sync::server_search(account, &query, token, &session.reader, &session.store, &mut |req| {
                    if current() { session.gmail.fetch(req) } else { Err(ApiError::Transient) }
                });
                if !current() {
                    continue;
                }
                let error = result.err().map(|_| session.gmail.failure.unwrap_or(ApiError::Permanent(500)));
                let _ = ui.queue(move |mail| mail.send(Command::Results(account, error, generation)));
                false
            }
            Ok(Network::RsvpDue) => {
                reply_due = Some(Instant::now() + Duration::from_millis(RSVP_DELAY_MS.unsigned_abs()));
                continue;
            }
            Ok(Network::Flush) => {
                flush = Some(Instant::now() + Duration::from_millis(engine::store::COALESCE_MS.into()));
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) if flush == Some(deadline) => {
                flush = None;
                outgoing = true;
                session.flush_ops().is_ok_and(|n| n > 0)
            }
            event => {
                if reply_due == Some(deadline) && event.is_err() {
                    reply_due = None;
                }
                if matches!(event, Ok(Network::SignedIn)) {
                    session.gmail.access = super::AccountAccess::default();
                }
                let manual = event.is_ok();
                if manual {
                    session.gmail.access.desktop(engine::oauth::DesktopEvent::Retry);
                }
                let before = session.reader.history_cursor(account).ok();
                if manual || before == Some(None) {
                    status(ui, account, "downloading");
                }
                let ok = session
                    .sync(50, |done, total| {
                        emit(ui, json!({"type":"progress", "account":account.0, "done":done, "total":total}));
                        let _ = ui.queue(|mail| mail.send(Command::Reload));
                    })
                    .is_ok();
                let changed = ok && (manual || directory) && session.directory().is_ok();
                outgoing = ok;
                if changed {
                    directory = false;
                }
                if session.gmail.failure.is_none() {
                    status(ui, account, if ok { "ok" } else { "offline" });
                }
                next = Instant::now() + Duration::from_secs(if ok { 15 } else { 60 });
                let contacts = if ok && (manual || Instant::now() >= people_due) {
                    people_due = Instant::now() + Duration::from_mins(30);
                    session.sync_contacts()
                } else {
                    false
                };
                contacts || changed || manual || before != session.reader.history_cursor(account).ok()
            }
        };
        if outgoing && session.gmail.failure.is_none() {
            session.deliver_outgoing(ui);
        }
        session.report_status(ui, reload);
    }
}

impl Session {
    fn deliver_outgoing(&mut self, ui: &Ui) {
        let mut filters_changed = false;
        while self.gmail.failure.is_none() {
            match self.store.dispatch_filter(self.account, now_ms(), |write| self.gmail.fetch(&write.request())) {
                Ok(Some(_)) => filters_changed = true,
                Ok(None) => break,
                Err(error) => {
                    if matches!(
                        error,
                        sync::SyncError::Api(ApiError::Permanent(_) | ApiError::NotFound) | sync::SyncError::Store(_)
                    ) {
                        emit(ui, json!({"type":"settingError"}));
                    }
                    break;
                }
            }
        }
        if filters_changed {
            if self.gmail.failure.is_none() {
                let _ = self.directory();
            }
            emit(ui, json!({"type":"filtersUpdated"}));
        }
        if self.flush_outgoing().is_err() {
            emit(
                ui,
                json!({"type":"error","text":"Gmail did not confirm the change. Check Drafts and Sent before trying again."}),
            );
        }
        if self.gmail.failure.is_none() {
            let result = self.flush_replies();
            if result.is_err() {
                emit(
                    ui,
                    json!({"type":"error","text":"Could not confirm the invitation response. Check the event before replying again."}),
                );
            }
            if !matches!(result, Ok(false)) {
                emit(ui, json!({"type":"refreshInvitation","account":self.account.0}));
            }
        }
    }

    fn report_status(&self, ui: &Ui, reload: bool) {
        let account = self.account;
        if let Some(error) = self.gmail.failure {
            status(ui, account, failure_state(error));
        }
        if reload {
            let _ = ui.queue(|mail| mail.send(Command::Reload));
        }
    }
}

impl super::Gmail {
    fn google(&mut self, url: &str, patch: Option<&str>) -> Result<String, ApiError> {
        self.access.request(
            || oauth::renew_access(&self.http, &self.client, &self.sub),
            |token| match patch {
                Some(body) => self.http.patch_json(url, token, body.to_owned())?.ok(),
                None => self.http.get(url, token)?.ok(),
            },
        )
    }
}

impl Session {
    fn grants(&self) -> oauth::Grants {
        let scopes = self.reader.setting(&format!("{}:scopes", self.account.0)).ok().flatten();
        oauth::Grants::from_scopes(scopes.as_deref().unwrap_or_default())
    }

    fn sync_contacts(&mut self) -> bool {
        let grants = self.grants();
        let mut synced = false;
        for (other, allowed) in [(false, grants.contacts), (true, grants.other_contacts)] {
            if allowed {
                synced |= self.store.sync_people(self.account, other, |url| self.gmail.google(url, None)).is_ok();
            }
        }
        synced
    }

    fn flush_replies(&mut self) -> Result<bool, sync::SyncError> {
        let key = if self.account == ACCOUNT { "email".to_owned() } else { format!("{}:email", self.account.0) };
        let Some(email) = self.reader.setting(&key).map_err(sync::SyncError::Store)? else { return Ok(false) };
        let calendar = self.grants().calendar;
        let mut changed = false;
        while self.store.dispatch_rsvp(self.account, &email, calendar, now_ms(), |req| match req {
            CalendarRequest::Get(url) => self.gmail.google(&url, None),
            CalendarRequest::Patch(url, body) => self.gmail.google(&url, Some(&body)),
            CalendarRequest::Gmail(request) => self.gmail.fetch(&request),
        })? {
            changed = true;
        }
        Ok(changed)
    }

    fn flush_outgoing(&mut self) -> Result<(), sync::SyncError> {
        while self.store.dispatch_compose(self.account, now_ms(), |req| self.gmail.fetch(req))? {}
        Ok(())
    }

    fn directory(&mut self) -> Result<(), String> {
        let prefix = if self.account == ACCOUNT { String::new() } else { format!("{}:", self.account.0) };
        let profile: Value = serde_json::from_str(&self.gmail.fetch(&Request::Profile).map_err(err)?).map_err(err)?;
        if let Some(email) = profile["emailAddress"].as_str() {
            self.store.set_setting(&format!("{prefix}email"), email).map_err(err)?;
        }
        let labels: Value = serde_json::from_str(&self.gmail.fetch(&Request::LabelsList).map_err(err)?).map_err(err)?;
        let mut names: Vec<_> = labels["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|l| l["type"] == "user" && l["labelListVisibility"] != "labelHide")
            .filter_map(|l| Some((l["id"].as_str()?, l["name"].as_str()?)))
            .collect();
        names.sort_by_key(|(_, name)| *name);
        // Gmail omits an empty collection. Keep the previous cache on failed calls.
        for (request, field, key) in [
            (Request::FiltersList, "filter", "filters"),
            (Request::ForwardingAddresses, "forwardingAddresses", "forwarding"),
        ] {
            if let Ok(response) = self.gmail.fetch(&request)
                && let Ok(mut data) = serde_json::from_str::<serde_json::Map<String, Value>>(&response)
            {
                let items = data.remove(field).unwrap_or_else(|| json!([]));
                if items.is_array() {
                    self.store.set_setting(&format!("{prefix}{key}"), &items.to_string()).map_err(err)?;
                }
            }
        }
        if let Ok(response) = self.gmail.fetch(&Request::SendAsList)
            && let Ok(data) = serde_json::from_str::<Value>(&response)
            && let Some(addresses) = data["sendAs"].as_array()
        {
            let aliases: Vec<_> = addresses
                .iter()
                .filter(|a| a["isPrimary"] == true || a["verificationStatus"] == "accepted")
                .filter_map(|a| {
                    Some(json!({"email":a["sendAsEmail"].as_str()?,"name":a["displayName"],"signature":a["signature"]}))
                })
                .collect();
            self.store.set_setting(&format!("{prefix}sendAs"), &json!(aliases).to_string()).map_err(err)?;
        }
        self.store.set_setting(&format!("{prefix}labels"), &json!(names).to_string()).map_err(err)
    }
}

#[must_use]
pub fn run() -> i32 {
    ffi::runLayang()
}

#[cfg(test)]
mod tests {
    use super::{Change, INBOX, Intent, Labels};

    #[test]
    fn delete_only_moves_to_trash_and_undo_preserves_archived_mail() -> Result<(), Box<dyn std::error::Error>> {
        let change: Change = serde_json::from_str(r#"{"action":"delete","threads":[1,2]}"#)?;
        for mut ids in [Labels::from([INBOX.to_owned()]), Labels::from(["Label_1".to_owned()])] {
            let before = ids.clone();
            let Some(Intent::Labels(delta)) = change.intent(&ids, 0) else {
                return Err("expected label change".into());
            };
            delta.apply(&mut ids);
            assert!(ids.contains("TRASH"));
            assert!(!ids.contains(INBOX));
            assert_eq!(change.intent(&ids, 0), None);
            delta.inverse().apply(&mut ids);
            assert_eq!(ids, before);
        }
        Ok(())
    }
}
