#![allow(clippy::unwrap_used, reason = "test helpers fail the test on any error")]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use engine::model::{
    AccountKey, DueOp, HistoryChange, HistoryId, INBOX, Intent, Labels, MessageMeta, OpId, OpOutcome, StoreEvent,
    SyncBatch, ThreadKey, View,
};
use engine::store::{Reader, Store, StoreError};
use engine::sync::{ApiError, Request, SyncError, incremental};
use serde_json::{Value, json};

const A: AccountKey = AccountKey(1);

struct Db {
    dir: PathBuf,
    store: Option<Store>,
    events: Receiver<StoreEvent>,
    reader: Reader,
}

impl Db {
    fn new(name: &str) -> Db {
        let dir = std::env::temp_dir().join(format!("layang-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("mail.db");
        let (store, events) = Store::open(&path, || {}).unwrap();
        store.add_account(A).unwrap();
        let reader = Reader::open(&path).unwrap();
        Db { dir, store: Some(store), events, reader }
    }

    fn store(&self) -> &Store {
        self.store.as_ref().unwrap()
    }

    fn drain(&self) -> Vec<StoreEvent> {
        self.events.try_iter().collect()
    }

    fn inbox(&self) -> Vec<(String, i64)> {
        self.view(A, INBOX)
    }

    /// (subject, time) of a label's rows, newest first.
    fn view(&self, account: AccountKey, label: &str) -> Vec<(String, i64)> {
        self.reader.page(account, label, None, 100).unwrap().into_iter().map(|r| (r.subject, r.time)).collect()
    }

    fn thread(&self, gm_thread_id: &str) -> ThreadKey {
        self.reader.thread_key(A, gm_thread_id).unwrap().unwrap()
    }
}

impl Drop for Db {
    fn drop(&mut self) {
        self.store = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn labels(ls: &[&str]) -> Labels {
    ls.iter().map(|s| (*s).to_owned()).collect()
}

fn meta(id: &str, thread: &str, ts: i64, ls: &[&str]) -> MessageMeta {
    MessageMeta {
        gm_id: id.into(),
        gm_thread_id: thread.into(),
        internal_ts: ts,
        from: "Ann <ann@example.com>".into(),
        subject: thread.into(),
        snippet: String::new(),
        labels: labels(ls),
    }
}

/// A Gmail mock serving `history.list` two records a page and `messages.get` metadata.
struct MockGmail {
    oldest_valid: u64,
    mailbox_history_id: u64,
    records: Vec<Value>,
    messages: BTreeMap<String, Value>,
    calls: Vec<Request>,
    fail_on_call: Option<usize>,
}

impl MockGmail {
    fn handle(&mut self, req: &Request) -> Result<String, ApiError> {
        self.calls.push(req.clone());
        if self.fail_on_call == Some(self.calls.len()) {
            return Err(ApiError::Transient);
        }
        match req {
            Request::HistoryList { start, page_token } => {
                if start.0 < self.oldest_valid {
                    return Err(ApiError::NotFound);
                }
                let after: Vec<&Value> = self
                    .records
                    .iter()
                    .filter(|r| r["id"].as_str().unwrap().parse::<u64>().unwrap() > start.0)
                    .collect();
                let from: usize = page_token.as_deref().map_or(0, |t| t.parse().unwrap());
                let page: Vec<&Value> = after.iter().skip(from).take(2).copied().collect();
                let mut body = json!({ "history": page, "historyId": self.mailbox_history_id.to_string() });
                if from + 2 < after.len() {
                    body["nextPageToken"] = json!((from + 2).to_string());
                }
                Ok(body.to_string())
            }
            Request::MessageGet { id } => self.messages.get(id).map(Value::to_string).ok_or(ApiError::NotFound),
            Request::Profile => Ok(json!({ "historyId": self.mailbox_history_id.to_string() }).to_string()),
            // Inbox threads are the threads of the stored messages that carry INBOX, newest first.
            Request::ThreadsList { label, max } => {
                let mut ids: Vec<(&str, &str)> = self
                    .messages
                    .values()
                    .filter(|m| m["labelIds"].as_array().unwrap().iter().any(|l| l == label.as_str()))
                    .map(|m| (m["internalDate"].as_str().unwrap(), m["threadId"].as_str().unwrap()))
                    .collect();
                ids.sort_unstable_by(|a, b| b.cmp(a));
                ids.dedup_by_key(|x| x.1);
                let threads: Vec<Value> = ids.iter().take(*max as usize).map(|(_, t)| json!({ "id": t })).collect();
                Ok(json!({ "threads": threads }).to_string())
            }
            Request::ThreadGet { id } => {
                let messages: Vec<&Value> = self.messages.values().filter(|m| m["threadId"] == id.as_str()).collect();
                Ok(json!({ "messages": messages }).to_string())
            }
        }
    }
}

fn gmail_message(id: &str, thread: &str, ts: i64, ls: &[&str]) -> (String, Value) {
    let value = json!({
        "id": id, "threadId": thread, "labelIds": ls, "snippet": "hi", "internalDate": ts.to_string(),
        "payload": { "headers": [ { "name": "From", "value": "Ann <ann@example.com>" }, { "name": "Subject", "value": thread } ] }
    });
    (id.to_owned(), value)
}

fn mailbox(fail_on_call: Option<usize>) -> MockGmail {
    let added = |h: u64, id: &str| json!({ "id": h.to_string(), "messagesAdded": [ { "message": { "id": id, "threadId": "x" } } ] });
    MockGmail {
        oldest_valid: 100,
        mailbox_history_id: 110,
        records: vec![
            added(101, "m1"),
            added(102, "m2"),
            added(103, "m3"),
            json!({ "id": "104", "labelsRemoved": [ { "message": { "id": "m3", "threadId": "t2" }, "labelIds": ["INBOX"] } ] }),
            added(105, "m4"),
            json!({ "id": "106", "messagesDeleted": [ { "message": { "id": "m4", "threadId": "t3" } } ] }),
        ],
        // m4 is gone by the time we fetch it.
        messages: [
            gmail_message("m1", "t1", 1_000, &["INBOX", "UNREAD"]),
            gmail_message("m2", "t1", 2_000, &["SENT"]),
            gmail_message("m3", "t2", 1_500, &["INBOX"]),
        ]
        .into_iter()
        .collect(),
        calls: Vec::new(),
        fail_on_call,
    }
}

fn run(db: &Db, gmail: &mut MockGmail, cursor: u64) -> Result<(HistoryId, u32), SyncError> {
    incremental(A, HistoryId(cursor), &mut |r| gmail.handle(r), &mut |b| db.store().apply_sync(b))
}

#[test]
fn history_replay_builds_threads_and_an_interrupted_run_resumes_from_the_saved_cursor() {
    let db = Db::new("replay");
    // Page 3 fails: pages 1 and 2 (records 101–104) are committed with cursor 104.
    let mut gmail = mailbox(Some(7));
    assert!(matches!(run(&db, &mut gmail, 100), Err(SyncError::Api(ApiError::Transient))));
    assert_eq!(db.reader.history_cursor(A).unwrap(), Some(HistoryId(104)));

    let mut gmail = mailbox(None);
    let (cursor, units) = run(&db, &mut gmail, 104).unwrap();
    assert_eq!(cursor, HistoryId(110));
    assert_eq!(db.reader.history_cursor(A).unwrap(), Some(HistoryId(110)));
    // One history page (2 units) and one messages.get for m4, which 404s (20 units).
    assert_eq!(units, 22);

    // t1's Inbox time is its newest message *with INBOX* (m1), not the newer sent reply.
    let rows = db.reader.page(A, INBOX, None, 10).unwrap();
    assert_eq!(rows.len(), 1, "t2 was archived by record 104, t3's only message was deleted");
    assert_eq!((rows[0].subject.as_str(), rows[0].time, rows[0].msg_count, rows[0].unread), ("t1", 1_000, 2, true));
    assert_eq!(db.view(A, "SENT"), vec![("t1".to_owned(), 2_000)]);
    let inbox = db.reader.count(A, View::Inbox).unwrap();
    assert_eq!((inbox.threads, inbox.unread), (1, 1));
    // No category labels at all, so Primary is the whole Inbox.
    assert_eq!(db.reader.count(A, View::Primary).unwrap().threads, 1);
}

#[test]
fn an_expired_cursor_reports_resync_instead_of_wiping_anything() {
    let db = Db::new("expired");
    let mut gmail = mailbox(None);
    run(&db, &mut gmail, 100).unwrap();
    assert!(matches!(run(&db, &mut gmail, 50), Err(SyncError::CursorExpired)));
    assert_eq!(db.inbox().len(), 1);
    assert_eq!(gmail.calls.last().map(Request::cost), Some(2));
}

#[test]
fn bootstrap_takes_its_cursor_from_get_profile_before_listing_and_replay_continues_from_there() {
    let db = Db::new("bootstrap");
    let mut gmail = mailbox(None);
    // The mailbox is at history 103 when bootstrap starts: m1–m3 exist, 104–106 come later.
    gmail.mailbox_history_id = 103;
    gmail.records.retain(|r| r["id"].as_str().unwrap().parse::<u64>().unwrap() <= 103);
    let (cursor, units) =
        engine::sync::bootstrap(A, 50, &mut |r| gmail.handle(r), &mut |b| db.store().apply_sync(b)).unwrap();
    assert_eq!(cursor, HistoryId(103));
    assert_eq!(gmail.calls[0], Request::Profile, "the cursor must predate the listing");
    // getProfile 1 + threads.list 10 + two threads.get at 40.
    assert_eq!(units, 91);
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["t2", "t1"]);
    assert_eq!(db.reader.history_cursor(A).unwrap(), Some(HistoryId(103)));

    // Later the mailbox moves on; incremental sync applies only records after 103.
    let mut gmail = mailbox(None);
    run(&db, &mut gmail, 103).unwrap();
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["t1"], "record 104 archived t2");
    assert!(gmail.calls.iter().all(|c| !matches!(c, Request::MessageGet { id } if id != "m4")));
}

fn seed_two_inbox_threads(db: &Db) {
    let changes = vec![
        HistoryChange::Added(meta("a1", "A", 1_000, &["INBOX"])),
        HistoryChange::Added(meta("b1", "B", 2_000, &["INBOX", "UNREAD"])),
    ];
    db.store().apply_sync(SyncBatch { account: A, changes, cursor: HistoryId(1) }).unwrap();
    db.store().mark_complete(A).unwrap();
    db.drain();
}

fn emptied(events: &[StoreEvent]) -> Vec<(Option<AccountKey>, View)> {
    events
        .iter()
        .filter_map(|e| match e {
            StoreEvent::ViewEmptied { account, view, .. } => Some((*account, *view)),
            StoreEvent::CountsChanged { .. } => None,
        })
        .collect()
}

#[test]
fn journal_is_optimistic_replays_over_server_changes_and_undoes_queued_and_sent_ops() {
    let db = Db::new("journal");
    let s = db.store();
    seed_two_inbox_threads(&db);
    let (a, b) = (db.thread("A"), db.thread("B"));

    let op1 = s.intent(A, b, Intent::Archive, 0).unwrap().unwrap();
    assert_eq!(db.inbox(), vec![("A".to_owned(), 1_000)]);
    assert_eq!(emptied(&db.drain()), Vec::<(Option<AccountKey>, View)>::new());

    // A late server echo re-adds INBOX and stars the message: the star shows, the archive holds.
    let changes = vec![HistoryChange::LabelsAdded { gm_id: "b1".into(), labels: labels(&["INBOX", "STARRED"]) }];
    s.apply_sync(SyncBatch { account: A, changes, cursor: HistoryId(2) }).unwrap();
    let (server, visible) = db.reader.message_labels(A, "b1").unwrap().unwrap();
    assert!(server.contains(INBOX) && !visible.contains(INBOX) && visible.contains("STARRED"));

    // Undo of a queued op deletes it; nothing reaches Gmail.
    assert_eq!(s.undo(op1).unwrap(), None);
    assert_eq!(db.reader.pending_ops(A).unwrap(), 0);
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["B", "A"]);

    let op2 = s.intent(A, a, Intent::Archive, 0).unwrap().unwrap();
    db.drain();
    let op3 = s.intent(A, b, Intent::Archive, 0).unwrap().unwrap();
    let mut gone = emptied(&db.drain());
    gone.sort();
    assert_eq!(gone, [(None, View::Inbox), (None, View::Primary), (Some(A), View::Inbox), (Some(A), View::Primary)]);
    // A stale undo toast for op1 must not undo a newer op that reused its id.
    assert!(matches!(s.undo(op1), Err(StoreError::UnknownOp(_))));

    // Ops wait 250 ms to coalesce, then go out one per thread.
    assert_eq!(s.take_due(A, 100).unwrap(), Vec::<DueOp>::new());
    let due: Vec<OpId> = s.take_due(A, 300).unwrap().into_iter().map(|d| d.op_id).collect();
    assert_eq!(due, [op2, op3]);

    // Undo after sending queues the inverse; B is back at once, and no celebration fires.
    let op4 = s.undo(op3).unwrap().unwrap();
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["B"]);
    assert_eq!(emptied(&db.drain()), Vec::<(Option<AccountKey>, View)>::new());
    assert_eq!(s.take_due(A, 300).unwrap(), Vec::<DueOp>::new(), "the inverse waits for op3 on the same thread");

    s.complete(op3, OpOutcome::Done).unwrap();
    assert_eq!(db.inbox().len(), 1, "op3's ack must not flip B out while op4 is pending");
    assert_eq!(s.take_due(A, 300).unwrap().into_iter().map(|d| d.op_id).collect::<Vec<_>>(), [op4]);
    s.complete(op4, OpOutcome::Done).unwrap();
    let (server, _) = db.reader.message_labels(A, "b1").unwrap().unwrap();
    assert!(server.contains(INBOX));

    // A transient failure retries later; a permanent one drops the op and shows server state.
    s.complete(op2, OpOutcome::Retry { not_before: 1_000 }).unwrap();
    assert_eq!(s.take_due(A, 500).unwrap(), Vec::<DueOp>::new());
    assert_eq!(s.take_due(A, 1_000).unwrap().len(), 1);
    s.complete(op2, OpOutcome::Dropped).unwrap();
    assert_eq!(db.reader.pending_ops(A).unwrap(), 0);
    let inbox = db.reader.count(A, View::Inbox).unwrap();
    assert_eq!((inbox.threads, inbox.unread), (2, 1));
}

#[test]
fn snooze_moves_the_thread_to_snoozed_and_an_archive_elsewhere_cancels_it() {
    let db = Db::new("snooze");
    seed_two_inbox_threads(&db);
    let a = db.thread("A");
    assert_eq!(db.store().intent(A, a, Intent::Snooze { wake_ts: 9_000 }, 0).unwrap(), None);
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["B"]);
    assert_eq!(db.view(A, "~snoozed"), vec![("A".to_owned(), 9_000)]);
    assert_eq!(db.reader.count(A, View::Snoozed).unwrap().threads, 1);

    let changes = vec![HistoryChange::LabelsRemoved { gm_id: "a1".into(), labels: labels(&["INBOX"]) }];
    db.store().apply_sync(SyncBatch { account: A, changes, cursor: HistoryId(2) }).unwrap();
    assert_eq!(db.view(A, "~snoozed"), Vec::<(String, i64)>::new());
    assert_eq!(db.reader.count(A, View::Snoozed).unwrap().threads, 0);
    assert_eq!(emptied(&db.drain()), Vec::<(Option<AccountKey>, View)>::new(), "sync never celebrates");
}

#[test]
fn unified_pages_merge_accounts_in_order_and_continue_from_the_cursor_without_gaps() {
    let db = Db::new("unified");
    let b = AccountKey(2);
    db.store().add_account(b).unwrap();
    // Interleaved times, with a tie at 3_000 across accounts.
    for (account, times) in [(A, [1_000, 3_000, 5_000]), (b, [2_000, 3_000, 4_000])] {
        let changes = times
            .iter()
            .map(|&t| {
                HistoryChange::Added(meta(&format!("{}-{t}", account.0), &format!("{}-{t}", account.0), t, &["INBOX"]))
            })
            .collect();
        db.store().apply_sync(SyncBatch { account, changes, cursor: HistoryId(1) }).unwrap();
    }
    let first = db.reader.unified_page(&[A, b], INBOX, None, 4).unwrap();
    let rest = db.reader.unified_page(&[A, b], INBOX, first.last().map(engine::model::ThreadRow::cursor), 4).unwrap();
    let all: Vec<String> = first.iter().chain(&rest).map(|r| r.subject.clone()).collect();
    // Within the tie, the higher thread key (inserted later, account 2) comes first.
    assert_eq!(all, ["1-5000", "2-4000", "2-3000", "1-3000", "2-2000", "1-1000"]);
    assert!(db.reader.page_plan().unwrap().contains("USING PRIMARY KEY"), "{}", db.reader.page_plan().unwrap());
}
