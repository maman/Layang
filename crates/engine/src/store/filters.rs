//! Gmail filter writes. Each op moves one filter towards a wanted state, present or
//! absent; Undo flips the wanted state, so a deleted filter is created again from
//! the resource saved with the op.
use rusqlite::{OptionalExtension, Transaction, params};

use super::{DONE, IN_FLIGHT, QUEUED, Result, Store, StoreError, StoreMsg, UNDO_WINDOW_MS, Writer};
use crate::model::{AccountKey, OpId};
use crate::sync::{ApiError, Request, SyncError};

/// One write the dispatcher sends to Gmail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterWrite {
    /// `spec` is the filter resource without its id, `{"criteria":…,"action":…}`.
    Create {
        spec: String,
    },
    Delete {
        id: String,
    },
}

impl FilterWrite {
    #[must_use]
    pub fn request(&self) -> Request {
        match self {
            FilterWrite::Create { spec } => Request::FilterCreate { spec: spec.clone() },
            FilterWrite::Delete { id } => Request::FilterDelete { id: id.clone() },
        }
    }
}

pub(super) enum Outcome {
    Created(String),
    Deleted,
    Retry,
    Rejected,
}

impl Store {
    /// Queues deleting the filter `id`, keeping `spec` so Undo can create it again.
    pub fn delete_filter(&self, account: AccountKey, id: &str, spec: &str) -> Result<OpId> {
        let (id, spec) = (Some(id.to_owned()), spec.to_owned());
        self.call(|reply| StoreMsg::Filter { account, id, spec, reply })
    }

    pub fn create_filter(&self, account: AccountKey, spec: &str) -> Result<OpId> {
        let spec = spec.to_owned();
        self.call(|reply| StoreMsg::Filter { account, id: None, spec, reply })
    }

    /// Sends the account's oldest queued filter write. `fetch` returns Gmail's
    /// response body: the created filter resource, or nothing for a delete.
    pub fn dispatch_filter(
        &self,
        account: AccountKey,
        now: i64,
        fetch: impl FnOnce(FilterWrite) -> std::result::Result<String, ApiError>,
    ) -> std::result::Result<Option<OpId>, SyncError> {
        let next = self.call(|reply| StoreMsg::TakeFilter { account, reply }).map_err(SyncError::Store)?;
        let Some((op_id, write)) = next else { return Ok(None) };
        let create = matches!(write, FilterWrite::Create { .. });
        let (result, error) = match fetch(write) {
            Ok(body) if create => match serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v["id"].as_str().map(str::to_owned))
            {
                Some(id) => (Outcome::Created(id), None),
                None => (Outcome::Retry, Some(ApiError::Transient)),
            },
            Ok(_) | Err(ApiError::NotFound) if !create => (Outcome::Deleted, None),
            Err(error @ ApiError::Transient) => (Outcome::Retry, Some(error)),
            Ok(_) => (Outcome::Rejected, None),
            Err(error) => (Outcome::Rejected, Some(error)),
        };
        self.call(|reply| StoreMsg::FilterResult { op_id, result, now, reply }).map_err(SyncError::Store)?;
        match error {
            Some(error) => Err(SyncError::Api(error)),
            None => Ok(Some(op_id)),
        }
    }
}

impl Writer {
    pub(super) fn filter_op(&mut self, account: AccountKey, id: Option<&str>, spec: &str) -> Result<OpId> {
        let tx = self.conn.transaction()?;
        let payload = if id.is_some() { "filter-delete" } else { "filter-create" };
        tx.execute(
            "INSERT INTO pending_op(account_key,payload,state,not_before,attempts) VALUES (?1,?2,?3,0,0)",
            params![account.0, payload, QUEUED],
        )?;
        let op = OpId(tx.last_insert_rowid());
        tx.execute(
            "INSERT INTO filter_op(op_id,gm_id,spec,present,wanted) VALUES (?1,?2,?3,?4,?5)",
            params![op.0, id, spec, id.is_some(), id.is_none()],
        )?;
        tx.commit()?;
        Ok(op)
    }

    pub(super) fn take_filter(&mut self, account: AccountKey) -> Result<Option<(OpId, FilterWrite)>> {
        let tx = self.conn.transaction()?;
        let next = tx
            .query_row(
                "SELECT op_id, payload, gm_id, spec FROM pending_op JOIN filter_op USING(op_id)
                 WHERE account_key=?1 AND state=?2 ORDER BY op_id LIMIT 1",
                params![account.0, QUEUED],
                |row| {
                    let write = if row.get::<_, String>(1)? == "filter-delete" {
                        FilterWrite::Delete { id: row.get(2)? }
                    } else {
                        FilterWrite::Create { spec: row.get(3)? }
                    };
                    Ok((OpId(row.get(0)?), write))
                },
            )
            .optional()?;
        if let Some((op, _)) = &next {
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
            Outcome::Rejected => drop(tx.execute("DELETE FROM pending_op WHERE op_id=?1", [op.0])?),
            Outcome::Created(id) => {
                tx.execute("UPDATE filter_op SET present=1, gm_id=?1 WHERE op_id=?2", params![id, op.0])?;
                advance(&tx, op, now)?;
            }
            Outcome::Deleted => {
                tx.execute("UPDATE filter_op SET present=0 WHERE op_id=?1", [op.0])?;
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
        let pending = state == IN_FLIGHT || advance(&tx, op, 0)?;
        tx.commit()?;
        Ok(pending.then_some(op))
    }
}

/// Queues the write that reaches the wanted state, or marks the op done. Returns
/// whether a write is still pending.
fn advance(tx: &Transaction<'_>, op: OpId, now: i64) -> Result<bool> {
    let reached: bool = tx.query_row("SELECT present=wanted FROM filter_op WHERE op_id=?1", [op.0], |r| r.get(0))?;
    if reached {
        tx.execute(
            "UPDATE pending_op SET state=?1, not_before=?2, attempts=0 WHERE op_id=?3",
            params![DONE, now, op.0],
        )?;
        tx.execute(
            "DELETE FROM pending_op WHERE state=?1 AND not_before<?2",
            params![DONE, now.saturating_sub(UNDO_WINDOW_MS)],
        )?;
        return Ok(false);
    }
    tx.execute(
        "UPDATE pending_op SET state=?1, attempts=0,
         payload=(SELECT CASE WHEN present THEN 'filter-delete' ELSE 'filter-create' END FROM filter_op WHERE op_id=?2)
         WHERE op_id=?2",
        params![QUEUED, op.0],
    )?;
    Ok(true)
}
