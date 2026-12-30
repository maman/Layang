// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Settings journal. A replacement and its original share one Undo handle.
use rusqlite::{OptionalExtension, Transaction, params};
use serde_json::{Value, json};

use super::{DONE, IN_FLIGHT, QUEUED, Result, Store, StoreError, StoreMsg, UNDO_WINDOW_MS, Writer};
use crate::model::{AccountKey, OpId};
use crate::sync::{ApiError, Request, SyncError};

pub(super) enum Change {
    Create(String),
    Delete(String, String),
    Replace { id: String, original: String, spec: String },
    Signature { email: String, original: String, html: String },
}

/// One step the dispatcher sends to Gmail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterWrite {
    /// `spec` is the filter resource without its id, `{"criteria":…,"action":…}`.
    Create {
        spec: String,
    },
    Delete {
        id: String,
    },
    Signature {
        email: String,
        html: String,
    },
    List,
}

impl FilterWrite {
    #[must_use]
    pub fn request(&self) -> Request {
        match self {
            FilterWrite::Create { spec } => Request::FilterCreate { spec: spec.clone() },
            FilterWrite::Delete { id } => Request::FilterDelete { id: id.clone() },
            FilterWrite::Signature { email, html } => {
                Request::SignaturePatch { email: email.clone(), html: html.clone() }
            }
            FilterWrite::List => Request::FiltersList,
        }
    }
}

pub(super) enum Outcome {
    Created(String),
    Applied,
    Retry,
    Rejected,
}

impl Store {
    /// Queues deleting the filter `id`, keeping `spec` so Undo can create it again.
    pub fn delete_filter(&self, account: AccountKey, id: &str, spec: &str) -> Result<OpId> {
        self.queue_setting(account, Change::Delete(id.into(), spec.into()))
    }

    pub fn create_filter(&self, account: AccountKey, spec: &str) -> Result<OpId> {
        self.queue_setting(account, Change::Create(spec.into()))
    }

    pub fn edit_filter(&self, account: AccountKey, id: &str, original: &str, spec: &str) -> Result<OpId> {
        self.queue_setting(account, Change::Replace { id: id.into(), original: original.into(), spec: spec.into() })
    }

    pub fn edit_signature(&self, account: AccountKey, email: &str, original: &str, html: &str) -> Result<OpId> {
        self.queue_setting(
            account,
            Change::Signature { email: email.into(), original: original.into(), html: html.into() },
        )
    }

    fn queue_setting(&self, account: AccountKey, change: Change) -> Result<OpId> {
        self.call(|reply| StoreMsg::Filter { account, change, reply })
    }

    /// Sends the account's oldest queued filter write. `fetch` returns Gmail's
    /// response body: the created filter resource, or nothing for a delete.
    pub fn dispatch_filter(
        &self,
        account: AccountKey,
        now: i64,
        mut fetch: impl FnMut(FilterWrite) -> std::result::Result<String, ApiError>,
    ) -> std::result::Result<Option<OpId>, SyncError> {
        let next = self.call(|reply| StoreMsg::TakeFilter { account, reply }).map_err(SyncError::Store)?;
        let Some((op_id, write, retry)) = next else { return Ok(None) };
        let create = matches!(write, FilterWrite::Create { .. });
        let delete = matches!(write, FilterWrite::Delete { .. });
        // A POST may have committed before the connection dropped. Do not send it twice.
        let response = if let FilterWrite::Create { spec } = &write
            && retry
        {
            fetch(FilterWrite::List).and_then(|body| {
                let data: Value = serde_json::from_str(&body).map_err(|_| ApiError::Transient)?;
                let wanted: Value = serde_json::from_str(spec).map_err(|_| ApiError::Permanent(400))?;
                // Gmail has no idempotency key. Even a unique matching rule may predate
                // this op, so never adopt its ID for a subsequent destructive Undo.
                let exists = data["filter"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|row| row["criteria"] == wanted["criteria"] && row["action"] == wanted["action"]);
                if exists { Err(ApiError::Permanent(409)) } else { fetch(write.clone()) }
            })
        } else {
            fetch(write)
        };
        let (result, error) = match response {
            Ok(body) if create => match serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v["id"].as_str().filter(|s| !s.is_empty()).map(str::to_owned))
            {
                Some(id) => (Outcome::Created(id), None),
                None => (Outcome::Retry, Some(ApiError::Transient)),
            },
            Ok(_) => (Outcome::Applied, None),
            Err(ApiError::NotFound) if delete => (Outcome::Applied, None),
            Err(error @ (ApiError::Permanent(_) | ApiError::NotFound)) => (Outcome::Rejected, Some(error)),
            Err(error) => (Outcome::Retry, Some(error)),
        };
        self.call(|reply| StoreMsg::FilterResult { op_id, result, now, reply }).map_err(SyncError::Store)?;
        match error {
            Some(error) => Err(SyncError::Api(error)),
            None => Ok(Some(op_id)),
        }
    }
}

impl Writer {
    pub(super) fn filter_op(&mut self, account: AccountKey, change: Change) -> Result<OpId> {
        let tx = self.conn.transaction()?;
        let (id, spec, original_id, original, email) = match change {
            Change::Create(spec) => (None, spec, None, None, None),
            Change::Delete(id, spec) => (Some(id), spec, None, None, None),
            Change::Replace { id, original, spec } => (None, spec, Some(id), Some(original), None),
            Change::Signature { email, original, html } => (None, html, None, Some(original), Some(email)),
        };
        let payload = if email.is_some() {
            "filter-signature"
        } else if id.is_some() {
            "filter-delete"
        } else {
            "filter-create"
        };
        tx.execute(
            "INSERT INTO pending_op(account_key,payload,state,not_before,attempts) VALUES (?1,?2,?3,0,0)",
            params![account.0, payload, QUEUED],
        )?;
        let op = OpId(tx.last_insert_rowid());
        tx.execute(
            "INSERT INTO filter_op(op_id,gm_id,spec,present,wanted,original_id,original,email) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
            params![op.0, id, spec, id.is_some(), id.is_none(), original_id, original, email],
        )?;
        tx.commit()?;
        Ok(op)
    }

    pub(super) fn take_filter(&mut self, account: AccountKey) -> Result<Option<(OpId, FilterWrite, bool)>> {
        let tx = self.conn.transaction()?;
        let next = tx
            .query_row(
                "SELECT op_id, payload, gm_id, spec, original_id, original, email, attempts FROM pending_op JOIN filter_op USING(op_id)
                 WHERE account_key=?1 AND state=?2 ORDER BY op_id LIMIT 1",
                params![account.0, QUEUED],
                |row| {
                    let write = match row.get::<_, String>(1)?.as_str() {
                        "filter-delete" => FilterWrite::Delete { id: row.get(2)? },
                        "filter-retire" => FilterWrite::Delete { id: row.get(4)? },
                        "filter-restore" => FilterWrite::Create { spec: row.get(5)? },
                        "filter-signature" => FilterWrite::Signature { email: row.get(6)?, html: row.get(3)? },
                        "filter-revert" => FilterWrite::Signature { email: row.get(6)?, html: row.get(5)? },
                        "filter-create" => FilterWrite::Create { spec: row.get(3)? },
                        _ => return Err(rusqlite::Error::InvalidQuery),
                    };
                    Ok((OpId(row.get(0)?), write, row.get::<_, i64>(7)? > 0))
                },
            )
            .optional()?;
        if let Some((op, ..)) = &next {
            tx.execute("UPDATE pending_op SET state=?1 WHERE op_id=?2", params![IN_FLIGHT, op.0])?;
        }
        tx.commit()?;
        Ok(next)
    }

    pub(super) fn filter_result(&mut self, op: OpId, result: Outcome, now: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        match result {
            Outcome::Retry => {
                tx.execute(
                    "UPDATE pending_op SET state=?1, attempts=attempts+1 WHERE op_id=?2",
                    params![QUEUED, op.0],
                )?;
            }
            Outcome::Rejected => {
                // If Gmail refused to retire the old filter, keep both visible and undoable.
                tx.execute(
                    "UPDATE pending_op SET state=?1,not_before=?2,attempts=0 WHERE op_id=?3",
                    params![DONE, now, op.0],
                )?;
                tx.execute("DELETE FROM pending_op WHERE op_id=?1 AND payload!='filter-retire'", [op.0])?;
            }
            Outcome::Created(_) | Outcome::Applied => {
                let id = if let Outcome::Created(id) = result { Some(id) } else { None };
                cache_step(&tx, op, id.as_deref())?;
                tx.execute(
                    "UPDATE filter_op SET
                    original_id=CASE WHEN payload IN ('filter-restore','filter-retire') THEN ?1 ELSE original_id END,
                    gm_id=CASE WHEN payload='filter-create' THEN ?1 ELSE gm_id END,
                    present=CASE WHEN payload IN ('filter-create','filter-signature') THEN 1
                                 WHEN payload IN ('filter-delete','filter-revert') THEN 0 ELSE present END
                    FROM pending_op p WHERE filter_op.op_id=p.op_id AND p.op_id=?2",
                    params![id, op.0],
                )?;
                advance(&tx, op, now)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub(super) fn undo_filter(&mut self, op: OpId, state: i64) -> Result<Option<OpId>> {
        let tx = self.conn.transaction()?;
        if tx.execute("UPDATE filter_op SET wanted=1-wanted, undone=1 WHERE op_id=?1 AND undone=0", [op.0])? == 0 {
            return Err(StoreError::UnknownOp(op));
        }
        // A reply still in flight records what Gmail did, then advances towards the new wanted state.
        let uncertain: bool = tx.query_row("SELECT attempts>0 FROM pending_op WHERE op_id=?1", [op.0], |r| r.get(0))?;
        let pending = state == IN_FLIGHT || uncertain || advance(&tx, op, 0)?;
        tx.commit()?;
        Ok(pending.then_some(op))
    }
}

// Record each acknowledged step even when the subsequent directory refresh fails.
fn cache_step(tx: &Transaction<'_>, op: OpId, id: Option<&str>) -> Result<()> {
    let (key, target, value, signature): (String, Option<String>, String, bool) = tx.query_row(
        "SELECT (CASE WHEN account_key=1 THEN '' ELSE account_key||':' END)||
            (CASE WHEN email IS NULL THEN 'filters' ELSE 'sendAs' END),
            CASE WHEN email IS NOT NULL THEN email WHEN payload='filter-retire' THEN original_id ELSE gm_id END,
            CASE WHEN payload IN ('filter-restore','filter-revert') THEN original ELSE spec END,email IS NOT NULL
         FROM pending_op JOIN filter_op USING(op_id) WHERE op_id=?1",
        [op.0],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let raw: Option<String> =
        tx.query_row("SELECT value FROM setting WHERE key=?1", [&key], |r| r.get(0)).optional()?;
    let mut items: Vec<Value> =
        serde_json::from_str(raw.as_deref().unwrap_or("[]")).map_err(|_| StoreError::InvalidSetting)?;
    if signature {
        if let Some(alias) = items.iter_mut().find(|a| a["email"].as_str() == target.as_deref()) {
            alias["signature"] = Value::String(value);
        }
    } else if let Some(id) = id {
        items.retain(|f| f["id"] != id);
        let mut filter: Value = serde_json::from_str(&value).map_err(|_| StoreError::InvalidSetting)?;
        filter["id"] = json!(id);
        items.push(filter);
    } else {
        items.retain(|f| f["id"].as_str() != target.as_deref());
    }
    tx.execute("INSERT OR REPLACE INTO setting(key,value) VALUES(?1,?2)", params![key, json!(items).to_string()])?;
    Ok(())
}

impl super::Reader {
    /// Project queued edits over the last Gmail snapshot, including after a restart.
    pub fn settings_rows(&self, account: AccountKey, key: &str) -> Result<Vec<Value>> {
        let scoped = if account.0 == 1 { key.to_owned() } else { format!("{}:{key}", account.0) };
        let mut items: Vec<Value> =
            serde_json::from_str(self.setting(&scoped)?.as_deref().unwrap_or("[]")).unwrap_or_default();
        if !matches!(key, "filters" | "sendAs") {
            return Ok(items);
        }
        let mut stmt = self.conn.prepare(
            "SELECT op_id,email,gm_id,original_id,wanted,
                    CASE WHEN wanted THEN spec ELSE coalesce(original,spec) END,original IS NOT NULL
             FROM pending_op JOIN filter_op USING(op_id)
             WHERE account_key=?1 AND state!=?2 AND (email IS NOT NULL)=?3 ORDER BY op_id",
        )?;
        let mut rows = stmt.query(params![account.0, DONE, key == "sendAs"])?;
        while let Some(row) = rows.next()? {
            let value: String = row.get(5)?;
            if let Some(email) = row.get::<_, Option<String>>(1)? {
                if let Some(alias) = items.iter_mut().find(|a| a["email"] == email) {
                    alias["signature"] = Value::String(value);
                    alias["pending"] = Value::Bool(true);
                }
                continue;
            }
            let ids = [row.get::<_, Option<String>>(2)?, row.get(3)?];
            items.retain(|f| !ids.iter().flatten().any(|id| f["id"] == *id));
            if row.get::<_, bool>(4)? || row.get::<_, bool>(6)? {
                let mut filter: Value = serde_json::from_str(&value).map_err(|_| StoreError::InvalidSetting)?;
                filter["id"] = json!(format!("pending-{}", row.get::<_, i64>(0)?));
                filter["pending"] = json!(true);
                items.push(filter);
            }
        }
        Ok(items)
    }
}

/// Queues the write that reaches the wanted state, or marks the op done. Returns
/// whether a write is still pending.
fn advance(tx: &Transaction<'_>, op: OpId, now: i64) -> Result<bool> {
    let next: Option<String> = tx.query_row("SELECT CASE
        WHEN email IS NOT NULL THEN CASE WHEN present!=wanted THEN CASE WHEN wanted THEN 'filter-signature' ELSE 'filter-revert' END END
        WHEN wanted AND NOT present THEN 'filter-create'
        WHEN wanted AND original_id IS NOT NULL THEN 'filter-retire'
        WHEN NOT wanted AND original IS NOT NULL AND original_id IS NULL THEN 'filter-restore'
        WHEN NOT wanted AND present THEN 'filter-delete' END FROM filter_op WHERE op_id=?1", [op.0], |r| r.get(0))?;
    let Some(next) = next else {
        tx.execute(
            "UPDATE pending_op SET state=?1, not_before=?2, attempts=0 WHERE op_id=?3",
            params![DONE, now, op.0],
        )?;
        tx.execute(
            "DELETE FROM pending_op WHERE state=?1 AND not_before<?2",
            params![DONE, now.saturating_sub(UNDO_WINDOW_MS)],
        )?;
        return Ok(false);
    };
    tx.execute("UPDATE pending_op SET state=?1, attempts=0,payload=?3 WHERE op_id=?2", params![QUEUED, op.0, next])?;
    Ok(true)
}
