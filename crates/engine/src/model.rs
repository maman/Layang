// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Domain shapes shared by the store, sync, and the UI bridge.

use std::collections::BTreeSet;
use std::fmt;

/// Local key of a signed-in account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AccountKey(pub i64);

/// Local key of a Gmail thread, unique across accounts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThreadKey(pub i64);

/// Journal entry id of a pending write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpId(pub i64);

/// Gmail's monotonically increasing mailbox version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistoryId(pub u64);

/// A set of Gmail label ids, kept sorted so it stores deterministically.
pub type Labels = BTreeSet<String>;

pub const INBOX: &str = "INBOX";
pub const UNREAD: &str = "UNREAD";
pub const STARRED: &str = "STARRED";
pub const CATEGORY_PERSONAL: &str = "CATEGORY_PERSONAL";

/// The views whose counts the store keeps live.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum View {
    Inbox,
    Primary,
    Snoozed,
}

impl View {
    pub const ALL: [View; 3] = [View::Inbox, View::Primary, View::Snoozed];

    /// The `thread_label.label_id` this view reads.
    #[must_use]
    pub fn label_id(self) -> &'static str {
        match self {
            View::Inbox => INBOX,
            View::Primary => "~primary",
            View::Snoozed => "~snoozed",
        }
    }

    #[must_use]
    pub fn from_label_id(id: &str) -> Option<View> {
        View::ALL.into_iter().find(|v| v.label_id() == id)
    }
}

/// What the user asked for on one thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Archive,
    MoveToInbox,
    MarkRead,
    MarkUnread,
    Star,
    Unstar,
    /// Edit Gmail label ids, not local virtual labels.
    Labels(LabelChange),
    /// Local only: Gmail keeps the thread in INBOX.
    Snooze {
        wake_ts: i64,
    },
    Unsnooze,
}

impl Intent {
    /// The Gmail label change this intent journals, or `None` for local-only intents.
    #[must_use]
    pub fn label_change(&self) -> Option<LabelChange> {
        let change = |add: &[&str], remove: &[&str]| LabelChange {
            add: add.iter().map(|s| (*s).to_owned()).collect(),
            remove: remove.iter().map(|s| (*s).to_owned()).collect(),
        };
        match self {
            Intent::Archive => Some(change(&[], &[INBOX])),
            Intent::MoveToInbox => Some(change(&[INBOX], &[])),
            Intent::MarkRead => Some(change(&[], &[UNREAD])),
            Intent::MarkUnread => Some(change(&[UNREAD], &[])),
            Intent::Star => Some(change(&[STARRED], &[])),
            Intent::Unstar => Some(change(&[], &[STARRED])),
            Intent::Labels(change) => Some(change.clone()),
            Intent::Snooze { .. } | Intent::Unsnooze => None,
        }
    }
}

/// Labels added and removed by one journaled write.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LabelChange {
    pub add: Labels,
    pub remove: Labels,
}

impl LabelChange {
    #[must_use]
    pub fn inverse(&self) -> LabelChange {
        LabelChange { add: self.remove.clone(), remove: self.add.clone() }
    }

    pub fn apply(&self, labels: &mut Labels) {
        for l in &self.remove {
            labels.remove(l);
        }
        labels.extend(self.add.iter().cloned());
    }
}

/// Why a count or row changed, so the UI can tell the user's own action from sync.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cause {
    LocalOp {
        op_id: Option<OpId>,
        intent: Intent,
    },
    /// The user undid this op.
    Undo {
        op_id: OpId,
    },
    Sync,
}

/// One change from `history.list`, in history order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryChange {
    /// A new message with its metadata, fetched after the record arrived.
    Added(Box<MessageMeta>),
    Deleted {
        gm_id: String,
    },
    LabelsAdded {
        gm_id: String,
        labels: Labels,
    },
    LabelsRemoved {
        gm_id: String,
        labels: Labels,
    },
}

/// Changes the store applies in one transaction, with the cursor to store after them,
/// or `None` to keep the stored cursor (resync batches before the last).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncBatch {
    pub account: AccountKey,
    pub changes: Vec<HistoryChange>,
    pub cursor: Option<HistoryId>,
}

/// A fetched message body, compressed and ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyRow {
    pub gm_id: String,
    /// Sanitized HTML, zstd-compressed.
    pub html_z: Option<Vec<u8>>,
    /// Plain text, zstd-compressed.
    pub text_z: Vec<u8>,
    /// The text the search index gets for the body column.
    pub index_text: String,
    pub attachments: Vec<AttachmentMeta>,
    pub invitation: Option<crate::store::calendar::Invitation>,
}

/// An attachment or inline part, without its data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentMeta {
    pub part_id: String,
    pub gm_att_id: String,
    pub name: String,
    pub mime: String,
    pub size: i64,
    /// `Content-ID` without angle brackets, for `cid:` references.
    pub content_id: Option<String>,
}

/// A journaled write the dispatcher should send to Gmail now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueOp {
    pub op_id: OpId,
    pub account: AccountKey,
    pub gm_thread_id: String,
    pub change: LabelChange,
    /// Earlier failed attempts, for the backoff.
    pub attempts: u32,
}

/// What Gmail said about a dispatched op.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpOutcome {
    Done,
    /// `NotFound` or `Permanent`: drop the op and show server state.
    Dropped,
    /// `Transient`, `Quota`, or `Auth`: queue again, not before this time.
    Retry {
        not_before: i64,
    },
}

/// What the store tells the GUI after a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreEvent {
    CountsChanged {
        counts: Vec<ViewCount>,
        cause: Cause,
    },
    /// A local op emptied a fully cached view; `account` is `None` for All Accounts.
    ViewEmptied {
        account: Option<AccountKey>,
        view: View,
        op_id: Option<OpId>,
    },
}

/// Live count of one view of one account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ViewCount {
    pub account: AccountKey,
    pub view: View,
    pub threads: i64,
    pub unread: i64,
    /// True once the view is fully cached, so zero really means empty.
    pub complete: bool,
}

/// Message metadata as the list and the store need it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageMeta {
    pub gm_id: String,
    pub gm_thread_id: String,
    /// Gmail `internalDate`, milliseconds since the epoch.
    pub internal_ts: i64,
    pub from: String,
    pub to: String,
    pub cc: String,
    pub bcc: String,
    pub list_id: String,
    pub delivered_to: String,
    pub rfc822_id: String,
    pub size_estimate: i64,
    pub mailing_list: bool,
    pub failed_sender_domain: Option<String>,
    pub subject: String,
    pub snippet: String,
    pub labels: Labels,
}

/// One row of a thread list page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadRow {
    pub thread: ThreadKey,
    /// The view's `sort_ts`: newest message carrying the label, or the wake time.
    pub time: i64,
    pub subject: String,
    pub participants: String,
    pub snippet: String,
    pub msg_count: i64,
    pub unread: bool,
    pub woken: bool,
}

/// Keyset position after the last row of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageCursor {
    pub sort_ts: i64,
    pub thread: ThreadKey,
}

impl ThreadRow {
    #[must_use]
    pub fn cursor(&self) -> PageCursor {
        PageCursor { sort_ts: self.time, thread: self.thread }
    }
}

impl fmt::Display for HistoryId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
