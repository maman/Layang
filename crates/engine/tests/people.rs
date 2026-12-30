#![allow(clippy::unwrap_used, reason = "test helpers fail the test on any error")]

// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

use engine::model::{AccountKey, HistoryChange, MessageMeta, SyncBatch};
use engine::store::{Reader, Store};
use engine::sync::{ApiError, SyncError};
use serde_json::json;

const A: AccountKey = AccountKey(1);
const B: AccountKey = AccountKey(2);

fn database(name: &str, test: impl FnOnce(&Store, &Reader)) {
    let dir = std::env::temp_dir().join(format!("layang-people-{name}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("mail.db");
    {
        let (store, _events) = Store::open(&path, || {}).unwrap();
        store.add_account(A).unwrap();
        store.add_account(B).unwrap();
        test(&store, &Reader::open(&path).unwrap());
    }
    std::fs::remove_dir_all(dir).unwrap();
}

fn saved() -> String {
    json!({"connections":[{"resourceName":"people/1","names":[{"displayName":"Saved"}],
        "emailAddresses":[{"value":"zoe@example.org"},{"value":"alias@example.org"}],
        "photos":[{"url":"https://img/saved","metadata":{"primary":true}},{"url":"https://img/default","default":true}]}],
        "nextSyncToken":"s+/="}).to_string()
}

#[test]
fn independent_sources_pagination_and_tombstones() {
    database("sources", |store, reader| {
        store
            .sync_people(A, false, |url| {
                assert!(url.starts_with("https://people.googleapis.com/v1/people/me/connections?"));
                assert!(url.contains("personFields=names,emailAddresses,photos,metadata"));
                assert!(url.contains("requestSyncToken=true"));
                Ok(saved())
            })
            .unwrap();
        let mut calls = 0;
        store
            .sync_people(A, true, |url| {
                calls += 1;
                assert!(url.starts_with("https://people.googleapis.com/v1/otherContacts?"));
                assert!(url.contains("readMask=names,emailAddresses,photos,metadata"));
                assert!(!url.contains("syncToken="));
                if calls == 1 {
                    Ok(json!({"otherContacts":[{"resourceName":"otherContacts/1","names":[{"displayName":"Other"}],
                    "emailAddresses":[{"value":"ZOE@example.org"}],"photos":[{"url":"https://img/other"}]}],
                    "nextPageToken":"p+/="})
                    .to_string())
                } else {
                    assert!(url.contains("pageToken=p%2B%2F%3D"));
                    Ok(json!({"otherContacts":[{"resourceName":"otherContacts/2",
                    "emailAddresses":[{"value":"another@example.org"}]}],"nextSyncToken":"t"})
                    .to_string())
                }
            })
            .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(reader.suggestions(A, "zo").unwrap().len(), 1);
        assert_eq!(reader.suggestions(A, "zo").unwrap()[0].name, "Saved");
        assert_eq!(reader.photo_url(A, "Zoe@example.org").unwrap().as_deref(), Some("https://img/saved"));
        assert_eq!(reader.suggestions(B, "").unwrap(), []);
        assert_eq!(reader.contact_suggestions(A, "sav").unwrap(), ["alias@example.org", "zoe@example.org"]);
        store
            .sync_people(A, false, |url| {
                assert!(url.contains("syncToken=s%2B%2F%3D"));
                Ok(json!({"connections":[{"resourceName":"people/1","metadata":{"deleted":true}}],
                "nextSyncToken":"new"})
                .to_string())
            })
            .unwrap();
        assert_eq!(reader.suggestions(A, "alias").unwrap(), []);
        assert_eq!(reader.photo_url(A, "zoe@example.org").unwrap().as_deref(), Some("https://img/other"));
        store
            .sync_people(A, true, |url| {
                assert!(url.contains("syncToken=t"));
                Ok(json!({"otherContacts":[{"resourceName":"otherContacts/1",
                "emailAddresses":[{"value":"edited@example.org"}]}],"nextSyncToken":"u"})
                .to_string())
            })
            .unwrap();
        assert_eq!(reader.contact_suggestions(A, "").unwrap(), ["another@example.org", "edited@example.org"]);
        store.clear_people(A, true).unwrap();
        assert_eq!(reader.suggestions(A, "").unwrap(), []);
    });
}

#[test]
fn failed_delta_is_invisible_and_expiry_replaces_only_on_success() {
    database("expiry", |store, reader| {
        store.sync_people(A, false, |_| Ok(saved())).unwrap();
        let error = store.sync_people(A, false, |url| {
            assert!(url.contains("syncToken=s%2B%2F%3D"));
            if url.contains("pageToken=2") {
                return Err(ApiError::Transient);
            }
            Ok(json!({"connections":[{"resourceName":"people/1","metadata":{"deleted":true}}],"nextPageToken":"2"})
                .to_string())
        });
        assert!(matches!(error, Err(SyncError::Api(ApiError::Transient))));
        let mut calls = 0;
        store
            .sync_people(A, false, |url| {
                calls += 1;
                assert_eq!(reader.suggestions(A, "sav").unwrap().len(), 2);
                if calls == 1 {
                    assert!(url.contains("syncToken=s%2B%2F%3D"));
                    return Err(ApiError::Permanent(410));
                }
                assert!(!url.contains("syncToken="));
                Ok(json!({"nextSyncToken":"new"}).to_string())
            })
            .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(reader.suggestions(A, "").unwrap(), []);
        let stale = store.sync_people(A, false, |_| {
            store.clear_people(A, false).unwrap();
            Ok(saved())
        });
        assert!(matches!(stale, Err(SyncError::Store(_))));
        assert_eq!(reader.suggestions(A, "").unwrap(), []);
    });
}

fn message(id: &str, ts: i64, to: &str, cc: &str, bcc: &str, label: &str) -> HistoryChange {
    HistoryChange::Added(Box::new(MessageMeta {
        gm_id: id.into(),
        gm_thread_id: id.into(),
        internal_ts: ts,
        from: "Sender <sender@example.org>".into(),
        to: to.into(),
        cc: cc.into(),
        bcc: bcc.into(),
        list_id: String::new(),
        delivered_to: String::new(),
        rfc822_id: String::new(),
        size_estimate: 0,
        mailing_list: false,
        failed_sender_domain: None,
        subject: String::new(),
        snippet: String::new(),
        labels: [label.into()].into(),
    }))
}

#[test]
fn sent_ranking_is_per_address_and_replay_safe() {
    database("rank", |store, reader| {
        let batch = SyncBatch {
            account: A,
            cursor: None,
            changes: vec![
                message("m1", 10, "History <zoe@example.org>", "ZOE@example.org", "ann@example.org", "SENT"),
                message("m2", 20, "", "zoe@example.org", "", "SENT"),
                message("m3", 30, "rob@example.org", "", "", "SENT"),
                message("m4", 40, "ann@example.org", "", "", "INBOX"),
            ],
        };
        store.apply_sync(batch.clone()).unwrap();
        store.apply_sync(batch).unwrap();
        store.sync_people(A, false, |_| Ok(saved())).unwrap();
        let rows = reader.suggestions(A, "").unwrap();
        assert_eq!(
            rows.iter().map(|s| (s.address.as_str(), s.frequency, s.recent)).collect::<Vec<_>>(),
            [
                ("zoe@example.org", 2, 20),
                ("rob@example.org", 1, 30),
                ("ann@example.org", 1, 10),
                ("alias@example.org", 0, 0),
                ("sender@example.org", 0, 0)
            ]
        );
        assert_eq!(rows[0].name, "Saved");
        assert_eq!(rows[0].photo.as_deref(), Some("https://img/saved"));
        assert_eq!(reader.suggestions(A, "%").unwrap(), []);
        store.clear_people(A, false).unwrap();
        assert_eq!(reader.suggestions(A, "zo").unwrap()[0].name, "History");
        store
            .apply_sync(SyncBatch {
                account: A,
                cursor: None,
                changes: vec![HistoryChange::Deleted { gm_id: "m2".into() }],
            })
            .unwrap();
        let zoe = &reader.suggestions(A, "zo").unwrap()[0];
        assert_eq!((zoe.frequency, zoe.recent), (1, 10));
        store.sync_people(A, false, |_| Ok(saved())).unwrap();
        store.remove_account(A).unwrap();
        assert_eq!(reader.suggestions(A, "").unwrap(), []);
    });
}
