// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! A transfer owns one journal id. Each account dispatches only its own leg.
use rusqlite::{OptionalExtension, Transaction, params};

use super::{DONE, IN_FLIGHT, QUEUED, Result, Store, StoreError, StoreMsg, UNDO_WINDOW_MS, Writer};
use crate::model::{AccountKey, OpId};
use crate::sync::{ApiError, SyncError};

/// MIME snapshots before and after changing the sender and signature.
#[allow(missing_debug_implementations, reason = "draft contents are private")]
pub struct DraftTransfer {
    pub source: AccountKey,
    pub source_id: String,
    pub destination: AccountKey,
    pub original: Vec<u8>,
    pub replacement: Vec<u8>,
}

#[allow(missing_debug_implementations, reason = "draft contents are private")]
pub enum DraftWrite {
    Create {
        raw: Vec<u8>,
    },
    /// Find a copy after a lost create response. Never issue another POST here.
    FindCreated {
        raw: Vec<u8>,
    },
    Delete {
        id: String,
    },
}

pub(super) enum Outcome {
    Created(String),
    Deleted,
    Uncertain,
    Rejected,
}

impl Store {
    pub fn transfer_draft(&self, draft: DraftTransfer) -> Result<OpId> {
        self.call(|reply| StoreMsg::Transfer { draft, reply })
    }

    /// Dispatch one leg outside the writer thread. Create returns Gmail's draft ID,
    /// not the nested message ID. Delete returns an empty response.
    pub fn dispatch_draft(
        &self,
        account: AccountKey,
        now: i64,
        fetch: impl FnOnce(DraftWrite) -> std::result::Result<String, ApiError>,
    ) -> std::result::Result<Option<OpId>, SyncError> {
        let next = self.call(|reply| StoreMsg::TakeDraft { account, reply }).map_err(SyncError::Store)?;
        let Some((op_id, write)) = next else { return Ok(None) };
        let finding = matches!(write, DraftWrite::FindCreated { .. });
        let create = !matches!(write, DraftWrite::Delete { .. });
        let outcome = match (create, fetch(write)) {
            (false, Ok(_) | Err(ApiError::NotFound)) => Outcome::Deleted,
            (true, Ok(id)) if !id.is_empty() => Outcome::Created(id),
            (true, Ok(_)) | (_, Err(ApiError::Transient)) => {
                self.call(|reply| StoreMsg::DraftResult { op_id, result: Outcome::Uncertain, now, reply })
                    .map_err(SyncError::Store)?;
                return Err(SyncError::Api(ApiError::Transient));
            }
            (_, Err(error)) => {
                let result =
                    if finding && error != ApiError::NotFound { Outcome::Uncertain } else { Outcome::Rejected };
                self.call(|reply| StoreMsg::DraftResult { op_id, result, now, reply }).map_err(SyncError::Store)?;
                return Err(SyncError::Api(error));
            }
        };
        self.call(|reply| StoreMsg::DraftResult { op_id, result: outcome, now, reply }).map_err(SyncError::Store)?;
        Ok(Some(op_id))
    }
}

impl Writer {
    pub(super) fn transfer(&mut self, draft: &DraftTransfer) -> Result<OpId> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO pending_op(account_key,payload,state,not_before,attempts) VALUES (?1,'draft-create',?2,0,0)",
            params![draft.destination.0, QUEUED],
        )?;
        let op = OpId(tx.last_insert_rowid());
        tx.execute(
            "INSERT INTO draft_transfer(op_id,src,dst,src_id,src_raw,dst_raw) VALUES (?1,?2,?3,?4,?5,?6)",
            params![op.0, draft.source.0, draft.destination.0, draft.source_id, draft.original, draft.replacement],
        )?;
        tx.commit()?;
        Ok(op)
    }

    pub(super) fn take_draft(&mut self, account: AccountKey) -> Result<Option<(OpId, DraftWrite)>> {
        let tx = self.conn.transaction()?;
        let next = tx
            .query_row(
                "SELECT op_id, payload, CASE WHEN src=account_key THEN src_raw ELSE dst_raw END,
                    CASE WHEN src=account_key THEN src_id ELSE dst_id END
             FROM pending_op JOIN draft_transfer USING(op_id)
             WHERE account_key=?1 AND state=?2 ORDER BY op_id LIMIT 1",
                params![account.0, QUEUED],
                |row| {
                    let write = match row.get::<_, String>(1)?.as_str() {
                        "draft-create" => DraftWrite::Create { raw: row.get(2)? },
                        "draft-find" => DraftWrite::FindCreated { raw: row.get(2)? },
                        _ => DraftWrite::Delete { id: row.get(3)? },
                    };
                    Ok((OpId(row.get(0)?), write))
                },
            )
            .optional()?;
        if let Some((op, _)) = &next {
            // Persist the safe recovery step before handing the request to the network.
            tx.execute(
                "UPDATE pending_op SET state=?1, payload=CASE WHEN payload='draft-create'
                        THEN 'draft-find' ELSE payload END WHERE op_id=?2",
                params![IN_FLIGHT, op.0],
            )?;
        }
        tx.commit()?;
        Ok(next)
    }

    pub(super) fn draft_result(&mut self, op: OpId, result: Outcome, now: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        if matches!(result, Outcome::Uncertain)
            || (matches!(result, Outcome::Rejected)
                && tx.query_row(
                    "SELECT attempts>0 AND payload='draft-delete' FROM pending_op WHERE op_id=?1",
                    [op.0],
                    |r| r.get::<_, bool>(0),
                )?)
        {
            tx.execute("UPDATE pending_op SET state=?1, attempts=attempts+1 WHERE op_id=?2", params![QUEUED, op.0])?;
            tx.commit()?;
            return Ok(());
        }
        if !matches!(result, Outcome::Rejected) {
            let id = match result {
                Outcome::Created(id) => Some(id),
                _ => None,
            };
            tx.execute(
                "UPDATE draft_transfer SET src_id=CASE WHEN src=account_key THEN ?1 ELSE src_id END,
                 dst_id=CASE WHEN dst=account_key THEN ?1 ELSE dst_id END
                 FROM pending_op p WHERE draft_transfer.op_id=p.op_id AND p.op_id=?2",
                params![id, op.0],
            )?;
        }
        advance(&tx, op, now)?;
        tx.commit()?;
        Ok(())
    }

    pub(super) fn undo_transfer(&mut self, op: OpId, state: i64) -> Result<Option<OpId>> {
        let tx = self.conn.transaction()?;
        if tx.execute("UPDATE draft_transfer SET reversing=1 WHERE op_id=?1 AND reversing=0", [op.0])? == 0 {
            return Err(StoreError::UnknownOp(op));
        }
        // An in-flight reply still belongs to the original account. Its commit
        // will observe the new direction and choose the compensating write.
        let uncertain: bool = tx.query_row("SELECT attempts>0 FROM pending_op WHERE op_id=?1", [op.0], |r| r.get(0))?;
        let pending = state == IN_FLIGHT || uncertain || advance(&tx, op, 0)?;
        tx.commit()?;
        Ok(pending.then_some(op))
    }
}

/// Ensure the desired copy exists before removing the other one, in either direction.
fn advance(tx: &Transaction<'_>, op: OpId, now: i64) -> Result<bool> {
    let (mut src, mut dst, mut original, mut copy, reversing) = tx.query_row(
        "SELECT src,dst,src_id IS NOT NULL,dst_id IS NOT NULL,reversing FROM draft_transfer WHERE op_id=?1",
        [op.0],
        |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, bool>(4)?,
            ))
        },
    )?;
    if reversing {
        std::mem::swap(&mut src, &mut dst);
        std::mem::swap(&mut original, &mut copy);
    }
    if copy && !original {
        if reversing {
            tx.execute("DELETE FROM pending_op WHERE op_id=?1", [op.0])?;
        } else {
            tx.execute(
                "UPDATE pending_op SET state=?1, not_before=?2, attempts=0 WHERE op_id=?3",
                params![DONE, now, op.0],
            )?;
            tx.execute(
                "DELETE FROM pending_op WHERE state=?1 AND not_before<?2",
                params![DONE, now.saturating_sub(UNDO_WINDOW_MS)],
            )?;
        }
        return Ok(false);
    }
    let (account, action) = if copy { (src, "draft-delete") } else { (dst, "draft-create") };
    tx.execute(
        "UPDATE pending_op SET state=?1,account_key=?2,payload=?3,attempts=0 WHERE op_id=?4",
        params![QUEUED, account, action, op.0],
    )?;
    Ok(true)
}
