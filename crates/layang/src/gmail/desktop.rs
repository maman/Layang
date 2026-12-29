//! Qt owns the view and one transient document. Cache requests never wait for Gmail.
#![allow(unsafe_code, reason = "cxx-qt generates the C++ ABI boundary")]
#![allow(missing_debug_implementations, reason = "generated signal types and private mail content")]
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtThread, CxxQtType, Initialize, Threading};
use cxx_qt_lib::QString;
use engine::model::{Intent, OpId, ThreadKey};
use engine::store::{Reader, Store};
use engine::sync::{self, Request};
use serde_json::{Value, json};

use super::{ACCOUNT, Session, engine_heap, err, now_ms, state_dir};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("shell.h");
        fn runLayang() -> i32;
    }
    extern "RustQt" {
        #[qobject]
        type Mailbox = super::MailboxRust;
        #[qsignal]
        fn update(self: Pin<&mut Mailbox>, json: &QString);
        #[qinvokable]
        fn folder(self: &Mailbox, label: &QString);
        #[qinvokable]
        fn page(self: &Mailbox, offset: u32);
        #[qinvokable]
        fn open(self: &Mailbox, thread: i64);
        #[qinvokable]
        fn read(self: &Mailbox, id: &QString);
        #[qinvokable]
        fn archive(self: &Mailbox, thread: i64);
        #[qinvokable]
        fn undo(self: &Mailbox, op: i64);
        #[qinvokable]
        fn refresh(self: &Mailbox);
        fn document(self: &Mailbox, url: &QString) -> QString;
    }
    impl cxx_qt::Threading for Mailbox {}
    impl cxx_qt::Initialize for Mailbox {}
}

enum Command {
    Folder(String),
    Page(u32),
    Open(ThreadKey),
    Read(String, u64),
    Archive(ThreadKey),
    Undo(OpId),
    Refresh,
    Reload,
}

#[derive(Default)]
pub struct MailboxRust {
    commands: Option<mpsc::Sender<Command>>,
    selection: Arc<AtomicU64>,
    document: Option<(String, QString)>,
}

impl Initialize for ffi::Mailbox {
    fn initialize(mut self: Pin<&mut Self>) {
        let (tx, rx) = mpsc::channel();
        self.as_mut().rust_mut().commands = Some(tx);
        let ui = self.qt_thread();
        let selection = self.selection.clone();
        std::thread::spawn(move || {
            engine_heap::tag_thread();
            if serve(&ui, rx, selection).is_err() {
                emit(
                    &ui,
                    json!({"type":"error", "text":"Could not open mail. Run gmail signin, then restart Layang."}),
                );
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
    fn folder(&self, label: &QString) {
        self.selection.fetch_add(1, Ordering::Relaxed);
        self.send(Command::Folder(label.to_string()));
    }
    fn page(&self, offset: u32) {
        self.send(Command::Page(offset));
    }
    fn open(&self, thread: i64) {
        self.selection.fetch_add(1, Ordering::Relaxed);
        self.send(Command::Open(ThreadKey(thread)));
    }
    fn read(&self, id: &QString) {
        let generation = self.selection.fetch_add(1, Ordering::Relaxed) + 1;
        self.send(Command::Read(id.to_string(), generation));
    }
    fn archive(&self, thread: i64) {
        self.send(Command::Archive(ThreadKey(thread)));
    }
    fn undo(&self, op: i64) {
        self.send(Command::Undo(OpId(op)));
    }
    fn refresh(&self) {
        self.send(Command::Refresh);
    }
    fn document(&self, url: &QString) -> QString {
        self.document.as_ref().filter(|(key, _)| *key == url.to_string()).map_or_default(|(_, html)| html.clone())
    }
}

type Ui = CxxQtThread<ffi::Mailbox>;

fn emit(ui: &Ui, event: Value) {
    let _ = ui.queue(move |mail| mail.update(&QString::from(event.to_string())));
}

fn deliver(ui: &Ui, id: String, generation: u64, body: Option<(Option<String>, String)>) {
    let _ = ui.queue(move |mut mail| {
        if mail.selection.load(Ordering::Relaxed) != generation {
            return;
        }
        let event = if let Some((html, text)) = body {
            let url = format!("mail://body/{generation}");
            let content = html
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("<pre>{}</pre>", ammonia::clean_text(&text)));
            mail.as_mut().rust_mut().document = Some((url.clone(), QString::from(content)));
            json!({"type":"body", "id":id, "url":url})
        } else {
            json!({"type":"bodyError", "id":id})
        };
        mail.update(&QString::from(event.to_string()));
    });
}

enum Network {
    Fetch(String, u64),
    Refresh,
    Flush,
}

fn serve(ui: &Ui, commands: mpsc::Receiver<Command>, selection: Arc<AtomicU64>) -> Result<(), String> {
    let session = Session::open()?;
    let reader = Reader::open(&state_dir()?.join("mail.db")).map_err(err)?;
    let (tx, rx) = mpsc::channel();
    let mut cache = Cache {
        reader,
        store: session.store.clone(),
        label: String::new(),
        names: Vec::new(),
        undo: None,
        network: tx,
    };
    let target = ui.clone();
    std::thread::spawn(move || network(session, &target, &rx, &selection));
    for command in commands {
        if cache.handle(ui, command).is_err() {
            emit(ui, json!({"type":"error","text":"Could not update the mailbox. Try refreshing."}));
        }
    }
    Ok(())
}

struct Cache {
    reader: Reader,
    store: Arc<Store>,
    label: String,
    names: Vec<(String, String)>,
    undo: Option<(OpId, ThreadKey)>,
    network: mpsc::Sender<Network>,
}

impl Cache {
    fn handle(&mut self, ui: &Ui, command: Command) -> engine::store::Result<()> {
        match command {
            Command::Folder(label) => self.label = label,
            Command::Reload => (),
            Command::Refresh => {
                let _ = self.network.send(Network::Refresh);
                return Ok(());
            }
            Command::Page(offset) => {
                let mut rows = Vec::new();
                for row in self.reader.page_at(ACCOUNT, &self.label, offset, 64)? {
                    let ids = self.reader.thread_labels(ACCOUNT, row.thread)?;
                    let labels: Vec<_> =
                        self.names.iter().filter(|(key, _)| ids.contains(key)).map(|(_, name)| name).collect();
                    rows.push(json!({"thread":row.thread.0, "subject":row.subject, "time":row.time,
                        "participants":row.participants,"snippet":row.snippet,"count":row.msg_count,
                        "unread":row.unread,"starred":ids.contains("STARRED"),"labels":labels,
                        "inbox":ids.contains(super::INBOX)}));
                }
                emit(ui, json!({"type":"page","label":self.label,"offset":offset,"rows":rows}));
                return Ok(());
            }
            Command::Open(thread) => {
                let headers = self.reader.conversation(ACCOUNT, thread)?;
                let messages: Vec<_> = headers
                    .iter()
                    .map(|m| {
                        json!({"id":m.gm_id,"from":m.from,
                    "time":m.internal_ts,"snippet":m.snippet})
                    })
                    .collect();
                emit(
                    ui,
                    json!({"type":"thread","thread":thread.0,"messages":messages,
                    "subject":headers.last().map(|m| &m.subject)}),
                );
                return Ok(());
            }
            Command::Read(id, generation) => {
                if let Some(body) = self.reader.body(ACCOUNT, &id)? {
                    deliver(ui, id, generation, Some(body));
                } else if self.reader.has_message(ACCOUNT, &id)? {
                    let _ = self.network.send(Network::Fetch(id, generation));
                } else {
                    deliver(ui, id, generation, None);
                }
                return Ok(());
            }
            Command::Archive(thread) => {
                if !self.reader.thread_labels(ACCOUNT, thread)?.contains(super::INBOX) {
                    emit(ui, json!({"type":"error","text":"This conversation has already left the Inbox."}));
                    return self.folders(ui);
                }
                if let Some(op) = self.store.intent(ACCOUNT, thread, Intent::Archive, now_ms())? {
                    self.undo = Some((op, thread));
                    emit(ui, json!({"type":"archived","op":op.0,"thread":thread.0}));
                    let _ = self.network.send(Network::Flush);
                }
            }
            Command::Undo(op) => {
                if let Some((_, thread)) = self.undo.filter(|(last, _)| *last == op) {
                    self.store.undo(op)?;
                    self.undo = None;
                    emit(ui, json!({"type":"undone","thread":thread.0}));
                    let _ = self.network.send(Network::Flush);
                }
            }
        }
        self.folders(ui)
    }

    fn folders(&mut self, ui: &Ui) -> engine::store::Result<()> {
        let counts = self.reader.label_counts(ACCOUNT)?;
        let account = self.reader.setting("email")?.unwrap_or_else(|| "Gmail".to_owned());
        self.names = self.reader.setting("labels")?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let system = [
            ("INBOX", "Inbox"),
            ("~primary", "Primary"),
            ("STARRED", "Starred"),
            ("~snoozed", "Snoozed"),
            ("DRAFT", "Drafts"),
            ("SENT", "Sent"),
            ("IMPORTANT", "Important"),
            ("SPAM", "Spam"),
            ("TRASH", "Trash"),
        ];
        let labels: Vec<_> = system
            .into_iter()
            .chain(self.names.iter().map(|(id, name)| (id.as_str(), name.as_str())))
            .map(|(id, name)| json!({"id":id,"name":name,"unread":counts.get(id).map_or(0,|c|c.1)}))
            .collect();
        emit(ui, json!({"type":"folders","account":account,"labels":labels}));
        emit(ui, json!({"type":"folder","label":self.label,"count":counts.get(&self.label).map_or(0,|c|c.0)}));
        Ok(())
    }
}

fn network(mut session: Session, ui: &Ui, rx: &mpsc::Receiver<Network>, selection: &AtomicU64) {
    engine_heap::tag_thread();
    let mut next = Instant::now();
    let mut flush = None;
    let mut directory = true;
    loop {
        let deadline = flush.unwrap_or(next).min(next);
        let reload = match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Ok(Network::Fetch(id, generation)) => {
                if selection.load(Ordering::Relaxed) != generation {
                    continue;
                }
                let body = sync::fetch_body(&id, &mut |req| session.gmail.fetch(req), &mut 0)
                    .ok()
                    .and_then(|row| session.store.store_bodies(ACCOUNT, vec![row], now_ms()).ok())
                    .and_then(|()| session.reader.body(ACCOUNT, &id).ok().flatten());
                deliver(ui, id, generation, body);
                continue;
            }
            Ok(Network::Flush) => {
                flush = Some(Instant::now() + Duration::from_millis(engine::store::COALESCE_MS.into()));
                continue;
            }
            Err(mpsc::RecvTimeoutError::Timeout) if flush == Some(deadline) => {
                flush = None;
                session.flush_ops().is_ok_and(|n| n > 0)
            }
            event => {
                let manual = event.is_ok();
                if manual {
                    session.gmail.access.desktop(engine::oauth::DesktopEvent::Retry);
                    emit(ui, json!({"type":"status","text":"Syncing…"}));
                }
                let before = session.reader.history_cursor(ACCOUNT).ok();
                let ok = session.sync(50).is_ok();
                let changed = ok && (manual || directory) && session.directory().is_ok();
                if changed {
                    directory = false;
                }
                emit(
                    ui,
                    json!({"type":"status","text":if ok {"Synced just now"} else {"Offline · Showing cached mail"}}),
                );
                next = Instant::now() + Duration::from_secs(if ok { 15 } else { 60 });
                changed || manual || before != session.reader.history_cursor(ACCOUNT).ok()
            }
        };
        if reload {
            let _ = ui.queue(|mail| mail.send(Command::Reload));
        }
    }
}

impl Session {
    fn directory(&mut self) -> Result<(), String> {
        let profile: Value = serde_json::from_str(&self.gmail.fetch(&Request::Profile).map_err(err)?).map_err(err)?;
        if let Some(email) = profile["emailAddress"].as_str() {
            self.store.set_setting("email", email).map_err(err)?;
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
        self.store.set_setting("labels", &json!(names).to_string()).map_err(err)
    }
}

#[must_use]
pub fn run() -> i32 {
    ffi::runLayang()
}
