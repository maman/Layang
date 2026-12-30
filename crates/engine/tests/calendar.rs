#![allow(clippy::unwrap_used, reason = "test helpers fail the test on any error")]

// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use engine::model::{AccountKey, BodyRow, HistoryChange, SyncBatch};
use engine::store::calendar::{CalendarRequest, RSVP_DELAY_MS};
use engine::store::{Reader, Store};
use engine::sync::{ApiError, Request, SyncError, fetch_body, parse_message};
use serde_json::{Value, json};

const A: AccountKey = AccountKey(1);
const ME: &str = "me@example.org";
const REQUEST: &str = r#"BEGIN:VCALENDAR
VERSION:2.0
METHOD:REQUEST
BEGIN:VTIMEZONE
TZID:Europe/Berlin
BEGIN:STANDARD
DTSTART:19701025T030000
END:STANDARD
END:VTIMEZONE
BEGIN:VEVENT
UID:abc+&@example.org
SEQUENCE:3
SUMMARY:Quarterly\, plan
 ning
DTSTART;TZID=Europe/Berlin:20270517T140000
DTEND;TZID=Europe/Berlin:20270517T150000
LOCATION:Office\; room 2
ORGANIZER;CN="Doe: Jane":MAILTO:host@example.org
ATTENDEE;PARTSTAT=NEEDS-ACTION:mailto:me@example.org
ATTENDEE:mailto:other@example.org
RRULE:FREQ=WEEKLY;COUNT=4
BEGIN:VALARM
SUMMARY:Alarm
END:VALARM
END:VEVENT
END:VCALENDAR"#;

fn body(source: &str, external: bool) -> BodyRow {
    let data = json!({"data":URL_SAFE_NO_PAD.encode(source.replace('\n',"\r\n"))});
    let part = if external { json!({"attachmentId":"att","data":""}) } else { data.clone() };
    let mut units = 0;
    let row = fetch_body(
        "msg",
        &mut |request| match request {
            Request::MessageFull { .. } => Ok(json!({"id":"msg","payload":{"parts":[
                {"mimeType":"text/plain","body":{"data":"aGk"}},
                {"mimeType":"Text/Calendar; method=REQUEST","filename":"invite.ics","body":part}
            ]}})
            .to_string()),
            Request::AttachmentGet { msg, id } if msg == "msg" && id == "att" => Ok(data.to_string()),
            _ => Err(ApiError::Permanent(400)),
        },
        &mut units,
    )
    .unwrap();
    assert_eq!(row.index_text, "hi");
    row
}

fn database(name: &str, source: &str, run: impl FnOnce(Store, Reader, &std::path::Path)) {
    let dir = std::env::temp_dir().join(format!("layang-calendar-{name}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("mail.db");
    let (store, _events) = Store::open(&path, || {}).unwrap();
    store.add_account(A).unwrap();
    insert(&store, A, "msg", source);
    run(store, Reader::open(&path).unwrap(), &path);
    std::fs::remove_dir_all(dir).unwrap();
}

fn insert(store: &Store, account: AccountKey, id: &str, source: &str) {
    let message = json!({"id":id,"threadId":"thread","internalDate":"1","labelIds":["INBOX"]});
    let meta = parse_message(&message.to_string()).unwrap();
    store.apply_sync(SyncBatch { account, changes: vec![HistoryChange::Added(Box::new(meta))], cursor: None }).unwrap();
    let mut row = body(source, true);
    id.clone_into(&mut row.gm_id);
    store.store_bodies(account, vec![row], 0).unwrap();
}

#[test]
fn request_parses_inline_and_external_calendar_without_losing_attachment() {
    let row = body(REQUEST, true);
    assert_eq!(row.attachments[0].name, "invite.ics");
    assert_eq!(row.invitation, body(REQUEST, false).invitation);
    let invite = row.invitation.unwrap();
    assert_eq!(invite.summary, "Quarterly, planning");
    assert_eq!(invite.location, "Office; room 2");
    assert_eq!(invite.organizer, "host@example.org");
    assert_eq!(invite.organizer_name, "Doe: Jane");
    assert_eq!(invite.guests[0].answer, "");
    assert_eq!(invite.guests[1].name, "");
    assert_eq!(invite.attendees, [ME, "other@example.org"]);
    assert_eq!(invite.start, "20270517T140000");
    assert_eq!(invite.end, "20270517T150000");
    assert_eq!(invite.timezone, "Europe/Berlin");
    assert_eq!(invite.recurrence, "FREQ=WEEKLY;COUNT=4");
    assert_eq!(invite.sequence, 3);
    for bad in [
        REQUEST.replace("REQUEST", "REPLY"),
        REQUEST.replace("host@example.org", "host@example.org,hidden@example.org"),
        REQUEST.replace("host@example.org", "host@example.org?bcc=hidden@example.org"),
        REQUEST.replace("UID:abc", "UID:abc\\nATTENDEE:evil"),
        REQUEST.replace("END:VEVENT", "END:VEVENT\nBEGIN:VEVENT\nEND:VEVENT"),
    ] {
        assert!(body(&bad, false).invitation.is_none());
    }
}

#[test]
fn guest_answers_and_previous_times_follow_the_account_and_revision() {
    let source = REQUEST
        .replace("PARTSTAT=NEEDS-ACTION", "CN=Me;PARTSTAT=ACCEPTED")
        .replace("ATTENDEE:mailto:other", "ATTENDEE;partstat=tentative;CN=\"Guest; Two\":mailto:other");
    database("guests", &source, |store, reader, _| {
        let current = || reader.invitation(A, "msg").unwrap().unwrap();
        assert_eq!(current().answer, "");
        store.set_setting("email", "ME@example.org").unwrap();
        let other = AccountKey(2);
        store.add_account(other).unwrap();
        store.set_setting("2:email", "other@example.org").unwrap();
        insert(&store, other, "msg", &source);
        insert(&store, other, "prior", &REQUEST.replace("SEQUENCE:3", "SEQUENCE:2"));
        assert_eq!(reader.invitation(other, "msg").unwrap().unwrap().answer, "tentative");
        assert_eq!(current().previous_start, "");
        assert_eq!(current().answer, "accepted");
        assert_eq!(
            json!(current().guests),
            json!([
                {"name":"Me", "email":ME, "answer":"accepted"},
                {"name":"Guest; Two", "email":"other@example.org", "answer":"tentative"}
            ])
        );
        let prior = REQUEST
            .replace("SEQUENCE:3", "SEQUENCE:2")
            .replace("Europe/Berlin:20270517T140000", "Europe/London:20270516T100000")
            .replace("Europe/Berlin:20270517T150000", "Europe/Paris:20270516T120000");
        insert(&store, A, "prior", &prior);
        insert(&store, A, "oldest", &REQUEST.replace("SEQUENCE:3", "SEQUENCE:1"));
        let invite = current();
        assert_eq!(invite.previous_start, "20270516T100000");
        assert_eq!(invite.previous_end, "20270516T120000");
        assert_eq!(invite.previous_timezone, "Europe/London");
        assert_eq!(invite.previous_end_timezone, "Europe/Paris");
        let op = store.rsvp(A, "msg", "declined", 0).unwrap();
        assert_eq!(current().answer, "declined");
        store.undo_rsvp(op, 1).unwrap();
        assert_eq!(current().answer, "accepted");
    });
}

#[test]
fn revisions_and_cancellations_retire_only_the_same_invitation() {
    database("update", REQUEST, |store, reader, _path| {
        let other = AccountKey(2);
        store.add_account(other).unwrap();
        insert(&store, other, "msg", REQUEST);
        insert(&store, A, "different", &REQUEST.replace("host@example.org", "other@example.org"));
        insert(&store, A, "exception", &REQUEST.replace("RRULE:FREQ=WEEKLY;COUNT=4", "RECURRENCE-ID:20270517T120000Z"));
        store.rsvp(A, "msg", "accepted", 0).unwrap();
        let update = REQUEST.replace("SEQUENCE:3", "SEQUENCE:4").replace("host@example.org", "HOST@example.org");
        insert(&store, A, "update", &update);
        insert(&store, A, "older", REQUEST);
        let get = |id| reader.invitation(A, id).unwrap().unwrap();
        assert!(get("update").updated && !get("update").superseded);
        assert!(get("msg").superseded && get("msg").answer.is_empty() && !get("msg").pending);
        assert!(get("older").superseded && store.rsvp(A, "msg", "declined", 1).is_err());
        assert!(!store.dispatch_rsvp(A, ME, false, 10000, |_| Err(ApiError::Auth)).unwrap());
        store.rsvp(A, "update", "tentative", 12000).unwrap();
        let cancel = "BEGIN:VCALENDAR\nMETHOD:CANCEL\nBEGIN:VEVENT\nUID:abc+&@example.org\nSEQUENCE:5\nORGANIZER:mailto:host@example.org\nEND:VEVENT\nEND:VCALENDAR";
        assert!(
            !store
                .dispatch_rsvp(A, ME, true, 21000, |req| {
                    assert!(matches!(req, CalendarRequest::Get(_)));
                    insert(&store, A, "cancel", cancel);
                    Ok(r#"{"items":[]}"#.into())
                })
                .unwrap()
        );
        assert!(get("cancel").cancelled && get("update").superseded);
        assert!(store.rsvp(A, "cancel", "accepted", 22000).is_err());
        assert!(!reader.invitation(other, "msg").unwrap().unwrap().superseded);
        assert!(!get("different").superseded && !get("exception").superseded);
        insert(&store, A, "status", &REQUEST.replace("SEQUENCE:3", "STATUS:CANCELLED\nSEQUENCE:6"));
        assert!(get("status").cancelled && store.rsvp(A, "status", "accepted", 23000).is_err());
    });
}

#[test]
fn offline_undo_reopen_and_calendar_patch_only_self() {
    database("patch", REQUEST, |store, reader, path| {
        assert!(reader.invitation(AccountKey(2), "msg").unwrap().is_none());
        assert!(store.rsvp(A, "msg", "yes", 0).is_err());
        let first = store.rsvp(A, "msg", "tentative", 0).unwrap();
        let second = store.rsvp(A, "msg", "declined", 1).unwrap();
        assert!(store.undo_rsvp(first, 2).is_err());
        store.undo_rsvp(second, 3).unwrap();
        assert_eq!(reader.invitation(A, "msg").unwrap().unwrap().answer, "tentative");
        assert!(!store.dispatch_rsvp(A, ME, true, RSVP_DELAY_MS - 1, |_| Err(ApiError::Auth)).unwrap());
        assert_eq!(store.take_due(A, 9000).unwrap(), Vec::new());
        assert!(matches!(
            store.dispatch_rsvp(A, ME, true, 9000, |req| {
                assert!(matches!(req, CalendarRequest::Get(_)));
                Err(ApiError::Transient)
            }),
            Err(SyncError::Api(ApiError::Transient))
        ));
        drop(store);
        let (store, _events) = Store::open(path, || {}).unwrap();
        assert!(reader.invitation(A, "msg").unwrap().unwrap().pending);
        let mut calls = 0;
        assert!(
            store
                .dispatch_rsvp(A, ME, true, 10000, |req| {
                    calls += 1;
                    match req {
                        CalendarRequest::Get(url) => {
                            assert!(url.ends_with("/calendars/primary/events?iCalUID=abc%2B%26%40example.org"));
                            Ok(json!({"items":[{"id":"event","attendees":[{"email":"other@example.org"},
                        {"email":ME,"self":true}]}]})
                            .to_string())
                        }
                        CalendarRequest::Patch(url, body) => {
                            assert!(url.ends_with("/calendars/primary/events/event?sendUpdates=all"));
                            assert_eq!(
                                serde_json::from_str::<Value>(&body).unwrap(),
                                json!({"attendeesOmitted":true,
                        "attendees":[{"email":ME,"responseStatus":"tentative"}]})
                            );
                            Ok("{}".into())
                        }
                        CalendarRequest::Gmail(_) => Err(ApiError::Auth),
                    }
                })
                .unwrap()
        );
        assert_eq!(calls, 2);
        let change = store.rsvp(A, "msg", "accepted", 11000).unwrap();
        store.undo_rsvp(change, 12000).unwrap();
        let invite = reader.invitation(A, "msg").unwrap().unwrap();
        assert_eq!(invite.answer, "tentative");
        assert!(!invite.pending);
        assert!(!store.dispatch_rsvp(A, ME, true, 30000, |_| Err(ApiError::Auth)).unwrap());
    });
}

#[test]
fn gmail_and_contacts_without_calendar_keep_photos_and_reply_by_email() {
    database("partial", REQUEST, |store, reader, _| {
        let scopes = "openid email https://www.googleapis.com/auth/gmail.modify \
                      https://www.googleapis.com/auth/gmail.settings.basic https://www.googleapis.com/auth/contacts.readonly";
        store.save_scopes(A, scopes).unwrap();
        let grants = engine::oauth::Grants::from_scopes(&reader.setting("1:scopes").unwrap().unwrap());
        assert!(grants.contacts && !grants.other_contacts && !grants.calendar);
        let photo = "https://lh3.googleusercontent.com/a-/sample";
        store
            .sync_people(A, false, |_| {
                Ok(json!({"connections":[{"resourceName":"people/12",
            "names":[{"displayName":"Jane"}],"emailAddresses":[{"value":"host@example.org"}],
            "photos":[{"url":photo}]}],"nextSyncToken":"next"})
                .to_string())
            })
            .unwrap();
        let matches = reader.suggestions(A, "Jan").unwrap();
        assert_eq!(matches[0].address, "host@example.org");
        assert_eq!(matches[0].photo.as_deref(), Some(photo));
        store.rsvp(A, "msg", "tentative", 0).unwrap();
        assert!(
            store
                .dispatch_rsvp(A, ME, grants.calendar, RSVP_DELAY_MS, |request| {
                    let CalendarRequest::Gmail(Request::Send { raw, .. }) = request else { return Err(ApiError::Auth) };
                    let mail = String::from_utf8(URL_SAFE_NO_PAD.decode(raw).unwrap()).unwrap();
                    assert!(mail.contains("METHOD:REPLY\r\n"));
                    assert!(mail.contains("PARTSTAT=TENTATIVE:mailto:me@example.org"));
                    Ok("{}".into())
                })
                .unwrap()
        );
        store
            .save_scopes(
                A,
                "https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/gmail.settings.basic",
            )
            .unwrap();
        assert_eq!(reader.suggestions(A, "Jan").unwrap(), []);
    });
}

#[test]
fn missing_grant_or_empty_calendar_sends_one_imip_and_never_replays_uncertain_send() {
    for grant in [true, false] {
        let source = REQUEST.replace("RRULE:FREQ=WEEKLY;COUNT=4", "RECURRENCE-ID;TZID=Europe/Berlin:20270517T140000");
        database(if grant { "absent" } else { "ungranted" }, &source, |store, reader, path| {
            store.rsvp(A, "msg", "accepted", 0).unwrap();
            let mut calls = 0;
            let result = store.dispatch_rsvp(A, ME, grant, 10000, |request| {
                calls += 1;
                match request {
                    CalendarRequest::Get(_) if grant => Ok(r#"{"items":[]}"#.into()),
                    CalendarRequest::Gmail(Request::Send { id: None, raw }) => {
                        let mail = String::from_utf8(URL_SAFE_NO_PAD.decode(raw).unwrap()).unwrap();
                        assert!(mail.contains("\r\nTo: host@example.org\r\n"));
                        assert!(mail.contains("METHOD:REPLY\r\n"));
                        assert!(mail.contains("UID:abc+&@example.org\r\n"));
                        assert!(mail.contains("SEQUENCE:3\r\n"));
                        assert!(mail.contains("RECURRENCE-ID;TZID=Europe/Berlin:20270517T140000\r\n"));
                        assert!(mail.contains("ATTENDEE;PARTSTAT=ACCEPTED:mailto:me@example.org\r\n"));
                        assert!(!mail.contains("other@example.org"));
                        Err(ApiError::Transient)
                    }
                    _ => Err(ApiError::Auth),
                }
            });
            assert!(matches!(result, Err(SyncError::Api(ApiError::Transient))));
            assert_eq!(calls, 1 + usize::from(grant));
            drop(store);
            let (store, _events) = Store::open(path, || {}).unwrap();
            assert!(reader.invitation(A, "msg").unwrap().unwrap().failed);
            assert!(!store.dispatch_rsvp(A, ME, grant, 30000, |_| Err(ApiError::Auth)).unwrap());
        });
    }
}

#[test]
fn exception_never_patches_master_or_falls_back_on_ambiguous_results() {
    let source = REQUEST.replace("RRULE:FREQ=WEEKLY;COUNT=4", "RECURRENCE-ID:20270517T120000Z");
    database("instance", &source, |store, reader, _path| {
        store.rsvp(A, "msg", "declined", 0).unwrap();
        assert!(matches!(
            store.dispatch_rsvp(A, ME, true, 10000, |req| {
                assert!(matches!(req, CalendarRequest::Get(_)));
                Ok(json!({"items":[{"id":"master","attendees":[{"email":ME,"self":true}]}]}).to_string())
            }),
            Err(SyncError::Decode(_))
        ));
        assert!(reader.invitation(A, "msg").unwrap().unwrap().failed);
        store.rsvp(A, "msg", "tentative", 11000).unwrap();
        store.remove_account(A).unwrap();
        assert!(reader.invitation(A, "msg").unwrap().is_none());
        assert!(!store.dispatch_rsvp(A, ME, false, 30000, |_| Err(ApiError::Auth)).unwrap());
    });
}
