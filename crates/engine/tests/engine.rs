#![allow(clippy::unwrap_used, reason = "test helpers fail the test on any error")]

// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use engine::model::{
    AccountKey, DueOp, HistoryChange, HistoryId, INBOX, Intent, LabelChange, Labels, MessageMeta, OpId, OpOutcome,
    StoreEvent, SyncBatch, ThreadKey, View,
};
use engine::store::{DraftTransfer, DraftWrite, FilterWrite, Reader, Store, StoreError};
use engine::sync::{ApiError, Filter, Request, SyncError, incremental};
use serde_json::{Value, json};

const A: AccountKey = AccountKey(1);

#[test]
fn compose_keeps_the_final_edit_and_never_replays_an_unconfirmed_send() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use engine::store::compose::Draft;
    let mut db = Db::new("compose");
    let draft = |subject: &str, mode, due| {
        let data = json!({"from":{"email":"author@example.invalid"},"to":[{"email":"reader@example.invalid"}],
            "cc":[],"bcc":[],"subject":subject,"body":"plain","bodyHtml":"<b>rich</b>",
            "attachments":[],"inReplyTo":"","references":""});
        Draft::prepare(A, "window".into(), mode, due, &data.to_string())
    };
    assert!(draft("hello\r\nBcc: injected", "send", 0).is_err());
    let store = db.store();
    store.queue_compose(draft("first", "save", 0).unwrap()).unwrap();
    assert!(
        store
            .dispatch_compose(A, 0, |req| {
                assert_eq!(req.path(), "drafts?fields=id");
                store.queue_compose(draft("second", "save", 0).unwrap()).unwrap();
                Ok(json!({"id":"d1","message":{"id":"m1"}}).to_string())
            })
            .unwrap()
    );
    assert!(
        store
            .dispatch_compose(A, 1, |req| {
                assert_eq!(req.path(), "drafts/d1?fields=id");
                Ok(json!({"id":"d1"}).to_string())
            })
            .unwrap()
    );
    assert!(!store.dispatch_compose(A, 6000, |_| Err(ApiError::Auth)).unwrap());
    store.queue_compose(draft("final", "schedule", 10000).unwrap()).unwrap();
    assert!(!store.dispatch_compose(A, 9999, |_| Err(ApiError::Auth)).unwrap());
    assert!(!store.dispatch_compose(AccountKey(2), 10000, |_| Err(ApiError::Auth)).unwrap());
    let mut sent = 0;
    assert!(
        store
            .dispatch_compose(A, 10000, |req| {
                assert_eq!(req.path(), "drafts/send?fields=id,threadId");
                let body: Value = serde_json::from_str(&req.body().unwrap()).unwrap();
                assert_eq!(body["id"], "d1");
                let raw = String::from_utf8(URL_SAFE_NO_PAD.decode(body["message"]["raw"].as_str().unwrap()).unwrap())
                    .unwrap();
                assert!(
                    raw.contains("Subject: final")
                        && raw.contains("reader@example.invalid")
                        && raw.contains("multipart/alternative")
                );
                sent += 1;
                Err(ApiError::Transient)
            })
            .is_err()
    );
    db.store = None;
    let (reopened, _) = Store::open(&db.dir.join("mail.db"), || {}).unwrap();
    assert!(
        !reopened
            .dispatch_compose(A, 20000, |_| {
                sent += 1;
                Ok("{}".into())
            })
            .unwrap()
    );
    assert_eq!(sent, 1);
}

#[test]
fn forwarding_requires_an_accepted_destination_before_posting() {
    let mut created = Vec::new();
    let mut gmail = |request: &Request| match request {
        Request::ForwardingAddresses => Ok(json!({"forwardingAddresses":[
            {"forwardingEmail":"pending@example.invalid","verificationStatus":"pending"},
            {"forwardingEmail":"ready@example.invalid","verificationStatus":"accepted"}
        ]})
        .to_string()),
        Request::FilterCreate { .. } => {
            assert_eq!(request.path(), "settings/filters?fields=id");
            created.push(serde_json::from_str::<Value>(&request.body().unwrap()).unwrap());
            Ok(json!({"id":"f1"}).to_string())
        }
        _ => Err(ApiError::Permanent(400)),
    };
    let query = "subject:invoices";
    assert_eq!(engine::sync::create_forwarding_filter(query, "ready@example.invalid", &mut gmail).unwrap(), "f1");
    assert!(matches!(
        engine::sync::create_forwarding_filter(query, "pending@example.invalid", &mut gmail),
        Err(SyncError::UnverifiedForwardingAddress)
    ));
    assert_eq!(
        created,
        [json!({"criteria":{"query":"subject:invoices"},"action":{"forward":"ready@example.invalid"}})]
    );
}

#[test]
fn draft_transfer_checkpoints_the_copy_before_delete_and_undo_restores_original_mime() {
    let mut db = Db::new("draft-transfer");
    let b = AccountKey(2);
    db.store().add_account(b).unwrap();
    let original = b"From: personal\r\n\r\nHello\r\nPersonal signature".to_vec();
    let replacement = b"From: work\r\n\r\nHello\r\nWork signature".to_vec();
    let mut gmail = BTreeMap::from([((A, "old".to_owned()), original.clone())]);
    let op = db
        .store()
        .transfer_draft(DraftTransfer {
            source: A,
            source_id: "old".into(),
            destination: b,
            original: original.clone(),
            replacement: replacement.clone(),
        })
        .unwrap();
    let dispatch = |db: &Db, account, gmail: &mut BTreeMap<(AccountKey, String), Vec<u8>>| {
        db.store()
            .dispatch_draft(account, 500, |write| match write {
                DraftWrite::Create { raw } => {
                    let id = if account == A { "restored" } else { "copy" }.to_owned();
                    assert!(gmail.insert((account, id.clone()), raw).is_none());
                    Ok(id)
                }
                DraftWrite::Delete { id } => {
                    assert!(gmail.remove(&(account, id)).is_some());
                    Ok(String::new())
                }
                DraftWrite::FindCreated { .. } => Err(ApiError::Permanent(400)),
            })
            .unwrap()
    };
    assert_eq!(dispatch(&db, A, &mut gmail), None);
    assert_eq!(dispatch(&db, b, &mut gmail), Some(op));
    assert_eq!(gmail.len(), 2);
    db.store = None;
    db.store = Some(Store::open(&db.dir.join("mail.db"), || {}).unwrap().0);
    assert_eq!(dispatch(&db, b, &mut gmail), None);
    assert_eq!(dispatch(&db, A, &mut gmail), Some(op));
    assert_eq!(gmail, BTreeMap::from([((b, "copy".into()), replacement)]));
    assert_eq!(db.store().undo(op).unwrap(), Some(op));
    assert_eq!(dispatch(&db, b, &mut gmail), None);
    assert_eq!(dispatch(&db, A, &mut gmail), Some(op));
    assert_eq!(gmail.len(), 2);
    assert_eq!(dispatch(&db, b, &mut gmail), Some(op));
    assert_eq!(gmail, BTreeMap::from([((A, "restored".into()), original)]));
    assert_eq!(db.reader.pending_ops(A).unwrap() + db.reader.pending_ops(b).unwrap(), 0);
}

#[test]
fn undo_waits_for_uncertain_draft_writes_before_removing_the_copy() {
    let db = Db::new("draft-lost-response");
    let s = db.store();
    let b = AccountKey(2);
    let op = s
        .transfer_draft(DraftTransfer {
            source: A,
            source_id: "old".into(),
            destination: b,
            original: vec![1],
            replacement: vec![2],
        })
        .unwrap();
    assert!(s.dispatch_draft(b, 1, |_| Err(ApiError::Transient)).is_err());
    assert_eq!(s.dispatch_draft(A, 2, |_| Err(ApiError::Auth)).unwrap(), None);
    s.dispatch_draft(b, 3, |write| {
        assert!(matches!(write, DraftWrite::FindCreated { raw } if raw == [2]));
        Ok("copy".into())
    })
    .unwrap();
    assert!(s.dispatch_draft(A, 4, |_| Err(ApiError::Transient)).is_err());
    assert_eq!(s.undo(op).unwrap(), Some(op));
    assert_eq!(s.dispatch_draft(b, 5, |_| Err(ApiError::Auth)).unwrap(), None);
    s.dispatch_draft(A, 6, |write| {
        assert!(matches!(write, DraftWrite::Delete { id } if id == "old"));
        Err(ApiError::NotFound)
    })
    .unwrap();
    s.dispatch_draft(A, 7, |write| {
        assert!(matches!(write, DraftWrite::Create { raw } if raw == [1]));
        Ok("restored".into())
    })
    .unwrap();
    assert_eq!(
        s.dispatch_draft(b, 8, |write| {
            assert!(matches!(write, DraftWrite::Delete { id } if id == "copy"));
            Ok(String::new())
        })
        .unwrap(),
        Some(op)
    );
}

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

fn meta(id: &str, thread: &str, ts: i64, ls: &[&str]) -> Box<MessageMeta> {
    Box::new(MessageMeta {
        gm_id: id.into(),
        gm_thread_id: thread.into(),
        internal_ts: ts,
        from: "Ann <ann@example.com>".into(),
        to: String::new(),
        cc: String::new(),
        bcc: String::new(),
        list_id: String::new(),
        delivered_to: String::new(),
        rfc822_id: String::new(),
        size_estimate: 0,
        mailing_list: false,
        failed_sender_domain: None,
        subject: thread.into(),
        snippet: String::new(),
        labels: labels(ls),
    })
}

/// A Gmail mock serving `history.list` two records a page and `messages.get` metadata.
struct MockGmail {
    oldest_valid: u64,
    mailbox_history_id: u64,
    records: Vec<Value>,
    messages: BTreeMap<String, Value>,
    calls: Vec<Request>,
    fail_on_call: Option<usize>,
    /// Gmail filters by id; created ids count up from f1.
    filters: BTreeMap<String, Value>,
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
            Request::LabelsList => {
                let labels: std::collections::BTreeSet<&str> = self
                    .messages
                    .values()
                    .flat_map(|m| m["labelIds"].as_array().unwrap().iter().map(|l| l.as_str().unwrap()))
                    .collect();
                Ok(json!({ "labels": labels.iter().map(|l| json!({ "id": l })).collect::<Vec<_>>() }).to_string())
            }
            Request::MessagesList { filter, .. } => {
                let ids: Vec<Value> = self
                    .messages
                    .values()
                    .filter(|m| filter.as_ref().is_none_or(|f| matches(m, f)))
                    .map(|m| json!({ "id": m["id"] }))
                    .collect();
                Ok(json!({ "messages": ids }).to_string())
            }
            // Threads with a matching message, newest first, `max` a page; the token is an offset.
            Request::ThreadsList { filter, max, page_token } => {
                let mut msgs: Vec<&Value> = self.messages.values().filter(|m| matches(m, filter)).collect();
                msgs.sort_by_key(|m| std::cmp::Reverse(m["internalDate"].as_str().unwrap().parse::<i64>().unwrap()));
                let mut threads: Vec<&str> = Vec::new();
                for m in msgs {
                    let t = m["threadId"].as_str().unwrap();
                    if !threads.contains(&t) {
                        threads.push(t);
                    }
                }
                let from: usize = page_token.as_deref().map_or(0, |t| t.parse().unwrap());
                let max = *max as usize;
                let page: Vec<Value> = threads.iter().skip(from).take(max).map(|t| json!({ "id": t })).collect();
                let mut body = json!({ "threads": page });
                if from + max < threads.len() {
                    body["nextPageToken"] = json!((from + max).to_string());
                }
                Ok(body.to_string())
            }
            Request::ThreadGet { id } => {
                let messages: Vec<&Value> = self.messages.values().filter(|m| m["threadId"] == id.as_str()).collect();
                Ok(json!({ "messages": messages }).to_string())
            }
            Request::ThreadModify { id, change } => {
                let mut found = false;
                for m in self.messages.values_mut().filter(|m| m["threadId"] == id.as_str()) {
                    found = true;
                    let mut ls: Labels =
                        m["labelIds"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_owned()).collect();
                    change.apply(&mut ls);
                    m["labelIds"] = json!(ls);
                }
                if found { Ok(json!({ "id": id }).to_string()) } else { Err(ApiError::NotFound) }
            }
            Request::FilterCreate { spec } => {
                let mut filter: Value = serde_json::from_str(spec).unwrap();
                let id = format!("f{}", self.calls.len());
                filter["id"] = json!(id);
                self.filters.insert(id, filter.clone());
                Ok(filter.to_string())
            }
            Request::FilterDelete { id } => self.filters.remove(id).map(|_| String::new()).ok_or(ApiError::NotFound),
            Request::SignaturePatch { .. }
            | Request::SendAsList
            | Request::FiltersList
            | Request::SaveDraft { .. }
            | Request::Send { .. }
            | Request::DiscardDraft { .. }
            | Request::ForwardingAddresses
            | Request::MessageFull { .. }
            | Request::AttachmentGet { .. }
            | Request::Watch { .. } => Err(ApiError::Permanent(400)),
        }
    }
}

/// Labels match by id; `newer_than:` matches everything; other queries match the subject.
fn matches(m: &Value, filter: &Filter) -> bool {
    match filter {
        Filter::Label(l) => m["labelIds"].as_array().unwrap().iter().any(|x| x == l.as_str()),
        Filter::Query(q) if q.starts_with("newer_than:") => true,
        Filter::Query(q) => m["payload"]["headers"][1]["value"].as_str().unwrap().contains(q.as_str()),
    }
}

fn gmail_message(id: &str, thread: &str, ts: i64, ls: &[&str]) -> (String, Value) {
    let value = json!({
        "id": id, "threadId": thread, "labelIds": ls, "snippet": "hi", "internalDate": ts.to_string(),
        "payload": { "headers": [ { "name": "From", "value": "Ann <ann@example.com>" }, { "name": "Subject", "value": thread },
            { "name": "To", "value": "Team" }, { "name": "CC", "value": "Sam" }, { "name": "List-ID", "value": "News" },
            { "name": "Authentication-Results", "value": if id == "m1" { "mx.google.com; dmarc=fail (p=REJECT) header.from=example.org" } else { "other.example; dmarc=fail header.from=example.org" } } ] }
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
        filters: BTreeMap::new(),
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
    let headers = db.reader.conversation(A, rows[0].thread).unwrap();
    assert_eq!(headers.iter().map(|m| m.gm_id.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
    assert_eq!((headers[0].to.as_str(), headers[0].cc.as_str(), headers[0].mailing_list), ("Team", "Sam", true));
    assert_eq!(headers[0].failed_sender_domain.as_deref(), Some("example.org"));
    assert_eq!(headers[1].failed_sender_domain, None);
    assert!(db.reader.thread_labels(A, rows[0].thread).unwrap().contains("SENT"));
    assert_eq!(db.reader.label_counts(A).unwrap()[INBOX], (1, 1));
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
    let mut progress = Vec::new();
    let (cursor, units) = engine::sync::bootstrap(A, 50, &mut |r| gmail.handle(r), &mut |b, done, total| {
        db.store().apply_sync(b)?;
        progress.push((done, total, db.reader.history_cursor(A)?));
        Ok(())
    })
    .unwrap();
    assert_eq!(progress, [(1, 2, None), (2, 2, Some(HistoryId(103)))]);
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
    db.store().apply_sync(SyncBatch { account: A, changes, cursor: Some(HistoryId(1)) }).unwrap();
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
    s.apply_sync(SyncBatch { account: A, changes, cursor: Some(HistoryId(2)) }).unwrap();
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

    s.complete(op3, OpOutcome::Done, 300).unwrap();
    assert_eq!(db.inbox().len(), 1, "op3's ack must not flip B out while op4 is pending");
    assert_eq!(s.take_due(A, 300).unwrap().into_iter().map(|d| d.op_id).collect::<Vec<_>>(), [op4]);
    s.complete(op4, OpOutcome::Done, 300).unwrap();
    let (server, _) = db.reader.message_labels(A, "b1").unwrap().unwrap();
    assert!(server.contains(INBOX));

    // A transient failure retries later; a permanent one drops the op and shows server state.
    s.complete(op2, OpOutcome::Retry { not_before: 1_000 }, 300).unwrap();
    assert_eq!(s.take_due(A, 500).unwrap(), Vec::<DueOp>::new());
    assert_eq!(s.take_due(A, 1_000).unwrap().len(), 1);
    s.complete(op2, OpOutcome::Dropped, 1_000).unwrap();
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
    db.store().apply_sync(SyncBatch { account: A, changes, cursor: Some(HistoryId(2)) }).unwrap();
    assert_eq!(db.view(A, "~snoozed"), Vec::<(String, i64)>::new());
    assert_eq!(db.reader.count(A, View::Snoozed).unwrap().threads, 0);
    assert_eq!(emptied(&db.drain()), Vec::<(Option<AccountKey>, View)>::new(), "sync never celebrates");
    assert_eq!(db.store().wake_due(9_000).unwrap(), 0);
}

#[test]
fn virtual_labels_include_cached_mail_on_upgrade_and_follow_journal_edits() {
    let mut db = Db::new("virtual");
    let changes = vec![
        HistoryChange::Added(meta("a", "A", 100, &[INBOX, "CATEGORY_SOCIAL", "UNREAD"])),
        HistoryChange::Added(meta("b", "B", 200, &["CATEGORY_PROMOTIONS"])),
        HistoryChange::Added(meta("c", "C", 300, &["SPAM"])),
        HistoryChange::Added(meta("d", "D", 400, &["TRASH"])),
        HistoryChange::Added(meta("e", "E", 500, &[INBOX, "CATEGORY_UPDATES"])),
        HistoryChange::Added(meta("f", "F", 600, &[INBOX, "CATEGORY_FORUMS"])),
    ];
    db.store().apply_sync(SyncBatch { account: A, changes, cursor: None }).unwrap();
    let counts = db.reader.label_counts(A).unwrap();
    assert_eq!(counts["~all"], (4, 1));
    assert_eq!(counts["~social"], (1, 1));
    assert_eq!(counts["~updates"], (1, 0));
    assert_eq!(counts["~forums"], (1, 0));
    assert!(!counts.contains_key("~promotions"));

    // Simulate a cache populated before these indexes existed, with no new history to replay.
    db.store = None;
    let path = db.dir.join("mail.db");
    rusqlite::Connection::open(&path).unwrap().execute_batch(
        "DELETE FROM thread_label WHERE label_id IN ('~all','~social','~updates','~forums'); PRAGMA user_version=0;",
    ).unwrap();
    let (store, _) = Store::open(&path, || {}).unwrap();
    assert_eq!(db.reader.label_counts(A).unwrap(), counts);
    let change =
        LabelChange { add: labels(&["Label_123", "CATEGORY_PROMOTIONS"]), remove: labels(&["CATEGORY_SOCIAL"]) };
    let op = store.intent(A, db.thread("A"), Intent::Labels(change.clone()), 0).unwrap().unwrap();
    assert_eq!(db.view(A, "~social").len(), 0);
    assert_eq!(db.view(A, "~promotions"), vec![("A".into(), 100)]);
    assert_eq!(db.view(A, "Label_123"), db.view(A, "~promotions"));
    assert_eq!(store.take_due(A, 300).unwrap()[0].change, change);
    store.undo(op).unwrap();
    assert_eq!(db.reader.label_counts(A).unwrap(), counts);
}

#[test]
fn wake_badge_is_thread_wide_but_only_inbox_and_primary_move_to_wake_time() {
    let db = Db::new("wake");
    let s = db.store();
    let changes = vec![HistoryChange::Added(meta(
        "a",
        "Waking",
        100,
        &[INBOX, "CATEGORY_PERSONAL", "CATEGORY_SOCIAL", "STARRED"],
    ))];
    s.apply_sync(SyncBatch { account: A, changes, cursor: None }).unwrap();
    let thread = db.thread("Waking");
    s.intent(A, thread, Intent::Snooze { wake_ts: 500 }, 0).unwrap();
    assert_eq!(s.wake_due(499).unwrap(), 0);
    assert_eq!(db.view(A, "~social").len(), 0);
    assert_eq!(s.wake_due(510).unwrap(), 1);
    assert_eq!(s.wake_due(520).unwrap(), 0);
    assert_eq!(db.reader.count(A, View::Snoozed).unwrap().threads, 0);
    assert_eq!(db.reader.count(A, View::Inbox).unwrap().threads, 1);
    let row = |label| db.reader.page(A, label, None, 1).unwrap().remove(0);
    for label in [INBOX, "~primary", "~social", "~all", "STARRED"] {
        let r = row(label);
        assert!(r.woken, "{label}");
        assert_eq!(r.time, if matches!(label, INBOX | "~primary") { 500 } else { 100 });
    }
    assert!(db.reader.search(&[A], "Waking", 1).unwrap().unwrap()[0].woken);
    let archive = s.intent(A, thread, Intent::Archive, 530).unwrap().unwrap();
    assert!(!row("STARRED").woken);
    s.undo(archive).unwrap();
    assert!(row(INBOX).woken);
    let archive = s.intent(A, thread, Intent::Archive, 540).unwrap().unwrap();
    s.take_due(A, 900).unwrap();
    s.complete(archive, OpOutcome::Done, 910).unwrap();
    s.undo(archive).unwrap();
    assert!(row("~all").woken);
    assert_eq!(row(INBOX).time, 500);

    let changes = vec![HistoryChange::Added(meta("a2", "Waking", 1_000, &[INBOX]))];
    s.apply_sync(SyncBatch { account: A, changes, cursor: None }).unwrap();
    assert!(!row("STARRED").woken);
    assert_eq!(row(INBOX).time, 1_000);
}

#[test]
fn remote_archive_clears_wake_even_if_the_thread_returns_to_inbox() {
    let db = Db::new("wake-archive");
    seed_two_inbox_threads(&db);
    let s = db.store();
    s.intent(A, db.thread("A"), Intent::Snooze { wake_ts: 3_000 }, 0).unwrap();
    s.wake_due(3_000).unwrap();
    assert_eq!(db.inbox()[0], ("A".into(), 3_000));
    for change in [
        HistoryChange::LabelsRemoved { gm_id: "a1".into(), labels: labels(&[INBOX]) },
        HistoryChange::LabelsAdded { gm_id: "a1".into(), labels: labels(&[INBOX]) },
    ] {
        s.apply_sync(SyncBatch { account: A, changes: vec![change], cursor: None }).unwrap();
        assert!(!db.reader.rows_for_messages(A, &["a1".into()]).unwrap()[0].woken);
    }
    assert_eq!(db.inbox()[1], ("A".into(), 1_000));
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
        db.store().apply_sync(SyncBatch { account, changes, cursor: Some(HistoryId(1)) }).unwrap();
    }
    let first = db.reader.unified_page(&[A, b], INBOX, None, 4).unwrap();
    let rest = db.reader.unified_page(&[A, b], INBOX, first.last().map(engine::model::ThreadRow::cursor), 4).unwrap();
    let all: Vec<String> = first.iter().chain(&rest).map(|r| r.subject.clone()).collect();
    // Within the tie, the higher thread key (inserted later, account 2) comes first.
    assert_eq!(all, ["1-5000", "2-4000", "2-3000", "1-3000", "2-2000", "1-1000"]);
    assert_eq!(db.reader.folder_threads(A, INBOX).unwrap(), [first[0].thread, first[3].thread, rest[1].thread]);
    assert_eq!(db.reader.folder_threads(A, "SENT").unwrap(), []);
    db.store().rename_account(b, "  Work ").unwrap();
    db.store().add_account(b).unwrap();
    assert_eq!(db.reader.accounts().unwrap(), [(A, None), (b, Some("Work".to_owned()))]);
    db.store().rename_account(b, "  ").unwrap();
    assert_eq!(db.reader.accounts().unwrap(), [(A, None), (b, None)]);
    let tied = db.reader.page_at(&[A, b], INBOX, 2, 2).unwrap();
    assert_eq!(db.reader.thread_account(tied[0].thread).unwrap(), b);
    assert_eq!(db.reader.thread_account(tied[1].thread).unwrap(), A);
    let middle = db.reader.page_at(&[A], INBOX, 1, 1).unwrap();
    assert_eq!(middle[0].subject, "1-3000");
    assert_eq!(db.reader.page_at(&[A], INBOX, 4, 1).unwrap().len(), 0);
    assert_eq!(db.reader.conversation(b, middle[0].thread).unwrap().len(), 0);
    assert!(db.reader.page_plan().unwrap().contains("USING PRIMARY KEY"), "{}", db.reader.page_plan().unwrap());
}

fn gmail_with(messages: &[(&str, &str, i64, &[&str])], history_id: u64) -> MockGmail {
    MockGmail {
        oldest_valid: 0,
        mailbox_history_id: history_id,
        records: Vec::new(),
        messages: messages.iter().map(|(id, t, ts, ls)| gmail_message(id, t, *ts, ls)).collect(),
        calls: Vec::new(),
        fail_on_call: None,
        filters: BTreeMap::new(),
    }
}

#[test]
fn gmail_accounts_sync_and_archive_independently_and_removal_purges_the_cache() {
    let mut db = Db::new("account-removal");
    let s = db.store();
    let r = &db.reader;
    assert_eq!(r.account_sub(A).unwrap(), None);
    s.bind_account(A, "personal").unwrap();
    s.bind_account(A, "personal").unwrap();
    assert!(s.bind_account(A, "someone-else").is_err());
    assert_eq!(s.register_account("personal", "me@example.invalid").unwrap(), A);
    let b = s.register_account("work", "old@example.invalid").unwrap();
    assert_ne!(b, A);
    assert_eq!(r.account_sub(b).unwrap().as_deref(), Some("work"));
    let prefix = format!("{}:", b.0);
    for (account, cursor) in [(A, 100), (b, 200)] {
        // Both mailboxes deliberately use the same Gmail identifiers.
        let mut gmail = gmail_with(&[("m", "t", 1000, &[INBOX, "UNREAD"])], cursor);
        engine::sync::bootstrap(account, 50, &mut |req| gmail.handle(req), &mut |batch, _, _| s.apply_sync(batch))
            .unwrap();
        assert_eq!(r.history_cursor(account).unwrap(), Some(HistoryId(cursor)));
        assert_eq!(r.count(account, View::Inbox).unwrap().threads, 1);
    }
    assert_eq!(s.register_account("work", "work@example.invalid").unwrap(), b);
    assert_eq!(r.setting(&format!("{prefix}email")).unwrap().as_deref(), Some("work@example.invalid"));
    let unified = || r.unified_page(&[A, b], INBOX, None, 10).unwrap();
    assert_eq!(unified().len(), 2);
    let t = r.thread_key(b, "t").unwrap().unwrap();
    s.intent(b, t, Intent::Archive, 0).unwrap();
    assert_eq!(r.count(b, View::Inbox).unwrap().threads, 0);
    assert_eq!(r.count(A, View::Inbox).unwrap().threads, 1);
    assert_eq!(unified().len(), 1);
    assert_eq!(unified()[0].thread, db.thread("t"));

    s.transfer_draft(DraftTransfer {
        source: b,
        destination: A,
        source_id: "draft".into(),
        original: vec![1],
        replacement: vec![2],
    })
    .unwrap();
    assert_eq!(r.pending_ops(A).unwrap(), 1);
    let body = engine::body::into_row("m".into(), None, Some("confidential".into()), vec![]).unwrap();
    s.store_bodies(b, vec![body], 0).unwrap();
    s.set_setting(&format!("{prefix}labels"), "work").unwrap();
    s.remove_account(b).unwrap();
    assert_eq!(r.accounts().unwrap(), [(A, None)]);
    assert_eq!(r.account_sub(b).unwrap(), None);
    assert_eq!(r.history_cursor(b).unwrap(), None);
    assert_eq!(r.pending_ops(A).unwrap() + r.pending_ops(b).unwrap(), 0);
    assert!(!r.has_message(b, "m").unwrap());
    assert!(r.has_message(A, "m").unwrap());
    assert_eq!(r.setting("email").unwrap().as_deref(), Some("me@example.invalid"));
    assert_eq!(r.setting(&format!("{prefix}email")).unwrap(), None);
    assert_eq!(r.setting(&format!("{prefix}labels")).unwrap(), None);
    assert!(s.apply_sync(SyncBatch { account: b, changes: vec![], cursor: Some(HistoryId(201)) }).is_err());
    let path = db.dir.join("mail.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    for table in ["body", "draft_transfer", "pending_op"] {
        assert_eq!(
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get::<_, i64>(0)).unwrap(),
            0
        );
    }
    assert_eq!(r.search(&[A, b], "confidential", 10).unwrap().unwrap(), []);
    db.store = None;
    let (store, _) = Store::open(&path, || {}).unwrap();
    assert!(store.register_account("work", "work@example.invalid").unwrap().0 > b.0);
    store.remove_account(A).unwrap();
    assert_eq!(r.setting("email").unwrap(), None);
    assert!(store.bind_account(A, "personal").is_err());
}

fn fetched(gmail: &MockGmail) -> Vec<String> {
    gmail
        .calls
        .iter()
        .filter_map(|c| match c {
            Request::MessageGet { id } | Request::ThreadGet { id } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn resync_reconciles_cached_labels_and_deletions_and_fetches_only_missing_inbox_mail() {
    let db = Db::new("resync");
    run(&db, &mut mailbox(None), 100).unwrap();
    // While the cursor was expired: m1 was read, m2 deleted, m3 starred, m5 arrived in the
    // Inbox, and m6 arrived outside it.
    let mut gmail = gmail_with(
        &[
            ("m1", "t1", 1_000, &["INBOX"]),
            ("m3", "t2", 1_500, &["STARRED"]),
            ("m5", "t3", 3_000, &["INBOX", "UNREAD"]),
            ("m6", "t4", 4_000, &["Label_9"]),
        ],
        500,
    );
    let (cursor, _) =
        engine::sync::resync(A, db.reader.server_labels(A).unwrap(), &mut |r| gmail.handle(r), &mut |b| {
            db.store().apply_sync(b)
        })
        .unwrap();
    assert_eq!(cursor, HistoryId(500));
    assert_eq!(db.reader.history_cursor(A).unwrap(), Some(HistoryId(500)));
    assert_eq!(db.reader.message_labels(A, "m1").unwrap().unwrap().0, labels(&["INBOX"]));
    assert_eq!(db.reader.message_labels(A, "m2").unwrap(), None);
    assert_eq!(db.reader.message_labels(A, "m3").unwrap().unwrap().0, labels(&["STARRED"]));
    assert_eq!(fetched(&gmail), ["m5"], "only Inbox mail the cache lacks is fetched");
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["t3", "t1"]);
    let inbox = db.reader.count(A, View::Inbox).unwrap();
    assert_eq!((inbox.threads, inbox.unread), (2, 1));
}

#[test]
fn backfill_finishes_inbox_before_recent_mail_skips_cached_threads_and_resumes_from_its_state() {
    let db = Db::new("backfill");
    let mut gmail = gmail_with(
        &[
            ("a1", "a", 3_000, &["INBOX"]),
            ("b1", "b", 2_000, &["INBOX"]),
            ("c1", "c", 1_000, &["INBOX"]),
            ("d1", "d", 500, &["Label_1"]),
        ],
        10,
    );
    let changes = vec![HistoryChange::Added(meta("b1", "b", 2_000, &["INBOX"]))];
    db.store().apply_sync(SyncBatch { account: A, changes, cursor: Some(HistoryId(10)) }).unwrap();

    let mut state = engine::sync::Backfill::Inbox { page_token: None };
    let mut stages = Vec::new();
    while state != engine::sync::Backfill::Done {
        let known = |id: &str| db.reader.thread_key(A, id).unwrap().is_some();
        let (next, _) = engine::sync::backfill_step(A, &state, 2, known, &mut |r| gmail.handle(r), &mut |b| {
            db.store().apply_sync(b)
        })
        .unwrap();
        // The state survives a restart as a setting string.
        state = engine::sync::Backfill::decode(&next.encode());
        assert_eq!(state, next);
        stages.push(state.encode());
    }
    assert_eq!(stages, ["inbox 2", "recent ", "recent 2", "done"]);
    assert_eq!(fetched(&gmail), ["a", "c", "d"], "b was cached; a, b, c are known by the Recent pass");
    assert_eq!(db.view(A, "Label_1"), vec![("d".to_owned(), 500)]);
}

#[test]
fn dispatch_sends_threads_modify_and_maps_failures_to_drop_or_retry() {
    let db = Db::new("dispatch");
    let mut gmail = mailbox(None);
    gmail.mailbox_history_id = 103;
    gmail.records.retain(|r| r["id"].as_str().unwrap().parse::<u64>().unwrap() <= 103);
    engine::sync::bootstrap(A, 50, &mut |r| gmail.handle(r), &mut |b, _, _| db.store().apply_sync(b)).unwrap();
    let s = db.store();
    let op = s.intent(A, db.thread("t1"), Intent::Archive, 0).unwrap().unwrap();
    let due = s.take_due(A, 300).unwrap();
    assert_eq!(due.iter().map(|d| d.op_id).collect::<Vec<_>>(), [op]);

    let outcome = engine::sync::dispatch(&due[0], due[0].attempts, 300, &mut |r| gmail.handle(r));
    assert_eq!(outcome, OpOutcome::Done);
    let sent = gmail.calls.last().unwrap();
    assert_eq!(sent.path(), "threads/t1/modify?fields=id");
    assert_eq!(sent.body().unwrap(), r#"{"addLabelIds":[],"removeLabelIds":["INBOX"]}"#);
    assert!(gmail.messages["m1"]["labelIds"].as_array().unwrap().iter().all(|l| l != "INBOX"));
    s.complete(op, outcome, 300).unwrap();
    assert_eq!(db.reader.message_labels(A, "m1").unwrap().unwrap().0, labels(&["UNREAD"]));

    let gone = DueOp { gm_thread_id: "nope".into(), ..due[0].clone() };
    assert_eq!(engine::sync::dispatch(&gone, 0, 300, &mut |r| gmail.handle(r)), OpOutcome::Dropped);
    gmail.fail_on_call = Some(gmail.calls.len() + 1);
    assert_eq!(
        engine::sync::dispatch(&due[0], 1, 300, &mut |r| gmail.handle(r)),
        OpOutcome::Retry { not_before: 300 + 4_000 },
        "the second failure waits 4 s"
    );
}

#[test]
fn bodies_are_stored_compressed_and_searchable_locally_and_server_search_adds_what_is_missing() {
    let db = Db::new("search");
    seed_two_inbox_threads(&db);
    let body = engine::body::into_row(
        "a1".into(),
        Some("<p>Café meeting about <b>budgets</b><script>x()</script></p>"),
        None,
        vec![engine::model::AttachmentMeta {
            part_id: "1.2".into(),
            gm_att_id: "file-id".into(),
            name: "agenda.pdf".into(),
            mime: "application/pdf".into(),
            size: 768,
            content_id: None,
        }],
    )
    .unwrap();
    let parts = body.attachments.clone();
    db.store().store_bodies(A, vec![body], 0).unwrap();
    assert_eq!(db.reader.attachments(A, "a1").unwrap(), parts);
    assert_eq!(db.reader.attachments(AccountKey(9), "a1").unwrap(), []);
    let (html, text) = db.reader.body(A, "a1").unwrap().unwrap();
    assert_eq!(
        html.as_deref(),
        Some(r#"<article id="m-body" class="m none"><p>Café meeting about <b>budgets</b></p></article>"#)
    );
    assert_eq!(text, "Café meeting about budgets");

    let subjects = |q: &str| -> Option<Vec<String>> {
        db.reader.search(&[A], q, 10).unwrap().map(|rows| rows.into_iter().map(|r| r.subject).collect())
    };
    assert_eq!(subjects("cafe"), Some(vec!["A".to_owned()]), "diacritics fold, and bodies are indexed");
    assert_eq!(subjects("subject:B"), Some(vec!["B".to_owned()]), "subjects are indexed before any body");
    assert_eq!(subjects("is:unread"), Some(vec!["B".to_owned()]));
    assert_eq!(subjects("from:ann in:inbox"), Some(vec!["B".to_owned(), "A".to_owned()]));
    assert_eq!(subjects("meeting is:unread"), Some(vec![]));
    assert_eq!(subjects("label:work"), Some(vec![]));
    assert_eq!(subjects("filename:pdf"), Some(vec!["A".to_owned()]));

    let mut gmail = gmail_with(&[("m9", "t9", 9_000, &["Label_9"])], 10);
    gmail.messages.get_mut("m9").unwrap()["payload"]["headers"][1]["value"] = json!("budget report");
    let query = "inside attachment";
    assert_eq!(subjects(query), Some(vec![]));
    let mut remote = |r: &Request| match r {
        Request::MessagesList { filter: Some(Filter::Query(q)), .. } if q == query => {
            Ok(json!({"messages":[{"id":"m9"}]}).to_string())
        }
        _ => gmail.handle(r),
    };
    assert_eq!(engine::sync::server_search(A, query, None, &db.reader, db.store(), &mut remote).unwrap(), (1, 25));
    assert_eq!(subjects(query), Some(vec!["budget report".to_owned()]));
    let offline = Reader::open(&db.dir.join("mail.db")).unwrap();
    assert_eq!(offline.search(&[A], " inside   attachment ", 10).unwrap().unwrap()[0].subject, "budget report");
    assert_eq!(offline.search(&[AccountKey(2)], query, 10).unwrap().unwrap(), []);
    assert!(
        engine::sync::server_search(A, query, None, &db.reader, db.store(), &mut |_| Err(ApiError::Transient)).is_err()
    );
    assert_eq!(subjects(query), Some(vec!["budget report".to_owned()]));
    db.store()
        .apply_sync(SyncBatch {
            account: A,
            changes: vec![HistoryChange::LabelsAdded { gm_id: "m9".into(), labels: labels(&["TRASH"]) }],
            cursor: None,
        })
        .unwrap();
    assert_eq!(subjects(query), Some(vec![]));
}

#[test]
fn search_threshold_counts_threads_in_scope_and_reads_local_pages_first() {
    let db = Db::new("threshold");
    let b = AccountKey(2);
    db.store().add_account(b).unwrap();
    let add = |account, range: std::ops::Range<i64>| {
        let changes =
            range.map(|i| HistoryChange::Added(meta(&i.to_string(), &format!("trip {i}"), i, &[INBOX]))).collect();
        db.store().apply_sync(SyncBatch { account, changes, cursor: None }).unwrap();
    };
    let mut calls = Vec::new();
    for count in [0, 4, 5, 30] {
        match count {
            4 => add(A, 0..4),
            5 => add(b, 4..5),
            30 => add(A, 5..30),
            _ => (),
        }
        let page = db.reader.search_page(&[A, b], "trip", 25).unwrap();
        assert_eq!(page.rows.len(), count.min(25));
        assert_eq!(page.local_more, count > 25);
        for account in page.first {
            engine::sync::server_search(account, "trip", None, &db.reader, db.store(), &mut |req| {
                assert!(req.path().contains("maxResults=25&"));
                calls.push((count, account));
                Ok("{}".into())
            })
            .unwrap();
        }
        if count == 5 {
            assert_eq!(db.reader.search_page(&[A], "trip", 25).unwrap().first, [A]);
        }
    }
    assert_eq!(calls, [(0, A), (0, b), (4, A), (4, b)]);
    let page = db.reader.search_page(&[A, b], "trip", 50).unwrap();
    assert_eq!(page.rows.len(), 30);
    assert!(!page.local_more && page.next.is_empty());
}

#[test]
fn search_continuation_survives_restart_and_appends_without_duplicate_threads() {
    let db = Db::new("continuation");
    let query = "train AROUND 3 ticket";
    let mut remote = |req: &Request| match req {
        Request::MessagesList { page_token, .. } => {
            let (range, next) = match page_token.as_deref() {
                None => (0..25, Some("next/+")),
                Some("next/+") => (25..50, Some("last")),
                Some("last") => (49..52, None),
                _ => return Err(ApiError::Permanent(400)),
            };
            let ids: Vec<_> = range.map(|i| json!({"id":i.to_string()})).collect();
            Ok(json!({"messages":ids,"nextPageToken":next}).to_string())
        }
        Request::MessageGet { id } => {
            Ok(gmail_message(id, id, 1000 - id.parse::<i64>().unwrap(), &[INBOX]).1.to_string())
        }
        _ => Err(ApiError::Permanent(400)),
    };
    assert_eq!(db.reader.search_page(&[A], query, 25).unwrap().first, [A]);
    let mut token = None;
    for count in [25, 50, 52] {
        engine::sync::server_search(A, query, token, &db.reader, db.store(), &mut remote).unwrap();
        let reader = Reader::open(&db.dir.join("mail.db")).unwrap();
        let page = reader.search_page(&[A], query, count).unwrap();
        assert_eq!(page.first, []);
        assert_eq!(page.rows.len(), count);
        assert!(page.rows.iter().enumerate().all(|(i, r)| r.subject == i.to_string()));
        token = page.next.get(&A).cloned();
        assert_eq!(token.is_some(), count < 52);
        assert!(!page.local_more);
    }
    let (rows, count, more) = engine::sync::filter_preview(A, query, &db.reader, db.store(), &mut |req| match req {
        Request::MessagesList { .. } => {
            assert!(req.path().contains("messages(id,threadId)"));
            Ok(json!({"messages":[{"id":"1","threadId":"1"},{"id":"duplicate","threadId":"1"},
                {"id":"2","threadId":"2"},{"id":"new","threadId":"new"},{"id":"fourth","threadId":"4"}],
                "nextPageToken":"preview-only"})
            .to_string())
        }
        Request::MessageGet { id } if id == "new" => Ok(gmail_message(id, id, 2000, &[INBOX]).1.to_string()),
        _ => Err(ApiError::Permanent(400)),
    })
    .unwrap();
    assert_eq!((count, more), (4, true));
    assert_eq!(rows.iter().map(|r| r.subject.as_str()).collect::<Vec<_>>(), ["new", "1", "2"]);
    let first = db.reader.search_page(&[A], query, 25).unwrap();
    assert!(first.local_more && first.next.is_empty());
    db.store().clear_search_hits(A).unwrap();
    assert_eq!(db.reader.search_page(&[A], query, 25).unwrap().first, [A]);
}

#[test]
fn local_operators_match_gmail_fixture_before_and_after_server_merge() {
    let db = Db::new("operator-parity");
    let store = db.store();
    let mut a =
        meta("a", "Budget report", 1_000, &[INBOX, "UNREAD", "STARRED", "IMPORTANT", "Label_1", "CATEGORY_PERSONAL"]);
    a.to = "bob@example.org".into();
    a.cc = "sam@example.org".into();
    a.bcc = "team@example.org".into();
    a.list_id = "news.example.org".into();
    a.delivered_to = "alias@example.org".into();
    a.rfc822_id = "<id@example.org>".into();
    a.size_estimate = 2048;
    let mut b = meta("b", "Weekend", 3_000, &["SENT"]);
    b.from = "pat@example.org".into();
    b.size_estimate = 128;
    store.set_setting("labels", r#"[["Label_1","Work"]]"#).unwrap();
    store
        .apply_sync(SyncBatch {
            account: A,
            changes: vec![HistoryChange::Added(a), HistoryChange::Added(b)],
            cursor: None,
        })
        .unwrap();
    let body = engine::body::into_row(
        "a".into(),
        None,
        Some("revised schedule https://drive.google.com/file/1".into()),
        vec![engine::model::AttachmentMeta {
            part_id: "1".into(),
            gm_att_id: "pdf".into(),
            name: "agenda.pdf".into(),
            mime: "application/pdf".into(),
            size: 500,
            content_id: None,
        }],
    )
    .unwrap();
    store.store_bodies(A, vec![body], 0).unwrap();
    assert_eq!(db.reader.contact_suggestions(A, "Bo").unwrap(), ["bob@example.org"]);
    for (id, subject, queries) in [
        (
            "a",
            "Budget report",
            &[
                "from:ann",
                "to:bob",
                "cc:sam",
                "bcc:team",
                "list:news.example.org",
                "deliveredto:alias",
                "rfc822msgid:id@example.org",
                "subject:budget",
                "label:Work",
                "in:inbox",
                "is:unread",
                "is:starred",
                "is:important",
                "has:attachment",
                "has:drive",
                "has:userlabels",
                "filename:pdf",
                "category:primary",
                "before:2",
                "older_than:1y in:inbox",
                "larger:1k",
                "size:500",
                "\"revised schedule\"",
                "(subject:budget OR subject:invoice) -from:pat",
                "{is:important is:unread}",
            ][..],
        ),
        ("b", "Weekend", &["after:2", "is:read", "has:nouserlabels", "smaller:1k", "in:sent"][..]),
    ] {
        for &q in queries {
            let local = db.reader.search(&[A], q, 10).unwrap().unwrap();
            assert_eq!(local.iter().map(|row| row.subject.as_str()).collect::<Vec<_>>(), [subject], "{q}");
            let mut remote = |r: &Request| match r {
                Request::MessagesList { filter: Some(Filter::Query(query)), .. } if query == q => {
                    Ok(json!({"messages":[{"id":id}]}).to_string())
                }
                _ => Err(ApiError::Permanent(400)),
            };
            assert_eq!(engine::sync::server_search(A, q, None, &db.reader, store, &mut remote).unwrap(), (1, 5));
            assert_eq!(db.reader.search(&[A], q, 10).unwrap().unwrap(), local, "{q}");
        }
    }
}

#[test]
fn an_acknowledged_op_stays_undoable_once_for_the_undo_window() {
    let db = Db::new("undo-acked");
    let s = db.store();
    seed_two_inbox_threads(&db);
    let a = db.thread("A");
    let op = s.intent(A, a, Intent::Archive, 0).unwrap().unwrap();
    s.take_due(A, 300).unwrap();
    s.complete(op, OpOutcome::Done, 1_000).unwrap();
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["B"]);

    // The undo notification is still up after Gmail acknowledged the archive.
    let inverse = s.undo(op).unwrap().expect("undo after the ack queues the inverse");
    assert_eq!(db.inbox().iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["B", "A"]);
    assert!(matches!(s.undo(op), Err(StoreError::UnknownOp(_))), "a second undo must not queue another inverse");

    let due = s.take_due(A, 2_000).unwrap();
    assert_eq!(due.iter().map(|d| (d.op_id, d.change.add.contains(INBOX))).collect::<Vec<_>>(), [(inverse, true)]);
    s.complete(inverse, OpOutcome::Done, 2_000).unwrap();
    // 60 s later another acknowledgement purges it.
    let star = s.intent(A, a, Intent::Star, 2_000).unwrap().unwrap();
    s.take_due(A, 70_000).unwrap();
    s.complete(star, OpOutcome::Done, 62_001).unwrap();
    assert!(matches!(s.undo(inverse), Err(StoreError::UnknownOp(_))));
    assert!(s.undo(star).unwrap().is_some());
}

#[test]
fn an_unconfirmed_filter_create_cannot_claim_an_identical_remote_rule() {
    let db = Db::new("filter-ambiguous");
    let spec = json!({"criteria":{"subject":"one"},"action":{"addLabelIds":["STARRED"]}});
    let store = db.store();
    let op = store.create_filter(A, &spec.to_string()).unwrap();
    assert!(store.dispatch_filter(A, 1, |_| Err(ApiError::Transient)).is_err());
    let mut existing = spec;
    existing["id"] = json!("unrelated");
    let result = store.dispatch_filter(A, 2, |write| {
        assert_eq!(write, FilterWrite::List);
        Ok(json!({"filter":[existing]}).to_string())
    });
    assert!(matches!(result, Err(SyncError::Api(ApiError::Permanent(409)))));
    assert!(matches!(store.undo(op), Err(StoreError::UnknownOp(_))));
    assert_eq!(store.dispatch_filter(A, 3, |_| panic!("must not delete")).unwrap(), None);
}

#[test]
fn filter_replacement_survives_restart_and_undo_restores_before_removing() {
    let mut db = Db::new("filter-replace");
    let original = json!({"criteria":{"subject":"sample","size":500,"sizeComparison":"larger"},"action":{"addLabelIds":["STARRED"]}});
    let mut edited = original.clone();
    edited["criteria"]["subject"] = json!("updated");
    let mut old = original.clone();
    old["id"] = json!("old");
    db.store().set_setting("filters", &json!([old]).to_string()).unwrap();
    let op = db.store().edit_filter(A, "old", &original.to_string(), &edited.to_string()).unwrap();
    let mut gmail = gmail_with(&[], 1);
    gmail.filters.insert("old".into(), old);
    let send =
        |db: &Db, gmail: &mut MockGmail| db.store().dispatch_filter(A, 10, |w| gmail.handle(&w.request())).unwrap();
    assert_eq!(send(&db, &mut gmail), Some(op));
    assert_eq!(gmail.filters.len(), 2);
    assert!(
        db.store()
            .dispatch_filter(A, 11, |w| {
                assert_eq!(w, FilterWrite::Delete { id: "old".into() });
                Err(ApiError::Transient)
            })
            .is_err()
    );
    db.store = None;
    db.store = Some(Store::open(&db.dir.join("mail.db"), || {}).unwrap().0);
    let pending = db.reader.settings_rows(A, "filters").unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0]["criteria"], edited["criteria"]);
    assert_eq!(send(&db, &mut gmail), Some(op));
    assert_eq!(gmail.filters.len(), 1);
    assert!(!gmail.filters.contains_key("old"));
    assert_eq!(db.store().undo(op).unwrap(), Some(op));
    assert_eq!(send(&db, &mut gmail), Some(op));
    assert_eq!(gmail.filters.len(), 2);
    assert_eq!(send(&db, &mut gmail), Some(op));
    assert_eq!(gmail.filters.len(), 1);
    assert_eq!(gmail.filters.values().next().unwrap()["criteria"], original["criteria"]);
    assert_eq!(send(&db, &mut gmail), None);
}

#[test]
fn offline_signature_edit_and_in_flight_undo_only_patch_the_selected_alias() {
    let db = Db::new("signature-offline");
    let store = db.store();
    let email = "work+alias@example.invalid";
    let aliases =
        json!([{"email":"primary@example.invalid","signature":"other"},{"email":email,"signature":"<b>old</b>"}]);
    store.set_setting("sendAs", &aliases.to_string()).unwrap();
    let op = store.edit_signature(A, email, "<b>old</b>", "").unwrap();
    assert!(store.dispatch_filter(A, 1, |_| Err(ApiError::Quota)).is_err());
    assert_eq!(db.reader.settings_rows(A, "sendAs").unwrap()[1]["signature"], "");
    assert_eq!(store.dispatch_filter(AccountKey(2), 2, |_| panic!("wrong account")).unwrap(), None);
    for html in ["", "<b>old</b>"] {
        assert_eq!(
            store
                .dispatch_filter(A, 3, |w| {
                    let req = w.request();
                    assert_eq!(req.path(), "settings/sendAs/work%2Balias%40example.invalid?fields=signature");
                    assert_eq!(req.body(), Some(json!({"signature":html}).to_string()));
                    if html.is_empty() {
                        assert_eq!(store.undo(op).unwrap(), Some(op));
                    }
                    Ok("{}".into())
                })
                .unwrap(),
            Some(op)
        );
    }
    assert_eq!(json!(db.reader.settings_rows(A, "sendAs").unwrap()), aliases);
}

#[test]
fn deleting_a_filter_then_undo_recreates_an_identical_filter_in_gmail() {
    let db = Db::new("filter-undo");
    let s = db.store();
    let spec = json!({
        "criteria": { "from": "billing@bank.example", "query": "statement" },
        "action": { "addLabelIds": ["Label_7"], "removeLabelIds": ["INBOX"], "forward": "me@forward.example" }
    });
    let mut gmail = gmail_with(&[], 1);
    gmail.filters.insert("f0".into(), json!({ "id": "f0", "criteria": spec["criteria"], "action": spec["action"] }));
    let dispatch = |gmail: &mut MockGmail, now| s.dispatch_filter(A, now, |w: FilterWrite| gmail.handle(&w.request()));

    let op = s.delete_filter(A, "f0", &spec.to_string()).unwrap();
    assert_eq!(dispatch(&mut gmail, 100).unwrap(), Some(op));
    assert!(gmail.filters.is_empty());
    assert_eq!(dispatch(&mut gmail, 200).unwrap(), None, "the delete is done, nothing else queued");

    assert_eq!(s.undo(op).unwrap(), Some(op));
    assert!(matches!(s.undo(op), Err(StoreError::UnknownOp(_))), "a second undo must not flip it back");
    assert_eq!(dispatch(&mut gmail, 300).unwrap(), Some(op));
    let restored: Vec<&Value> = gmail.filters.values().collect();
    assert_eq!(restored.len(), 1);
    assert_ne!(restored[0]["id"], "f0", "Gmail gives the recreated filter a new id");
    assert_eq!((&restored[0]["criteria"], &restored[0]["action"]), (&spec["criteria"], &spec["action"]));
    assert_eq!(dispatch(&mut gmail, 400).unwrap(), None);
}

#[test]
fn undoing_a_filter_delete_before_it_is_sent_sends_nothing_and_a_lost_reply_is_retried() {
    let db = Db::new("filter-queued");
    let s = db.store();
    let spec = json!({ "criteria": { "from": "a@b.example" }, "action": { "addLabelIds": ["STARRED"] } }).to_string();
    let op = s.delete_filter(A, "f9", &spec).unwrap();
    assert_eq!(s.undo(op).unwrap(), None);
    assert_eq!(s.dispatch_filter(A, 1, |_| panic!("nothing to send")).unwrap(), None);

    // A delete whose reply is lost is sent again; a filter already gone counts as deleted.
    let op = s.delete_filter(A, "f9", &spec).unwrap();
    assert!(s.dispatch_filter(A, 2, |_| Err(ApiError::Transient)).is_err());
    let sent = std::cell::Cell::new(false);
    let result = s.dispatch_filter(A, 3, |w| {
        assert_eq!(w, FilterWrite::Delete { id: "f9".into() });
        sent.set(true);
        Err(ApiError::NotFound)
    });
    assert_eq!((result.unwrap(), sent.get()), (Some(op), true));
}
