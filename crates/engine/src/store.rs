// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! The SQLite store. One writer thread owns the only write connection and the
//! write journal; the GUI and search read through read-only WAL connections.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};

pub mod calendar;
pub mod compose;
mod drafts;
mod filters;
mod index;
pub mod people;
pub use drafts::{DraftTransfer, DraftWrite};
pub use filters::FilterWrite;
pub use index::{SEARCH_PAGE, SearchPage};

use crate::model::{
    AccountKey, BodyRow, Cause, DueOp, HistoryChange, HistoryId, INBOX, Intent, LabelChange, Labels, MessageMeta, OpId,
    OpOutcome, PageCursor, StoreEvent, SyncBatch, ThreadKey, ThreadRow, UNREAD, View, ViewCount,
};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS thread_label(
  account_key INT, label_id TEXT, sort_ts INT, thread_key INT,
  PRIMARY KEY (account_key, label_id, sort_ts DESC, thread_key DESC)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS tl_by_thread ON thread_label(thread_key);
CREATE TABLE IF NOT EXISTS thread(thread_key INTEGER PRIMARY KEY, account_key INT, gm_thread_id TEXT,
  subject TEXT, participants TEXT, snippet TEXT, msg_count INT, unread INT, woken INT DEFAULT 0,
  UNIQUE (account_key, gm_thread_id));
CREATE TABLE IF NOT EXISTS message(msg_key INTEGER PRIMARY KEY, account_key INT, gm_id TEXT,
  thread_key INT, internal_ts INT, from_name TEXT, subject TEXT, snippet TEXT,
  labels_server TEXT, labels_visible TEXT, UNIQUE (account_key, gm_id));
CREATE INDEX IF NOT EXISTS msg_by_thread ON message(thread_key, internal_ts);
CREATE TABLE IF NOT EXISTS history_cursor(account_key INTEGER PRIMARY KEY, history_id INT);
CREATE TABLE IF NOT EXISTS view_count(account_key INT, view TEXT, threads INT, unread INT,
  complete INT, PRIMARY KEY (account_key, view)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS account(added INTEGER PRIMARY KEY, account_key INT NOT NULL UNIQUE, display_name TEXT);
INSERT OR IGNORE INTO account(account_key) SELECT DISTINCT account_key FROM view_count ORDER BY account_key;
-- Reserve the legacy key and advance SQLite's durable allocation sequence past existing accounts.
CREATE TABLE IF NOT EXISTS account_identity(account_key INTEGER PRIMARY KEY AUTOINCREMENT, sub TEXT UNIQUE);
INSERT OR IGNORE INTO account_identity(account_key) VALUES (1);
INSERT OR IGNORE INTO account_identity(account_key) SELECT account_key FROM account;
CREATE TABLE IF NOT EXISTS pending_op(op_id INTEGER PRIMARY KEY AUTOINCREMENT, account_key INT, thread_key INT,
  payload TEXT, state INT, not_before INT, attempts INT);
CREATE INDEX IF NOT EXISTS op_due ON pending_op(state, not_before) WHERE state < 2;
CREATE TABLE IF NOT EXISTS outgoing(op_id INTEGER PRIMARY KEY, local_id TEXT NOT NULL UNIQUE,
  gmail_id TEXT, raw BLOB NOT NULL, revision INTEGER NOT NULL);
CREATE TRIGGER IF NOT EXISTS expire_outgoing AFTER DELETE ON pending_op WHEN OLD.thread_key IS NULL BEGIN
  DELETE FROM outgoing WHERE op_id=OLD.op_id;
END;
CREATE TABLE IF NOT EXISTS draft_transfer(
  op_id INTEGER PRIMARY KEY, src INT NOT NULL, dst INT NOT NULL CHECK(dst != src),
  src_id TEXT, dst_id TEXT, src_raw BLOB NOT NULL, dst_raw BLOB NOT NULL,
  reversing INT NOT NULL DEFAULT 0, UNIQUE(src, src_id));
CREATE TRIGGER IF NOT EXISTS expire_transfer AFTER DELETE ON pending_op WHEN OLD.thread_key IS NULL BEGIN
  DELETE FROM draft_transfer WHERE op_id = OLD.op_id;
END;
CREATE TABLE IF NOT EXISTS filter_op(op_id INTEGER PRIMARY KEY, gm_id TEXT, spec TEXT NOT NULL,
  present INT NOT NULL, wanted INT NOT NULL, undone INT NOT NULL DEFAULT 0);
CREATE TRIGGER IF NOT EXISTS expire_filter AFTER DELETE ON pending_op WHEN OLD.thread_key IS NULL BEGIN
  DELETE FROM filter_op WHERE op_id = OLD.op_id;
END;
CREATE TABLE IF NOT EXISTS snooze(thread_key INTEGER PRIMARY KEY, account_key INT, wake_ts INT,
  tombstone INT);
CREATE INDEX IF NOT EXISTS snooze_due ON snooze(wake_ts) WHERE tombstone = 0;
CREATE TABLE IF NOT EXISTS wake(thread_key INTEGER PRIMARY KEY, wake_ts INT, archived_by INT);
CREATE TRIGGER IF NOT EXISTS expire_wake AFTER DELETE ON pending_op BEGIN
  DELETE FROM wake WHERE thread_key = OLD.thread_key AND archived_by = OLD.op_id;
END;
CREATE TABLE IF NOT EXISTS body(msg_key INTEGER PRIMARY KEY, html BLOB, text BLOB, fetched_ts INT);
CREATE TABLE IF NOT EXISTS attachment(msg_key INT, part_id TEXT, gm_att_id TEXT, name TEXT, mime TEXT,
  size INT, content_id TEXT, PRIMARY KEY (msg_key, part_id)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS setting(key TEXT PRIMARY KEY, value TEXT) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS search_cursor(account_key INT,query_norm TEXT,next_token TEXT,fetched_at INT,
  PRIMARY KEY(account_key,query_norm)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS cursor_expiry ON search_cursor(fetched_at);
";

const CATEGORIES: [(&str, &str); 4] = [
    ("CATEGORY_SOCIAL", "~social"),
    ("CATEGORY_PROMOTIONS", "~promotions"),
    ("CATEGORY_UPDATES", "~updates"),
    ("CATEGORY_FORUMS", "~forums"),
];

/// Existing caches already include optimistic edits in `labels_visible` and hide snoozed Inbox rows.
fn backfill_virtual_labels(conn: &mut Connection) -> Result<()> {
    if conn.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? >= 1 {
        return Ok(());
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO thread_label
         SELECT account_key, '~all', MAX(internal_ts), thread_key FROM message
         WHERE instr(' ' || labels_visible || ' ', ' SPAM ') = 0
           AND instr(' ' || labels_visible || ' ', ' TRASH ') = 0 GROUP BY thread_key",
        [],
    )?;
    for (category, label) in CATEGORIES {
        tx.execute(
            "INSERT OR IGNORE INTO thread_label
             SELECT i.account_key, ?2, i.sort_ts, i.thread_key FROM thread_label i
             JOIN thread_label c ON c.thread_key = i.thread_key WHERE i.label_id = 'INBOX' AND c.label_id = ?1",
            params![category, label],
        )?;
    }
    tx.pragma_update(None, "user_version", 1)?;
    tx.commit()?;
    Ok(())
}

const QUEUED: i64 = 0;
const IN_FLIGHT: i64 = 1;
/// Acknowledged by Gmail; kept, outside the replay, so Undo can still queue the inverse.
const DONE: i64 = 2;
/// How long an acknowledged op stays undoable, longer than any undo notification.
const UNDO_WINDOW_MS: i64 = 60_000;
/// How long the dispatcher waits so ops on one account coalesce.
pub const COALESCE_MS: u32 = 250;

#[derive(Debug)]
pub enum StoreError {
    Sqlite(rusqlite::Error),
    UnknownAccount(AccountKey),
    AccountConflict,
    InvalidSetting,
    UnknownThread(ThreadKey),
    UnknownOp(OpId),
    /// A stored body didn't decompress.
    Corrupt(std::io::Error),
    /// The writer thread has stopped.
    Closed,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Sqlite(e) => write!(f, "sqlite: {e}"),
            StoreError::UnknownAccount(a) => write!(f, "no account {}", a.0),
            StoreError::AccountConflict => f.write_str("cannot bind account identity"),
            StoreError::InvalidSetting => f.write_str("invalid or stale Gmail setting"),
            StoreError::UnknownThread(t) => write!(f, "no thread {}", t.0),
            StoreError::UnknownOp(op) => write!(f, "no pending op {}", op.0),
            StoreError::Corrupt(e) => write!(f, "stored body unreadable: {e}"),
            StoreError::Closed => f.write_str("store thread stopped"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Sqlite(e)
    }
}

pub type Result<T> = std::result::Result<T, StoreError>;
type Reply<T> = mpsc::Sender<Result<T>>;

/// Requests the store thread serves, in arrival order.
enum StoreMsg {
    Calendar(calendar::Command),
    People(people::Command),
    Compose {
        draft: compose::Draft,
        reply: Reply<()>,
    },
    TakeOutgoing {
        account: AccountKey,
        now: i64,
        reply: Reply<Option<compose::Write>>,
    },
    OutgoingResult {
        write: compose::Write,
        result: std::result::Result<String, crate::sync::ApiError>,
        reply: Reply<()>,
    },
    AddAccount {
        account: AccountKey,
        reply: Reply<()>,
    },
    RegisterAccount {
        sub: String,
        email: String,
        reply: Reply<AccountKey>,
    },
    BindAccount {
        account: AccountKey,
        sub: String,
        reply: Reply<()>,
    },
    RemoveAccount {
        account: AccountKey,
        reply: Reply<()>,
    },
    RenameAccount {
        account: AccountKey,
        name: String,
        reply: Reply<()>,
    },
    Sync {
        batch: SyncBatch,
        reply: Reply<()>,
    },
    SearchHits {
        account: AccountKey,
        query: String,
        ids: Vec<String>,
        append: bool,
        next: Option<String>,
        reply: Reply<()>,
    },
    ClearSearch {
        account: AccountKey,
        reply: Reply<()>,
    },
    Intent {
        account: AccountKey,
        thread: ThreadKey,
        intent: Intent,
        now: i64,
        reply: Reply<Option<OpId>>,
    },
    Undo {
        op_id: OpId,
        reply: Reply<Option<OpId>>,
    },
    Transfer {
        draft: DraftTransfer,
        reply: Reply<OpId>,
    },
    TakeDraft {
        account: AccountKey,
        reply: Reply<Option<(OpId, DraftWrite)>>,
    },
    DraftResult {
        op_id: OpId,
        result: drafts::Outcome,
        now: i64,
        reply: Reply<()>,
    },
    Filter {
        account: AccountKey,
        change: filters::Change,
        reply: Reply<OpId>,
    },
    TakeFilter {
        account: AccountKey,
        reply: Reply<Option<(OpId, FilterWrite, bool)>>,
    },
    FilterResult {
        op_id: OpId,
        result: filters::Outcome,
        now: i64,
        reply: Reply<()>,
    },
    WakeDue {
        now: i64,
        reply: Reply<usize>,
    },
    TakeDue {
        account: AccountKey,
        now: i64,
        reply: Reply<Vec<DueOp>>,
    },
    Complete {
        op_id: OpId,
        outcome: OpOutcome,
        now: i64,
        reply: Reply<()>,
    },
    MarkComplete {
        account: AccountKey,
        reply: Reply<()>,
    },
    Bodies {
        account: AccountKey,
        bodies: Vec<BodyRow>,
        now: i64,
        reply: Reply<()>,
    },
    SetSetting {
        key: String,
        value: String,
        reply: Reply<()>,
    },
}

/// Handle to the store thread. Dropping it stops the thread after queued requests.
#[derive(Debug)]
pub struct Store {
    tx: Option<mpsc::Sender<StoreMsg>>,
    join: Option<JoinHandle<()>>,
}

impl Store {
    /// Opens or creates the database and starts the store thread, which calls
    /// `on_thread_start` first so the app can tag its allocations.
    pub fn open(path: &Path, on_thread_start: fn()) -> Result<(Store, mpsc::Receiver<StoreEvent>)> {
        let mut conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA cache_size = -2048;
             PRAGMA soft_heap_limit = 5242880; PRAGMA hard_heap_limit = 6291456;",
        )?;
        conn.execute_batch(SCHEMA)?;
        if !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('message') WHERE name='recipients')",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE message ADD COLUMN recipients TEXT NOT NULL DEFAULT '';
                 ALTER TABLE message ADD COLUMN cc TEXT NOT NULL DEFAULT '';
                 ALTER TABLE message ADD COLUMN mailing_list INT NOT NULL DEFAULT 0;
                 COMMIT;",
            )?;
        }
        if !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('message') WHERE name='failed_sender_domain')",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            conn.execute_batch("ALTER TABLE message ADD COLUMN failed_sender_domain TEXT")?;
        }
        if !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('filter_op') WHERE name='original')",
            [],
            |r| r.get::<_, bool>(0),
        )? {
            conn.execute_batch(
                "BEGIN;
                ALTER TABLE filter_op ADD COLUMN original TEXT;
                ALTER TABLE filter_op ADD COLUMN original_id TEXT;
                ALTER TABLE filter_op ADD COLUMN email TEXT;
                COMMIT;",
            )?;
        }
        backfill_virtual_labels(&mut conn)?;
        index::initialize(&mut conn)?;
        calendar::initialize(&conn)?;
        // A crash after POST but before its acknowledgement must not resend mail.
        conn.execute(
            "UPDATE pending_op SET state=?1 WHERE state=?2 AND op_id IN
          (SELECT op_id FROM outgoing WHERE gmail_id IS NULL OR payload IN ('send','sendAndArchive'))",
            params![compose::UNCERTAIN, IN_FLIGHT],
        )?;
        conn.execute(
            "UPDATE pending_op SET state=?1, attempts=attempts+1 WHERE thread_key IS NULL AND state=?2",
            params![QUEUED, IN_FLIGHT],
        )?;
        let (tx, rx) = mpsc::channel();
        let (events, events_rx) = mpsc::channel();
        let join = thread::Builder::new()
            .name("store".into())
            .spawn(move || {
                on_thread_start();
                let mut writer = Writer { conn, events };
                while let Ok(msg) = rx.recv() {
                    writer.handle(msg);
                    loop {
                        match rx.recv_timeout(std::time::Duration::from_secs(5)) {
                            Ok(msg) => writer.handle(msg),
                            Err(mpsc::RecvTimeoutError::Timeout) => {
                                let _ = writer.conn.execute_batch(
                                    "PRAGMA optimize;
                                    DELETE FROM search_hit WHERE fetched_at <= unixepoch()-604800;
                                    DELETE FROM search_cursor WHERE fetched_at <= unixepoch()-604800;
                                    INSERT INTO fts(fts,rank) VALUES('merge',16);",
                                );
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Disconnected) => return,
                        }
                    }
                }
            })
            .map_err(|_| StoreError::Closed)?;
        Ok((Store { tx: Some(tx), join: Some(join) }, events_rx))
    }

    fn call<T>(&self, msg: impl FnOnce(Reply<T>) -> StoreMsg) -> Result<T> {
        let (reply, rx) = mpsc::channel();
        self.tx.as_ref().ok_or(StoreError::Closed)?.send(msg(reply)).map_err(|_| StoreError::Closed)?;
        rx.recv().map_err(|_| StoreError::Closed)?
    }

    pub fn add_account(&self, account: AccountKey) -> Result<()> {
        self.call(|reply| StoreMsg::AddAccount { account, reply })
    }

    /// Reconnect by stable Google subject, even if the email address changed.
    pub fn register_account(&self, sub: &str, email: &str) -> Result<AccountKey> {
        self.call(|reply| StoreMsg::RegisterAccount { sub: sub.to_owned(), email: email.to_owned(), reply })
    }

    /// Associate the existing legacy cache with its verified subject, never a different one.
    pub fn bind_account(&self, account: AccountKey, sub: &str) -> Result<()> {
        self.call(|reply| StoreMsg::BindAccount { account, sub: sub.to_owned(), reply })
    }

    pub fn save_scopes(&self, account: AccountKey, scopes: &str) -> Result<()> {
        let grants = crate::oauth::Grants::from_scopes(scopes);
        for (other, allowed) in [(false, grants.contacts), (true, grants.other_contacts)] {
            if !allowed {
                self.clear_people(account, other)?;
            }
        }
        self.set_setting(&format!("{}:scopes", account.0), scopes)
    }

    pub fn remove_account(&self, account: AccountKey) -> Result<()> {
        self.call(|reply| StoreMsg::RemoveAccount { account, reply })
    }

    pub fn rename_account(&self, account: AccountKey, name: &str) -> Result<()> {
        self.call(|reply| StoreMsg::RenameAccount { account, name: name.trim().to_owned(), reply })
    }

    pub fn apply_sync(&self, batch: SyncBatch) -> Result<()> {
        self.call(|reply| StoreMsg::Sync { batch, reply })
    }

    /// Journals an intent and applies it locally. Returns the op, or `None` for local-only intents.
    pub fn intent(&self, account: AccountKey, thread: ThreadKey, intent: Intent, now: i64) -> Result<Option<OpId>> {
        self.call(|reply| StoreMsg::Intent { account, thread, intent, now, reply })
    }

    /// Undoes an op. A queued op is deleted; an op already sent gets an inverse op, which is returned.
    pub fn undo(&self, op_id: OpId) -> Result<Option<OpId>> {
        self.call(|reply| StoreMsg::Undo { op_id, reply })
    }

    /// Wake elapsed local snoozes across all accounts. Returns the number processed.
    pub fn wake_due(&self, now_ms: i64) -> Result<usize> {
        self.call(|reply| StoreMsg::WakeDue { now: now_ms, reply })
    }

    /// Marks due ops in flight, at most one per thread, in journal order.
    pub fn take_due(&self, account: AccountKey, now: i64) -> Result<Vec<DueOp>> {
        self.call(|reply| StoreMsg::TakeDue { account, now, reply })
    }

    /// Records what Gmail said about a dispatched op, at `now` (milliseconds since the epoch).
    pub fn complete(&self, op_id: OpId, outcome: OpOutcome, now: i64) -> Result<()> {
        self.call(|reply| StoreMsg::Complete { op_id, outcome, now, reply })
    }

    /// Marks an account's views fully cached, so a zero count means empty.
    pub fn mark_complete(&self, account: AccountKey) -> Result<()> {
        self.call(|reply| StoreMsg::MarkComplete { account, reply })
    }

    /// Stores fetched bodies and indexes their text, in one transaction.
    pub fn store_bodies(&self, account: AccountKey, bodies: Vec<BodyRow>, now: i64) -> Result<()> {
        self.call(|reply| StoreMsg::Bodies { account, bodies, now, reply })
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let (key, value) = (key.to_owned(), value.to_owned());
        self.call(|reply| StoreMsg::SetSetting { key, value, reply })
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.tx = None;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Per-thread membership that counts depend on.
#[expect(clippy::struct_excessive_bools, reason = "four independent memberships, not a state")]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Flags {
    inbox: bool,
    primary: bool,
    snoozed: bool,
    unread: bool,
}

impl Flags {
    fn in_view(self, view: View) -> bool {
        match view {
            View::Inbox => self.inbox,
            View::Primary => self.primary,
            View::Snoozed => self.snoozed,
        }
    }
}

type CountDeltas = BTreeMap<(AccountKey, View), (i64, i64)>;

struct Writer {
    conn: Connection,
    events: mpsc::Sender<StoreEvent>,
}

impl Writer {
    fn handle(&mut self, msg: StoreMsg) {
        // A dropped reply receiver only means the caller stopped waiting.
        match msg {
            StoreMsg::Calendar(command) => command.apply(self),
            StoreMsg::People(command) => command.apply(self),
            StoreMsg::Compose { draft, reply } => drop(reply.send(self.compose(&draft))),
            StoreMsg::TakeOutgoing { account, now, reply } => drop(reply.send(self.take_outgoing(account, now))),
            StoreMsg::OutgoingResult { write, result, reply } => drop(reply.send(self.finish_outgoing(&write, result))),
            StoreMsg::AddAccount { account, reply } => drop(reply.send(self.add_account(account))),
            StoreMsg::RegisterAccount { sub, email, reply } => drop(reply.send(self.register_account(&sub, &email))),
            StoreMsg::BindAccount { account, sub, reply } => drop(reply.send(self.bind_account(account, &sub))),
            StoreMsg::RemoveAccount { account, reply } => drop(reply.send(self.remove_account(account))),
            StoreMsg::RenameAccount { account, name, reply } => {
                let result = self.conn.execute(
                    "UPDATE account SET display_name=NULLIF(?1, '') WHERE account_key=?2",
                    params![name, account.0],
                );
                drop(reply.send(result.map(|_| ()).map_err(Into::into)));
            }
            StoreMsg::Sync { batch, reply } => drop(reply.send(self.apply_sync(&batch))),
            StoreMsg::SearchHits { account, query, ids, append, next, reply } => {
                drop(reply.send(index::save_hits(&mut self.conn, account, &query, &ids, append, next.as_deref())));
            }
            StoreMsg::ClearSearch { account, reply } => {
                drop(reply.send(index::clear(&mut self.conn, account)));
            }
            StoreMsg::Intent { account, thread, intent, now, reply } => {
                drop(reply.send(self.intent(account, thread, intent, now)));
            }
            StoreMsg::Undo { op_id, reply } => drop(reply.send(self.undo(op_id))),
            StoreMsg::Transfer { draft, reply } => drop(reply.send(self.transfer(&draft))),
            StoreMsg::TakeDraft { account, reply } => drop(reply.send(self.take_draft(account))),
            StoreMsg::DraftResult { op_id, result, now, reply } => {
                drop(reply.send(self.draft_result(op_id, result, now)));
            }
            StoreMsg::Filter { account, change, reply } => {
                drop(reply.send(self.filter_op(account, change)));
            }
            StoreMsg::TakeFilter { account, reply } => drop(reply.send(self.take_filter(account))),
            StoreMsg::FilterResult { op_id, result, now, reply } => {
                drop(reply.send(self.filter_result(op_id, result, now)));
            }
            StoreMsg::WakeDue { now, reply } => drop(reply.send(self.wake_due(now))),
            StoreMsg::TakeDue { account, now, reply } => drop(reply.send(self.take_due(account, now))),
            StoreMsg::Complete { op_id, outcome, now, reply } => {
                drop(reply.send(self.complete(op_id, outcome, now)));
            }
            StoreMsg::MarkComplete { account, reply } => drop(reply.send(self.mark_complete(account))),
            StoreMsg::Bodies { account, bodies, now, reply } => {
                drop(reply.send(self.store_bodies(account, &bodies, now)));
            }
            StoreMsg::SetSetting { key, value, reply } => drop(reply.send(self.set_setting(&key, &value))),
        }
    }

    /// Runs `f` in one transaction, recomputes every thread it touched, adjusts
    /// counts from the flag changes, commits, then emits the count events.
    fn write<R>(
        &mut self,
        f: impl FnOnce(&Transaction<'_>, &mut BTreeSet<ThreadKey>) -> Result<(R, Cause)>,
    ) -> Result<R> {
        let tx = self.conn.transaction()?;
        let mut touched = BTreeSet::new();
        let (out, cause) = f(&tx, &mut touched)?;
        let mut deltas = CountDeltas::new();
        for thread in touched {
            tx.prepare_cached("DELETE FROM search_hit WHERE thread_key=?")?.execute([thread.0])?;
            if let Some((account, old, new)) = recompute_thread(&tx, thread)? {
                for view in View::ALL {
                    let threads = i64::from(new.in_view(view)) - i64::from(old.in_view(view));
                    let unread =
                        i64::from(new.in_view(view) && new.unread) - i64::from(old.in_view(view) && old.unread);
                    if threads != 0 || unread != 0 {
                        let d = deltas.entry((account, view)).or_default();
                        d.0 += threads;
                        d.1 += unread;
                    }
                }
            }
        }
        let events = apply_counts(&tx, &deltas, cause)?;
        tx.commit()?;
        for event in events {
            // The GUI may be gone during shutdown; the commit already happened.
            let _ = self.events.send(event);
        }
        Ok(out)
    }

    fn add_account(&mut self, account: AccountKey) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("INSERT OR IGNORE INTO account_identity(account_key) VALUES (?1)", [account.0])?;
        Self::ensure_account(&tx, account)?;
        tx.commit()?;
        Ok(())
    }

    fn ensure_account(tx: &Transaction<'_>, account: AccountKey) -> Result<()> {
        tx.execute("INSERT OR IGNORE INTO account(account_key) VALUES (?1)", [account.0])?;
        for view in View::ALL {
            tx.execute(
                "INSERT OR IGNORE INTO view_count VALUES (?1, ?2, 0, 0, 0)",
                params![account.0, view.label_id()],
            )?;
        }
        Ok(())
    }

    fn register_account(&mut self, sub: &str, email: &str) -> Result<AccountKey> {
        if sub.trim().is_empty() {
            return Err(StoreError::AccountConflict);
        }
        let tx = self.conn.transaction()?;
        let account = AccountKey(tx.query_row(
            "INSERT INTO account_identity(sub) VALUES (?1) ON CONFLICT(sub) DO UPDATE SET sub=excluded.sub
             RETURNING account_key",
            [sub],
            |r| r.get(0),
        )?);
        Self::ensure_account(&tx, account)?;
        let key = if account.0 == 1 { "email".to_owned() } else { format!("{}:email", account.0) };
        tx.execute("INSERT OR REPLACE INTO setting VALUES (?1, ?2)", params![key, email])?;
        tx.commit()?;
        Ok(account)
    }

    fn bind_account(&self, account: AccountKey, sub: &str) -> Result<()> {
        if account.0 != 1
            || sub.trim().is_empty()
            || self.conn.execute(
                "UPDATE OR IGNORE account_identity SET sub=?1 WHERE account_key=1 AND (sub IS NULL OR sub=?1)
             AND EXISTS (SELECT 1 FROM account WHERE account_key=1)",
                [sub],
            )? == 0
        {
            return Err(StoreError::AccountConflict);
        }
        Ok(())
    }

    fn remove_account(&mut self, account: AccountKey) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "DELETE FROM wake WHERE thread_key IN (SELECT thread_key FROM thread WHERE account_key=?1)",
            [account.0],
        )?;
        // expire_transfer deletes the checkpoint, including when the other endpoint owns the pending write.
        tx.execute(
            "DELETE FROM pending_op WHERE account_key=?1 OR op_id IN (SELECT op_id FROM draft_transfer WHERE src=?1 OR dst=?1)",
            [account.0],
        )?;
        tx.execute(
            "DELETE FROM setting WHERE key GLOB ?1 || ':*' OR key='backfill/' || ?1
             OR (?1=1 AND key IN ('email','labels','sendAs','filters','forwarding','push/registration','unifiedpush/instance'))",
            [account.0],
        )?;
        for table in [
            "search_cursor",
            "search_hit",
            "contact",
            "snooze",
            "thread_label",
            "message",
            "thread",
            "history_cursor",
            "view_count",
            "account_identity",
            "account",
        ] {
            tx.execute(&format!("DELETE FROM {table} WHERE account_key=?1"), [account.0])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn apply_sync(&mut self, batch: &SyncBatch) -> Result<()> {
        let account = batch.account;
        self.write(|tx, touched| {
            // A network response started before removal must not repopulate the cache.
            if !tx.prepare_cached("SELECT 1 FROM account WHERE account_key=?1")?.exists([account.0])? {
                return Err(StoreError::UnknownAccount(account));
            }
            for change in &batch.changes {
                match change {
                    HistoryChange::Added(meta) => {
                        touched.insert(upsert_message(tx, account, meta)?);
                    }
                    HistoryChange::Deleted { gm_id } => {
                        if let Some((msg_key, thread, _)) = find_message(tx, account, gm_id)? {
                            tx.execute("DELETE FROM message WHERE msg_key=?", [msg_key])?;
                            touched.insert(thread);
                        }
                    }
                    HistoryChange::LabelsAdded { gm_id, labels } | HistoryChange::LabelsRemoved { gm_id, labels } => {
                        let Some((msg_key, thread, mut server)) = find_message(tx, account, gm_id)? else {
                            continue;
                        };
                        if matches!(change, HistoryChange::LabelsAdded { .. }) {
                            server.extend(labels.iter().cloned());
                        } else {
                            server.retain(|l| !labels.contains(l));
                        }
                        tx.execute(
                            "UPDATE message SET labels_server = ?2 WHERE msg_key = ?1",
                            params![msg_key, encode_labels(&server)],
                        )?;
                        touched.insert(thread);
                    }
                }
            }
            if let Some(cursor) = batch.cursor {
                tx.execute(
                    "INSERT OR REPLACE INTO history_cursor VALUES (?1, ?2)",
                    params![account.0, history_to_sql(cursor)],
                )?;
            }
            Ok(((), Cause::Sync))
        })
    }

    fn intent(&mut self, account: AccountKey, thread: ThreadKey, intent: Intent, now: i64) -> Result<Option<OpId>> {
        let owner: Option<i64> = self
            .conn
            .query_row("SELECT account_key FROM thread WHERE thread_key = ?1", [thread.0], |r| r.get(0))
            .optional()?;
        if owner != Some(account.0) {
            return Err(StoreError::UnknownThread(thread));
        }
        self.write(|tx, touched| {
            let mut op_id = None;
            match (&intent, intent.label_change()) {
                (_, Some(change)) => {
                    tx.execute(
                        "INSERT INTO pending_op (account_key, thread_key, payload, state, not_before, attempts)
                         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                        params![account.0, thread.0, encode_change(&change), QUEUED, now + i64::from(COALESCE_MS)],
                    )?;
                    let id = OpId(tx.last_insert_rowid());
                    if change.remove.contains(INBOX) {
                        // Keep the wake time only for Undo of this specific archive.
                        tx.execute(
                            "UPDATE wake SET archived_by = ?2 WHERE thread_key = ?1 AND archived_by IS NULL",
                            params![thread.0, id.0],
                        )?;
                    }
                    op_id = Some(id);
                }
                (Intent::Snooze { wake_ts }, None) => {
                    tx.execute(
                        "INSERT OR REPLACE INTO snooze VALUES (?1, ?2, ?3, 0)",
                        params![thread.0, account.0, wake_ts],
                    )?;
                }
                (Intent::Unsnooze, None) => {
                    tx.execute("DELETE FROM snooze WHERE thread_key = ?1", [thread.0])?;
                }
                _ => {}
            }
            touched.insert(thread);
            Ok((op_id, Cause::LocalOp { op_id, intent }))
        })
    }

    fn undo(&mut self, op_id: OpId) -> Result<Option<OpId>> {
        let op: Option<(i64, Option<i64>, String, i64)> = self
            .conn
            .query_row(
                "SELECT account_key, thread_key, payload, state FROM pending_op WHERE op_id = ?1",
                [op_id.0],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        let Some((account, thread, payload, state)) = op else {
            return Err(StoreError::UnknownOp(op_id));
        };
        let Some(thread) = thread else {
            return if payload.starts_with("filter-") {
                self.undo_filter(op_id, state)
            } else {
                self.undo_transfer(op_id, state)
            };
        };
        self.write(|tx, touched| {
            touched.insert(ThreadKey(thread));
            let cause = Cause::Undo { op_id };
            tx.execute(
                "UPDATE wake SET archived_by = NULL WHERE thread_key = ?1 AND archived_by = ?2",
                params![thread, op_id.0],
            )?;
            if state == QUEUED {
                tx.execute("DELETE FROM pending_op WHERE op_id = ?1", [op_id.0])?;
                return Ok((None, cause));
            }
            // Already acknowledged: drop its record so a second Undo can't queue another inverse.
            if state == DONE {
                tx.execute("DELETE FROM pending_op WHERE op_id = ?1", [op_id.0])?;
            }
            // Already sent: queue the inverse, due at once, behind any op still in flight.
            tx.execute(
                "INSERT INTO pending_op (account_key, thread_key, payload, state, not_before, attempts)
                 VALUES (?1, ?2, ?3, ?4, 0, 0)",
                params![account, thread, encode_change(&decode_change(&payload).inverse()), QUEUED],
            )?;
            Ok((Some(OpId(tx.last_insert_rowid())), cause))
        })
    }

    fn wake_due(&mut self, now: i64) -> Result<usize> {
        self.write(|tx, touched| {
            let mut stmt = tx.prepare_cached(
                "DELETE FROM snooze WHERE tombstone = 0 AND wake_ts <= ?1 RETURNING thread_key, wake_ts",
            )?;
            let rows = stmt.query_map([now], |r| Ok((ThreadKey(r.get(0)?), r.get::<_, i64>(1)?)))?;
            for row in rows {
                let (thread, wake_ts) = row?;
                tx.execute("INSERT INTO wake VALUES (?1, ?2, NULL)", params![thread.0, wake_ts])?;
                touched.insert(thread);
            }
            Ok((touched.len(), Cause::Sync))
        })
    }

    fn take_due(&mut self, account: AccountKey, now: i64) -> Result<Vec<DueOp>> {
        let tx = self.conn.transaction()?;
        let mut due = Vec::new();
        {
            // Per-thread FIFO: only the oldest live op of each thread may be sent.
            let mut stmt = tx.prepare(
                "SELECT p.op_id, t.gm_thread_id, p.payload, p.attempts FROM pending_op p
                 JOIN thread t ON t.thread_key = p.thread_key
                 WHERE p.account_key = ?1 AND p.state = ?2 AND p.not_before <= ?3
                   AND p.op_id = (SELECT MIN(op_id) FROM pending_op q
                                  WHERE q.thread_key = p.thread_key AND q.state < 2)
                 ORDER BY p.op_id",
            )?;
            let rows = stmt.query_map(params![account.0, QUEUED, now], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, u32>(3)?))
            })?;
            for row in rows {
                let (op_id, gm_thread_id, payload, attempts) = row?;
                let change = decode_change(&payload);
                due.push(DueOp { op_id: OpId(op_id), account, gm_thread_id, change, attempts });
            }
        }
        for op in &due {
            tx.execute("UPDATE pending_op SET state = ?2 WHERE op_id = ?1", params![op.op_id.0, IN_FLIGHT])?;
        }
        tx.commit()?;
        Ok(due)
    }

    fn complete(&mut self, op_id: OpId, outcome: OpOutcome, now: i64) -> Result<()> {
        let op: Option<(i64, String)> = self
            .conn
            .query_row("SELECT thread_key, payload FROM pending_op WHERE op_id = ?1", [op_id.0], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((thread, payload)) = op else {
            return Err(StoreError::UnknownOp(op_id));
        };
        self.write(|tx, touched| {
            touched.insert(ThreadKey(thread));
            match outcome {
                OpOutcome::Done => {
                    // Gmail applied the change to every message of the thread; record it as
                    // server state so the visible labels don't flip back before history arrives.
                    let change = decode_change(&payload);
                    for (msg_key, mut server) in server_labels_of_thread(tx, thread)? {
                        change.apply(&mut server);
                        tx.execute(
                            "UPDATE message SET labels_server = ?2 WHERE msg_key = ?1",
                            params![msg_key, encode_labels(&server)],
                        )?;
                    }
                    tx.execute(
                        "UPDATE pending_op SET state = ?2, not_before = ?3 WHERE op_id = ?1",
                        params![op_id.0, DONE, now],
                    )?;
                    tx.execute(
                        "DELETE FROM pending_op WHERE state = ?1 AND not_before < ?2",
                        params![DONE, now - UNDO_WINDOW_MS],
                    )?;
                }
                OpOutcome::Dropped => {
                    tx.execute(
                        "UPDATE wake SET archived_by = NULL WHERE thread_key = ?1 AND archived_by = ?2",
                        params![thread, op_id.0],
                    )?;
                    tx.execute("DELETE FROM pending_op WHERE op_id = ?1", [op_id.0])?;
                }
                OpOutcome::Retry { not_before } => {
                    tx.execute(
                        "UPDATE pending_op SET state = ?2, not_before = ?3, attempts = attempts + 1
                         WHERE op_id = ?1",
                        params![op_id.0, QUEUED, not_before],
                    )?;
                }
            }
            Ok(((), Cause::Sync))
        })
    }

    fn store_bodies(&mut self, account: AccountKey, bodies: &[BodyRow], now: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        for b in bodies {
            let Some(msg_key) = tx
                .query_row(
                    "SELECT msg_key FROM message WHERE account_key = ?1 AND gm_id = ?2",
                    params![account.0, b.gm_id],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?
            else {
                continue;
            };
            tx.execute(
                "INSERT OR REPLACE INTO body VALUES (?1, ?2, ?3, ?4)",
                params![msg_key, b.html_z, b.text_z, now],
            )?;
            calendar::store(&tx, msg_key, b)?;
            tx.execute("DELETE FROM attachment WHERE msg_key = ?1", [msg_key])?;
            for a in &b.attachments {
                tx.execute(
                    "INSERT OR REPLACE INTO attachment VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![msg_key, a.part_id, a.gm_att_id, a.name, a.mime, a.size, a.content_id],
                )?;
            }
            let names = b.attachments.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" ");
            let drive = b.index_text.contains("drive.google.com/") || b.index_text.contains("docs.google.com/");
            tx.execute(
                "UPDATE message SET filenames=?2,has_attachment=?3,has_drive=?4 WHERE msg_key=?1
                 AND (filenames<>?2 OR has_attachment<>?3 OR has_drive<>?4)",
                params![msg_key, names, !b.attachments.is_empty(), drive],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn set_setting(&mut self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT OR REPLACE INTO setting VALUES (?1, ?2)", params![key, value])?;
        Ok(())
    }

    fn mark_complete(&mut self, account: AccountKey) -> Result<()> {
        self.conn.execute("UPDATE view_count SET complete = 1 WHERE account_key = ?1", [account.0])?;
        Ok(())
    }
}

fn find_message(tx: &Transaction<'_>, account: AccountKey, gm_id: &str) -> Result<Option<(i64, ThreadKey, Labels)>> {
    Ok(tx
        .query_row(
            "SELECT msg_key, thread_key, labels_server FROM message WHERE account_key = ?1 AND gm_id = ?2",
            params![account.0, gm_id],
            |r| Ok((r.get(0)?, ThreadKey(r.get(1)?), decode_labels(&r.get::<_, String>(2)?))),
        )
        .optional()?)
}

fn upsert_message(tx: &Transaction<'_>, account: AccountKey, m: &MessageMeta) -> Result<ThreadKey> {
    tx.execute(
        "INSERT OR IGNORE INTO thread (account_key, gm_thread_id, msg_count, unread) VALUES (?1, ?2, 0, 0)",
        params![account.0, m.gm_thread_id],
    )?;
    let thread: i64 = tx.query_row(
        "SELECT thread_key FROM thread WHERE account_key = ?1 AND gm_thread_id = ?2",
        params![account.0, m.gm_thread_id],
        |r| r.get(0),
    )?;
    let labels = encode_labels(&m.labels);
    if let Some((msg_key, _, _)) = find_message(tx, account, &m.gm_id)? {
        tx.execute(
            "UPDATE message SET labels_server=?2,recipients=?3,cc=?4,mailing_list=?5,failed_sender_domain=?6,
             bcc=?7,list_id=?8,delivered_to=?9,rfc822_id=?10,size_estimate=?11 WHERE msg_key=?1",
            params![
                msg_key,
                labels,
                m.to,
                m.cc,
                m.mailing_list,
                m.failed_sender_domain,
                m.bcc,
                m.list_id,
                m.delivered_to,
                m.rfc822_id,
                m.size_estimate
            ],
        )?;
    } else {
        tx.execute(
            "INSERT INTO message (account_key, gm_id, thread_key, internal_ts, from_name, subject, snippet,
               labels_server, labels_visible, recipients, cc, mailing_list, failed_sender_domain,bcc,list_id,delivered_to,rfc822_id,size_estimate)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9, ?10, ?11, ?12,?13,?14,?15,?16,?17)",
            params![
                account.0,
                m.gm_id,
                thread,
                m.internal_ts,
                m.from,
                m.subject,
                m.snippet,
                labels,
                m.to,
                m.cc,
                m.mailing_list,
                m.failed_sender_domain,m.bcc,m.list_id,m.delivered_to,m.rfc822_id,m.size_estimate
            ],
        )?;
    }
    index::contacts(tx, account, m)?;
    Ok(ThreadKey(thread))
}

fn server_labels_of_thread(tx: &Transaction<'_>, thread: i64) -> Result<Vec<(i64, Labels)>> {
    let mut stmt = tx.prepare_cached("SELECT msg_key, labels_server FROM message WHERE thread_key = ?1")?;
    let rows = stmt.query_map([thread], |r| Ok((r.get(0)?, decode_labels(&r.get::<_, String>(1)?))))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Rebuilds one thread's visible labels, aggregates, and `thread_label` rows.
/// Returns its account with the count flags before and after, or `None` if the thread is unknown.
fn recompute_thread(tx: &Transaction<'_>, thread: ThreadKey) -> Result<Option<(AccountKey, Flags, Flags)>> {
    let Some((account, old_unread)) = tx
        .query_row("SELECT account_key, unread FROM thread WHERE thread_key = ?1", [thread.0], |r| {
            Ok((AccountKey(r.get(0)?), r.get::<_, bool>(1)?))
        })
        .optional()?
    else {
        return Ok(None);
    };
    let mut old = Flags { unread: old_unread, ..Flags::default() };
    {
        let mut stmt = tx.prepare_cached("SELECT label_id FROM thread_label WHERE thread_key = ?1")?;
        for label in stmt.query_map([thread.0], |r| r.get::<_, String>(0))? {
            match View::from_label_id(&label?) {
                Some(View::Inbox) => old.inbox = true,
                Some(View::Primary) => old.primary = true,
                Some(View::Snoozed) => old.snoozed = true,
                None => {}
            }
        }
    }

    let ops: Vec<LabelChange> = {
        let mut stmt =
            tx.prepare_cached("SELECT payload FROM pending_op WHERE thread_key = ?1 AND state < 2 ORDER BY op_id")?;
        stmt.query_map([thread.0], |r| r.get::<_, String>(0))?
            .map(|p| p.map(|p| decode_change(&p)))
            .collect::<rusqlite::Result<_>>()?
    };

    // Messages oldest first; visible labels are server labels with pending ops replayed in order.
    let msgs: Vec<(i64, i64, String, String, String, Labels, String)> = {
        let mut stmt = tx.prepare_cached(
            "SELECT msg_key, internal_ts, from_name, subject, snippet, labels_server, labels_visible
             FROM message WHERE thread_key = ?1 ORDER BY internal_ts",
        )?;
        stmt.query_map([thread.0], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                decode_labels(&r.get::<_, String>(5)?),
                r.get(6)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?
    };

    tx.execute("DELETE FROM thread_label WHERE thread_key = ?1", [thread.0])?;
    if msgs.is_empty() {
        tx.execute("DELETE FROM thread WHERE thread_key = ?1", [thread.0])?;
        tx.execute("DELETE FROM snooze WHERE thread_key = ?1", [thread.0])?;
        tx.execute("DELETE FROM wake WHERE thread_key = ?1", [thread.0])?;
        tx.execute("DELETE FROM pending_op WHERE thread_key = ?1", [thread.0])?;
        return Ok(Some((account, old, Flags::default())));
    }

    let mut label_ts: BTreeMap<String, i64> = BTreeMap::new();
    let mut participants: Vec<&str> = Vec::new();
    for (msg_key, ts, from, _, _, server, stored_visible) in &msgs {
        let mut visible = server.clone();
        for op in &ops {
            op.apply(&mut visible);
        }
        let encoded = encode_labels(&visible);
        if &encoded != stored_visible {
            tx.execute("UPDATE message SET labels_visible = ?2 WHERE msg_key = ?1", params![msg_key, encoded])?;
        }
        if !visible.contains("SPAM") && !visible.contains("TRASH") {
            label_ts.insert("~all".to_owned(), *ts);
        }
        for label in visible {
            let e = label_ts.entry(label).or_insert(*ts);
            *e = (*e).max(*ts);
        }
        if !participants.contains(&from.as_str()) {
            participants.push(from);
        }
    }

    let (_, latest, _, subject, snippet, _, _) = &msgs[msgs.len() - 1];
    let unread = label_ts.contains_key(UNREAD);
    apply_snooze(tx, thread, &mut label_ts)?;
    let woken = apply_wake(tx, thread, *latest, &mut label_ts)?;
    {
        let mut stmt = tx.prepare_cached("INSERT INTO thread_label VALUES (?1, ?2, ?3, ?4)")?;
        for (label, ts) in &label_ts {
            stmt.execute(params![account.0, label, ts, thread.0])?;
        }
    }

    tx.execute(
        "UPDATE thread SET subject = ?2, participants = ?3, snippet = ?4, msg_count = ?5, unread = ?6, woken = ?7
         WHERE thread_key = ?1",
        params![thread.0, subject, participants.join(", "), snippet, msgs.len(), unread, woken],
    )?;
    let new = Flags {
        inbox: label_ts.contains_key(INBOX),
        primary: label_ts.contains_key(View::Primary.label_id()),
        snoozed: label_ts.contains_key(View::Snoozed.label_id()),
        unread,
    };
    Ok(Some((account, old, new)))
}

/// A pending snooze swaps the Inbox rows for a `~snoozed` row at the wake time.
/// A thread archived elsewhere while snoozed cancels its snooze.
fn apply_snooze(tx: &Transaction<'_>, thread: ThreadKey, label_ts: &mut BTreeMap<String, i64>) -> Result<()> {
    let snooze: Option<i64> = tx
        .query_row("SELECT wake_ts FROM snooze WHERE thread_key = ?1 AND tombstone = 0", [thread.0], |r| r.get(0))
        .optional()?;
    if let Some(wake_ts) = snooze {
        if label_ts.contains_key(INBOX) {
            label_ts.remove(INBOX);
            label_ts.insert(View::Snoozed.label_id().to_owned(), wake_ts);
        } else {
            tx.execute("UPDATE snooze SET tombstone = 1 WHERE thread_key = ?1", [thread.0])?;
        }
    }
    Ok(())
}

/// Project Inbox tabs, promoting a woken thread only in Inbox and Primary.
fn apply_wake(
    tx: &Transaction<'_>,
    thread: ThreadKey,
    latest: i64,
    labels: &mut BTreeMap<String, i64>,
) -> Result<bool> {
    let inbox = labels.get(INBOX).copied();
    let wake: Option<(i64, Option<i64>)> = tx
        .query_row("SELECT wake_ts, archived_by FROM wake WHERE thread_key = ?1", [thread.0], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .optional()?;
    let mut woken = false;
    if let Some((ts, archived_by)) = wake {
        // A hidden wake survives only while its archive can be undone. A normal move
        // back to Inbox (rather than Undo) must not revive it.
        if latest > ts || inbox.is_none() != archived_by.is_some() {
            tx.execute("DELETE FROM wake WHERE thread_key = ?1", [thread.0])?;
        } else if inbox.is_some() {
            labels.insert(INBOX.to_owned(), ts);
            woken = true;
        }
    }
    if let Some(ts) = inbox {
        for (category, label) in CATEGORIES {
            if labels.contains_key(category) {
                labels.insert(label.to_owned(), ts);
            }
        }
        if labels.contains_key(crate::model::CATEGORY_PERSONAL) || !labels.keys().any(|l| l.starts_with("CATEGORY_")) {
            labels.insert(View::Primary.label_id().to_owned(), labels[INBOX]);
        }
    }
    Ok(woken)
}

/// Applies count deltas and returns the events to emit after commit.
fn apply_counts(tx: &Transaction<'_>, deltas: &CountDeltas, cause: Cause) -> Result<Vec<StoreEvent>> {
    if deltas.is_empty() {
        return Ok(Vec::new());
    }
    let totals_before = view_totals(tx)?;
    let mut counts = Vec::new();
    for (&(account, view), &(threads, unread)) in deltas {
        tx.execute(
            "UPDATE view_count SET threads = threads + ?3, unread = unread + ?4
             WHERE account_key = ?1 AND view = ?2",
            params![account.0, view.label_id(), threads, unread],
        )?;
        counts.push(read_count(tx, account, view)?);
    }
    let mut events = Vec::new();
    if let Cause::LocalOp { op_id, .. } = &cause {
        for c in &counts {
            let before = c.threads - deltas[&(c.account, c.view)].0;
            if c.view != View::Snoozed && c.complete && before > 0 && c.threads == 0 {
                events.push(StoreEvent::ViewEmptied { account: Some(c.account), view: c.view, op_id: *op_id });
            }
        }
        let totals_after = view_totals(tx)?;
        for view in [View::Inbox, View::Primary] {
            let (before, all_complete) = totals_before.get(&view).copied().unwrap_or((0, false));
            let (after, _) = totals_after.get(&view).copied().unwrap_or((0, false));
            if all_complete && before > 0 && after == 0 {
                events.push(StoreEvent::ViewEmptied { account: None, view, op_id: *op_id });
            }
        }
    }
    events.insert(0, StoreEvent::CountsChanged { counts, cause });
    Ok(events)
}

fn read_count(conn: &Connection, account: AccountKey, view: View) -> Result<ViewCount> {
    Ok(conn.query_row(
        "SELECT threads, unread, complete FROM view_count WHERE account_key = ?1 AND view = ?2",
        params![account.0, view.label_id()],
        |r| Ok(ViewCount { account, view, threads: r.get(0)?, unread: r.get(1)?, complete: r.get(2)? }),
    )?)
}

/// All-accounts thread totals per view, and whether every account's view is complete.
fn view_totals(conn: &Connection) -> Result<BTreeMap<View, (i64, bool)>> {
    let mut stmt = conn.prepare_cached("SELECT view, SUM(threads), MIN(complete) FROM view_count GROUP BY view")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, bool>(2)?)))?;
    let mut out = BTreeMap::new();
    for row in rows {
        let (view, threads, complete) = row?;
        if let Some(view) = View::from_label_id(&view) {
            out.insert(view, (threads, complete));
        }
    }
    Ok(out)
}

/// A read-only connection for the GUI thread or the search thread.
#[derive(Debug)]
pub struct Reader {
    conn: Connection,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Reader> {
        let conn =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        conn.execute_batch("PRAGMA cache_size = -1024;")?;
        index::register(&conn)?;
        Ok(Reader { conn })
    }

    pub fn accounts(&self) -> Result<Vec<(AccountKey, Option<String>)>> {
        let mut stmt = self.conn.prepare_cached("SELECT account_key, display_name FROM account ORDER BY added")?;
        let rows = stmt.query_map([], |r| Ok((AccountKey(r.get(0)?), r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn account_sub(&self, account: AccountKey) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT sub FROM account_identity WHERE account_key=?1 AND sub IS NOT NULL", [account.0], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn thread_account(&self, thread: ThreadKey) -> Result<AccountKey> {
        Ok(self.conn.query_row("SELECT account_key FROM thread WHERE thread_key=?1", [thread.0], |r| {
            Ok(AccountKey(r.get(0)?))
        })?)
    }

    /// Snapshot the current folder for Select All without materializing its message previews.
    pub fn folder_threads(&self, account: AccountKey, label: &str) -> Result<Vec<ThreadKey>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT thread_key FROM thread_label WHERE account_key=?1 AND label_id=?2
             ORDER BY sort_ts DESC, thread_key DESC",
        )?;
        let rows = stmt.query_map(params![account.0, label], |r| Ok(ThreadKey(r.get(0)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A scrollbar jump needs an index position, not every thread before it.
    pub fn page_at(&self, accounts: &[AccountKey], label: &str, offset: u32, limit: usize) -> Result<Vec<ThreadRow>> {
        if accounts.is_empty() {
            return Ok(Vec::new());
        }
        let after = if offset == 0 {
            None
        } else {
            let keys = accounts.iter().map(|a| a.0.to_string()).collect::<Vec<_>>().join(",");
            let cursor = self
                .conn
                .query_row(
                    &format!(
                        "SELECT sort_ts, thread_key FROM thread_label WHERE account_key IN ({keys}) AND label_id=?1
                 ORDER BY sort_ts DESC, thread_key DESC LIMIT 1 OFFSET ?2"
                    ),
                    params![label, offset - 1],
                    |r| Ok(PageCursor { sort_ts: r.get(0)?, thread: ThreadKey(r.get(1)?) }),
                )
                .optional()?;
            if cursor.is_none() {
                return Ok(Vec::new());
            }
            cursor
        };
        self.unified_page(accounts, label, after, limit)
    }

    /// Cached thread and unread totals, including ordinary Gmail labels.
    pub fn label_counts(&self, account: AccountKey) -> Result<BTreeMap<String, (i64, i64)>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT label_id, count(*), sum(unread) FROM thread_label JOIN thread USING(thread_key)
             WHERE thread_label.account_key=?1 GROUP BY label_id",
        )?;
        let rows = stmt.query_map([account.0], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn thread_labels(&self, account: AccountKey, thread: ThreadKey) -> Result<Labels> {
        let mut stmt =
            self.conn.prepare_cached("SELECT label_id FROM thread_label WHERE account_key=?1 AND thread_key=?2")?;
        let rows = stmt.query_map([account.0, thread.0], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Chronological headers for the reading pane. Bodies are loaded independently.
    pub fn conversation(&self, account: AccountKey, thread: ThreadKey) -> Result<Vec<MessageMeta>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT gm_id, gm_thread_id, internal_ts, from_name, m.subject, m.snippet, labels_visible, recipients, cc, mailing_list, failed_sender_domain,bcc,list_id,delivered_to,rfc822_id,size_estimate
             FROM message m JOIN thread USING(thread_key) WHERE m.account_key=?1 AND thread_key=?2
             ORDER BY internal_ts, msg_key",
        )?;
        let rows = stmt.query_map([account.0, thread.0], |r| {
            Ok(MessageMeta {
                gm_id: r.get(0)?,
                gm_thread_id: r.get(1)?,
                internal_ts: r.get(2)?,
                from: r.get(3)?,
                subject: r.get(4)?,
                snippet: r.get(5)?,
                labels: decode_labels(&r.get::<_, String>(6)?),
                to: r.get(7)?,
                cc: r.get(8)?,
                mailing_list: r.get(9)?,
                failed_sender_domain: r.get(10)?,
                bcc: r.get(11)?,
                list_id: r.get(12)?,
                delivered_to: r.get(13)?,
                rfc822_id: r.get(14)?,
                size_estimate: r.get::<_, Option<i64>>(15)?.unwrap_or_default(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// One keyset page of a view or label, newest first, starting after `after`.
    pub fn page(
        &self,
        account: AccountKey,
        label_id: &str,
        after: Option<PageCursor>,
        limit: usize,
    ) -> Result<Vec<ThreadRow>> {
        self.unified_page(&[account], label_id, after, limit)
    }

    /// The same page merged over accounts; each branch reads its own index range.
    pub fn unified_page(
        &self,
        accounts: &[AccountKey],
        label_id: &str,
        after: Option<PageCursor>,
        limit: usize,
    ) -> Result<Vec<ThreadRow>> {
        let keys = (0..accounts.len())
            .map(|i| {
                format!(
                    "SELECT * FROM (SELECT sort_ts, thread_key FROM thread_label
                     WHERE account_key = ?{} AND label_id = ?1 AND (sort_ts, thread_key) < (?2, ?3)
                     ORDER BY sort_ts DESC, thread_key DESC LIMIT ?4)",
                    i + 5
                )
            })
            .collect::<Vec<_>>()
            .join(" UNION ALL ");
        let sql = format!(
            "SELECT k.sort_ts, t.thread_key, t.subject, t.participants, t.snippet, t.msg_count, t.unread, t.woken
             FROM ({keys} ORDER BY sort_ts DESC, thread_key DESC LIMIT ?4) k
             JOIN thread t ON t.thread_key = k.thread_key ORDER BY k.sort_ts DESC, k.thread_key DESC"
        );
        let cursor = after.unwrap_or(PageCursor { sort_ts: i64::MAX, thread: ThreadKey(i64::MAX) });
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let mut values: Vec<rusqlite::types::Value> = vec![
            label_id.to_owned().into(),
            cursor.sort_ts.into(),
            cursor.thread.0.into(),
            i64::try_from(limit).unwrap_or(i64::MAX).into(),
        ];
        values.extend(accounts.iter().map(|a| a.0.into()));
        let rows = stmt.query_map(rusqlite::params_from_iter(values), |r| {
            Ok(ThreadRow {
                time: r.get(0)?,
                thread: ThreadKey(r.get(1)?),
                subject: r.get(2)?,
                participants: r.get(3)?,
                snippet: r.get(4)?,
                msg_count: r.get(5)?,
                unread: r.get(6)?,
                woken: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn count(&self, account: AccountKey, view: View) -> Result<ViewCount> {
        read_count(&self.conn, account, view)
    }

    pub fn history_cursor(&self, account: AccountKey) -> Result<Option<HistoryId>> {
        let id: Option<i64> = self
            .conn
            .query_row("SELECT history_id FROM history_cursor WHERE account_key = ?1", [account.0], |r| r.get(0))
            .optional()?;
        Ok(id.map(history_from_sql))
    }

    pub fn thread_key(&self, account: AccountKey, gm_thread_id: &str) -> Result<Option<ThreadKey>> {
        Ok(self
            .conn
            .query_row(
                "SELECT thread_key FROM thread WHERE account_key = ?1 AND gm_thread_id = ?2",
                params![account.0, gm_thread_id],
                |r| Ok(ThreadKey(r.get(0)?)),
            )
            .optional()?)
    }

    /// Server and visible labels of one message.
    pub fn message_labels(&self, account: AccountKey, gm_id: &str) -> Result<Option<(Labels, Labels)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT labels_server, labels_visible FROM message WHERE account_key = ?1 AND gm_id = ?2",
                params![account.0, gm_id],
                |r| Ok((decode_labels(&r.get::<_, String>(0)?), decode_labels(&r.get::<_, String>(1)?))),
            )
            .optional()?)
    }

    pub fn pending_ops(&self, account: AccountKey) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM pending_op WHERE account_key = ?1 AND state < 2",
            [account.0],
            |r| r.get(0),
        )?)
    }

    /// Every cached message of an account with its server labels, for a resync.
    pub fn server_labels(&self, account: AccountKey) -> Result<Vec<(String, Labels)>> {
        let mut stmt = self.conn.prepare("SELECT gm_id, labels_server FROM message WHERE account_key = ?1")?;
        let rows = stmt.query_map([account.0], |r| Ok((r.get(0)?, decode_labels(&r.get::<_, String>(1)?))))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn has_message(&self, account: AccountKey, gm_id: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM message WHERE account_key = ?1 AND gm_id = ?2", params![account.0, gm_id], |_| {
                Ok(())
            })
            .optional()?
            .is_some())
    }

    /// Newest messages visible in `label` whose body isn't stored yet, for prefetch.
    pub fn missing_bodies(&self, account: AccountKey, label: &str, limit: usize) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT m.gm_id FROM thread_label tl JOIN message m ON m.thread_key = tl.thread_key
             LEFT JOIN body b ON b.msg_key = m.msg_key
             WHERE tl.account_key = ?1 AND tl.label_id = ?2 AND b.msg_key IS NULL
             ORDER BY tl.sort_ts DESC, m.internal_ts DESC LIMIT ?3",
        )?;
        let rows = stmt.query_map(params![account.0, label, i64::try_from(limit).unwrap_or(i64::MAX)], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// MIME parts for one cached message, including inline images.
    pub fn attachments(&self, account: AccountKey, gm_id: &str) -> Result<Vec<crate::model::AttachmentMeta>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT part_id, gm_att_id, name, mime, size, content_id FROM attachment JOIN message USING(msg_key)
             WHERE account_key = ?1 AND gm_id = ?2 ORDER BY part_id",
        )?;
        let rows = stmt.query_map(params![account.0, gm_id], |r| {
            Ok(crate::model::AttachmentMeta {
                part_id: r.get(0)?,
                gm_att_id: r.get(1)?,
                name: r.get(2)?,
                mime: r.get(3)?,
                size: r.get(4)?,
                content_id: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// A stored body: sanitized HTML if the message had any, and its plain text.
    pub fn body(&self, account: AccountKey, gm_id: &str) -> Result<Option<(Option<String>, String)>> {
        let row: Option<(Option<Vec<u8>>, Vec<u8>)> = self
            .conn
            .query_row(
                "SELECT b.html, b.text FROM body b JOIN message m ON m.msg_key = b.msg_key
                 WHERE m.account_key = ?1 AND m.gm_id = ?2",
                params![account.0, gm_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let unzip = |z: &[u8]| zstd::decode_all(z).map(|b| String::from_utf8_lossy(&b).into_owned());
        Ok(match row {
            Some((html, text)) => Some((
                html.map(|h| unzip(&h)).transpose().map_err(StoreError::Corrupt)?,
                unzip(&text).map_err(StoreError::Corrupt)?,
            )),
            None => None,
        })
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM setting WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    /// The display name `address` last sent mail with, from its cached From headers.
    pub fn sender_name(&self, address: &str) -> Result<Option<String>> {
        let from: Option<String> = self
            .conn
            .query_row(
                "SELECT from_name FROM message WHERE instr(lower(from_name), '<' || lower(?1) || '>') > 0
                 ORDER BY internal_ts DESC LIMIT 1",
                [address],
                |r| r.get(0),
            )
            .optional()?;
        Ok(from.and_then(|f| {
            let name = f.split_once('<')?.0.trim().trim_matches('"').trim();
            (!name.is_empty()).then(|| name.to_owned())
        }))
    }

    /// Inbox conversations with a message from `address`, other than `except`, for
    /// Unsubscribe's offer to archive them.
    pub fn inbox_threads_from(&self, account: AccountKey, address: &str, except: ThreadKey) -> Result<i64> {
        Ok(self.conn.query_row(
            "SELECT COUNT(DISTINCT m.thread_key) FROM message m
             JOIN thread_label l ON l.thread_key = m.thread_key AND l.label_id = 'INBOX'
             WHERE m.account_key = ?1 AND m.thread_key != ?3
               AND instr(lower(m.from_name), '<' || lower(?2) || '>') > 0",
            params![account.0, address, except.0],
            |r| r.get(0),
        )?)
    }

    /// Thread rows for messages, newest first, such as server search results.
    pub fn rows_for_messages(&self, account: AccountKey, gm_ids: &[String]) -> Result<Vec<ThreadRow>> {
        if gm_ids.is_empty() {
            return Ok(Vec::new());
        }
        let sql = format!(
            "SELECT MAX(m.internal_ts), t.thread_key, t.subject, t.participants, t.snippet, t.msg_count, t.unread,
                    t.woken
             FROM message m JOIN thread t ON t.thread_key = m.thread_key
             WHERE m.account_key = ?1 AND m.gm_id IN ({}) GROUP BY t.thread_key ORDER BY 1 DESC, 2 DESC",
            (0..gm_ids.len()).map(|i| format!("?{}", i + 2)).collect::<Vec<_>>().join(", ")
        );
        let mut values: Vec<rusqlite::types::Value> = vec![account.0.into()];
        values.extend(gm_ids.iter().map(|g| g.clone().into()));
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(values), |r| {
            Ok(ThreadRow {
                time: r.get(0)?,
                thread: ThreadKey(r.get(1)?),
                subject: r.get(2)?,
                participants: r.get(3)?,
                snippet: r.get(4)?,
                msg_count: r.get(5)?,
                unread: r.get(6)?,
                woken: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The query plan of the first page query, to check it stays on the covering index.
    pub fn page_plan(&self) -> Result<String> {
        let mut stmt = self.conn.prepare(
            "EXPLAIN QUERY PLAN SELECT sort_ts, thread_key FROM thread_label
             WHERE account_key = 1 AND label_id = 'INBOX' AND (sort_ts, thread_key) < (1, 1)
             ORDER BY sort_ts DESC, thread_key DESC LIMIT 500",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(3))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?.join("; "))
    }
}

// Gmail history ids are u64 but SQLite integers are i64; ids stay far below 2^63 in practice,
// and the bit cast keeps any value round-tripping exactly.
fn history_to_sql(id: HistoryId) -> i64 {
    i64::from_ne_bytes(id.0.to_ne_bytes())
}

fn history_from_sql(v: i64) -> HistoryId {
    HistoryId(u64::from_ne_bytes(v.to_ne_bytes()))
}

fn encode_labels(labels: &Labels) -> String {
    labels.iter().map(String::as_str).collect::<Vec<_>>().join(" ")
}

fn decode_labels(s: &str) -> Labels {
    s.split_whitespace().map(str::to_owned).collect()
}

/// A label change as `+ADDED -REMOVED`; Gmail label ids contain no spaces.
fn encode_change(c: &LabelChange) -> String {
    let add = c.add.iter().map(|l| format!("+{l}"));
    let remove = c.remove.iter().map(|l| format!("-{l}"));
    add.chain(remove).collect::<Vec<_>>().join(" ")
}

fn decode_change(s: &str) -> LabelChange {
    let mut c = LabelChange::default();
    for word in s.split_whitespace() {
        if let Some(l) = word.strip_prefix('+') {
            c.add.insert(l.to_owned());
        } else if let Some(l) = word.strip_prefix('-') {
            c.remove.insert(l.to_owned());
        }
    }
    c
}
