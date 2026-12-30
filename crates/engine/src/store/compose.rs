// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! One journal entry per composer. A save in flight can acknowledge an older
//! revision, but cannot replace more recent edits or cancel a queued send.
use std::io::Read;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mail_builder::{MessageBuilder, headers::address::Address};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;

use super::{AccountKey, IN_FLIGHT, QUEUED, Result, Store, StoreError, StoreMsg, Writer};
use crate::model::{INBOX, LabelChange, Labels};
use crate::sync::{ApiError, Request, SyncError};

const SAVED: i64 = 3;
pub(super) const UNCERTAIN: i64 = 4;

#[derive(Deserialize)]
struct Person {
    #[serde(default)]
    name: String,
    email: String,
}

impl Person {
    fn address(&self) -> std::result::Result<Address<'_>, &'static str> {
        // A chip must never expand into extra envelope recipients or headers.
        let Some((local, domain)) = self.email.split_once('@') else { return Err("Invalid address") };
        if local.is_empty()
            || domain.is_empty()
            || domain.contains('@')
            || self.name.contains(['\r', '\n'])
            || self.email.chars().any(|c| c.is_control() || c.is_whitespace() || "<>,;:\"()\\".contains(c))
        {
            return Err("Invalid address");
        }
        Ok(Address::new_address((!self.name.is_empty()).then_some(self.name.as_str()), self.email.as_str()))
    }
}

#[derive(Deserialize)]
struct Attachment {
    name: String,
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    from: Person,
    to: Vec<Person>,
    cc: Vec<Person>,
    bcc: Vec<Person>,
    subject: String,
    body: String,
    body_html: String,
    attachments: Vec<Attachment>,
    in_reply_to: String,
    references: String,
}

#[allow(missing_debug_implementations, reason = "private mail contents")]
pub struct Draft {
    account: AccountKey,
    key: String,
    action: &'static str,
    due: i64,
    raw: Vec<u8>,
}

impl Draft {
    pub fn prepare(
        account: AccountKey,
        key: String,
        mode: &str,
        due: i64,
        data: &str,
    ) -> std::result::Result<Self, &'static str> {
        let action = match mode {
            "save" => "save",
            "send" | "schedule" => "send",
            "sendAndArchive" => "sendAndArchive",
            "discard" => return Ok(Self { account, key, action: "discard", due: 0, raw: vec![] }),
            _ => return Err("Unknown compose action"),
        };
        let s: Snapshot = serde_json::from_str(data).map_err(|_| "Invalid draft")?;
        if [&s.subject, &s.in_reply_to, &s.references].iter().any(|h| h.contains(['\r', '\n'])) {
            return Err("Invalid message header");
        }
        if action != "save" && s.to.is_empty() && s.cc.is_empty() && s.bcc.is_empty() {
            return Err("Add a recipient");
        }
        let mut message =
            MessageBuilder::new().from(s.from.address()?).subject(s.subject).text_body(s.body).html_body(s.body_html);
        for (name, people) in [("To", &s.to), ("Cc", &s.cc), ("Bcc", &s.bcc)] {
            if !people.is_empty() {
                let items = people.iter().map(Person::address).collect::<std::result::Result<Vec<_>, _>>()?;
                message = message.header(name, Address::new_list(items));
            }
        }
        if !s.in_reply_to.is_empty() {
            message = message.in_reply_to(s.in_reply_to.trim_matches(['<', '>']));
        }
        if !s.references.is_empty() {
            message = message.references(mail_builder::headers::message_id::MessageId::new_list(
                s.references.split_whitespace().map(|r| r.trim_matches(['<', '>'])),
            ));
        }
        let mut remaining = 25 * 1024 * 1024;
        for a in s.attachments {
            let file = std::fs::File::open(a.path).map_err(|_| "Cannot open attachment")?;
            if !file.metadata().is_ok_and(|m| m.is_file()) || a.name.contains(['\r', '\n']) {
                return Err("Invalid attachment");
            }
            let mut bytes = Vec::new();
            file.take(remaining + 1).read_to_end(&mut bytes).map_err(|_| "Cannot read attachment")?;
            remaining = remaining.checked_sub(bytes.len() as u64).ok_or("Attachments exceed 25 MB")?;
            message = message.attachment("application/octet-stream", a.name, bytes);
        }
        let raw = message.write_to_vec().map_err(|_| "Cannot encode message")?;
        Ok(Self { account, key, action, due, raw })
    }
}

pub(super) struct Write {
    op: i64,
    revision: i64,
    action: String,
    id: Option<String>,
    raw: Vec<u8>,
}

impl Store {
    pub fn queue_compose(&self, draft: Draft) -> Result<()> {
        self.call(|reply| StoreMsg::Compose { draft, reply })
    }

    pub fn dispatch_compose(
        &self,
        account: AccountKey,
        now: i64,
        mut fetch: impl FnMut(&Request) -> std::result::Result<String, ApiError>,
    ) -> std::result::Result<bool, SyncError> {
        let Some(mut write) =
            self.call(|reply| StoreMsg::TakeOutgoing { account, now, reply }).map_err(SyncError::Store)?
        else {
            return Ok(false);
        };
        let id = write.id.clone();
        let raw = URL_SAFE_NO_PAD.encode(std::mem::take(&mut write.raw));
        let request = match write.action.as_str() {
            "save" => Request::SaveDraft { id, raw },
            "discard" => Request::DiscardDraft { id: id.unwrap_or_default() },
            _ => Request::Send { id, raw },
        };
        let result = match &request {
            Request::DiscardDraft { id } if id.is_empty() => Ok(String::new()),
            Request::DiscardDraft { .. } => match fetch(&request) {
                Ok(_) | Err(ApiError::NotFound) => Ok(String::new()),
                Err(e) => Err(e),
            },
            _ => fetch(&request),
        };
        let archive = write.action == "sendAndArchive";
        let response = result.as_ref().ok().and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok());
        let outcome = result.and_then(|_| {
            if write.action == "discard" {
                return Ok(String::new());
            }
            response
                .as_ref()
                .and_then(|r| r["id"].as_str())
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .ok_or(ApiError::Transient)
        });
        let error = outcome.as_ref().err().copied();
        self.call(|reply| StoreMsg::OutgoingResult { write, result: outcome, reply }).map_err(SyncError::Store)?;
        if let Some(e) = error {
            return Err(SyncError::Api(e));
        }
        if archive && let Some(id) = response.as_ref().and_then(|r| r["threadId"].as_str()) {
            fetch(&Request::ThreadModify {
                id: id.to_owned(),
                change: LabelChange { add: Labels::new(), remove: Labels::from([INBOX.into()]) },
            })
            .map_err(SyncError::Api)?;
        }
        Ok(true)
    }
}

impl Writer {
    pub(super) fn compose(&mut self, draft: &Draft) -> Result<()> {
        let tx = self.conn.transaction()?;
        if !tx.prepare_cached("SELECT 1 FROM account WHERE account_key=?")?.exists([draft.account.0])? {
            return Err(StoreError::UnknownAccount(draft.account));
        }
        let op = tx
            .query_row("SELECT op_id FROM outgoing WHERE local_id=?", [&draft.key], |r| r.get::<_, i64>(0))
            .optional()?;
        if let Some(op) = op {
            if tx.execute(
                "UPDATE pending_op SET payload=?1,not_before=?2,state=CASE WHEN state=?3 THEN state ELSE ?4 END
                WHERE op_id=?5 AND account_key=?6 AND payload='save' AND state<>?7",
                params![draft.action, draft.due, IN_FLIGHT, QUEUED, op, draft.account.0, UNCERTAIN],
            )? == 0
            {
                return Err(StoreError::AccountConflict);
            }
            tx.execute("UPDATE outgoing SET raw=?,revision=revision+1 WHERE op_id=?", params![draft.raw, op])?;
        } else if draft.action != "discard" {
            tx.execute(
                "INSERT INTO pending_op(account_key,payload,state,not_before,attempts) VALUES(?,?,?,?,0)",
                params![draft.account.0, draft.action, QUEUED, draft.due],
            )?;
            tx.execute(
                "INSERT INTO outgoing(op_id,local_id,raw,revision) VALUES(?,?,?,1)",
                params![tx.last_insert_rowid(), draft.key, draft.raw],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn take_outgoing(&mut self, account: AccountKey, now: i64) -> Result<Option<Write>> {
        let tx = self.conn.transaction()?;
        let write = tx
            .query_row(
                "SELECT op_id,revision,payload,gmail_id,raw FROM pending_op JOIN outgoing USING(op_id)
            WHERE account_key=? AND state=? AND not_before<=? ORDER BY op_id LIMIT 1",
                params![account.0, QUEUED, now],
                |r| Ok(Write { op: r.get(0)?, revision: r.get(1)?, action: r.get(2)?, id: r.get(3)?, raw: r.get(4)? }),
            )
            .optional()?;
        if let Some(w) = &write {
            tx.execute("UPDATE pending_op SET state=? WHERE op_id=?", params![IN_FLIGHT, w.op])?;
        }
        tx.commit()?;
        Ok(write)
    }

    pub(super) fn finish_outgoing(&mut self, w: &Write, result: std::result::Result<String, ApiError>) -> Result<()> {
        let tx = self.conn.transaction()?;
        match result {
            Ok(id) if w.action == "save" => {
                tx.execute("UPDATE outgoing SET gmail_id=? WHERE op_id=?", params![id, w.op])?;
                tx.execute("UPDATE pending_op SET state=CASE WHEN (SELECT revision FROM outgoing WHERE op_id=?1)=?2 THEN ?3 ELSE ?4 END WHERE op_id=?1",params![w.op,w.revision,SAVED,QUEUED])?;
            }
            Ok(_) => {
                tx.execute("DELETE FROM pending_op WHERE op_id=?", [w.op])?;
            }
            Err(e) => {
                let state = match e {
                    ApiError::Transient if w.action.starts_with("send") || w.id.is_none() => UNCERTAIN,
                    ApiError::Permanent(_) | ApiError::NotFound => SAVED,
                    _ => QUEUED,
                };
                tx.execute("UPDATE pending_op SET state=?,attempts=attempts+1 WHERE op_id=?", params![state, w.op])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}
