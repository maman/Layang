//! History sync: replay `history.list` from the stored cursor into store batches,
//! and the per-account state machine that decides what to run next.

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

use crate::model::{AccountKey, HistoryChange, HistoryId, MessageMeta, SyncBatch};
use crate::store::StoreError;

/// Every network failure, by what the caller does about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    /// 401 after a refresh, or `invalid_grant`.
    Auth,
    /// 429, or 403 `rateLimitExceeded` / `userRateLimitExceeded`.
    Quota,
    NotFound,
    /// Any other 4xx.
    Permanent(u16),
    /// 5xx or a network failure.
    Transient,
}

impl ApiError {
    #[must_use]
    pub fn from_status(status: u16, reason: &str) -> ApiError {
        match status {
            401 => ApiError::Auth,
            429 => ApiError::Quota,
            403 if reason.contains("RateLimitExceeded") || reason.contains("rateLimitExceeded") => ApiError::Quota,
            404 => ApiError::NotFound,
            400..=499 => ApiError::Permanent(status),
            _ => ApiError::Transient,
        }
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Auth => f.write_str("authorization failed"),
            ApiError::Quota => f.write_str("quota exceeded"),
            ApiError::NotFound => f.write_str("not found"),
            ApiError::Permanent(s) => write!(f, "request rejected ({s})"),
            ApiError::Transient => f.write_str("temporary failure"),
        }
    }
}

#[derive(Debug)]
pub enum SyncError {
    /// `history.list` answered 404: the cursor is too old and the account needs a resync.
    CursorExpired,
    Api(ApiError),
    Decode(String),
    Store(StoreError),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncError::CursorExpired => f.write_str("history cursor expired"),
            SyncError::Api(e) => write!(f, "gmail: {e}"),
            SyncError::Decode(e) => write!(f, "unexpected response: {e}"),
            SyncError::Store(e) => write!(f, "store: {e}"),
        }
    }
}

impl std::error::Error for SyncError {}

/// One Gmail API call the sync loop needs. The transport turns it into an HTTP request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Profile,
    ThreadsList { label: String, max: u32 },
    ThreadGet { id: String },
    HistoryList { start: HistoryId, page_token: Option<String> },
    MessageGet { id: String },
}

/// Base of every Gmail API path.
pub const GMAIL_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me/";

const METADATA: &str = "format=metadata&metadataHeaders=From&metadataHeaders=Subject";

impl Request {
    /// Quota units the call costs.
    #[must_use]
    pub fn cost(&self) -> u32 {
        match self {
            Request::Profile => 1,
            Request::ThreadsList { .. } => 10,
            Request::ThreadGet { .. } => 40,
            Request::HistoryList { .. } => 2,
            Request::MessageGet { .. } => 20,
        }
    }

    /// Path and query under `https://gmail.googleapis.com/gmail/v1/users/me/`.
    #[must_use]
    pub fn path(&self) -> String {
        match self {
            Request::Profile => "profile?fields=historyId".to_owned(),
            Request::ThreadsList { label, max } => {
                format!("threads?labelIds={label}&maxResults={max}&fields=threads(id)")
            }
            Request::ThreadGet { id } => format!(
                "threads/{id}?{METADATA}&fields=messages(id,threadId,labelIds,snippet,internalDate,payload/headers)"
            ),
            Request::HistoryList { start, page_token } => {
                let mut p = format!(
                    "history?startHistoryId={start}&maxResults=500&historyTypes=messageAdded\
                     &historyTypes=messageDeleted&historyTypes=labelAdded&historyTypes=labelRemoved"
                );
                if let Some(t) = page_token {
                    p.push_str("&pageToken=");
                    p.push_str(t);
                }
                p
            }
            Request::MessageGet { id } => {
                format!("messages/{id}?{METADATA}&fields=id,threadId,labelIds,snippet,internalDate,payload/headers")
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryPage {
    #[serde(default)]
    history: Vec<HistoryRecord>,
    next_page_token: Option<String>,
    history_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryRecord {
    id: String,
    #[serde(default)]
    messages_added: Vec<MessageWrap>,
    #[serde(default)]
    messages_deleted: Vec<MessageWrap>,
    #[serde(default)]
    labels_added: Vec<LabelRecord>,
    #[serde(default)]
    labels_removed: Vec<LabelRecord>,
}

#[derive(Deserialize)]
struct MessageWrap {
    message: MessageRef,
}

#[derive(Deserialize)]
struct MessageRef {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LabelRecord {
    message: MessageRef,
    label_ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GmailMessage {
    id: String,
    thread_id: String,
    #[serde(default)]
    label_ids: Vec<String>,
    #[serde(default)]
    snippet: String,
    internal_date: String,
    #[serde(default)]
    payload: Payload,
}

#[derive(Deserialize, Default)]
struct Payload {
    #[serde(default)]
    headers: Vec<Header>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

fn decode<'a, T: Deserialize<'a>>(body: &'a str) -> Result<T, SyncError> {
    serde_json::from_str(body).map_err(|e| SyncError::Decode(e.to_string()))
}

fn parse_history_id(s: &str) -> Result<HistoryId, SyncError> {
    s.parse().map(HistoryId).map_err(|_| SyncError::Decode(format!("history id {s:?}")))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Profile {
    history_id: String,
}

#[derive(Deserialize)]
struct ThreadList {
    #[serde(default)]
    threads: Vec<ThreadRef>,
}

#[derive(Deserialize)]
struct ThreadRef {
    id: String,
}

#[derive(Deserialize)]
struct GmailThread {
    #[serde(default)]
    messages: Vec<GmailMessage>,
}

/// Parses a `messages.get` metadata response.
pub fn parse_message(body: &str) -> Result<MessageMeta, SyncError> {
    meta(decode(body)?)
}

fn meta(m: GmailMessage) -> Result<MessageMeta, SyncError> {
    let header = |name: &str| {
        m.payload.headers.iter().find(|h| h.name.eq_ignore_ascii_case(name)).map_or_default(|h| h.value.clone())
    };
    Ok(MessageMeta {
        internal_ts: m
            .internal_date
            .parse()
            .map_err(|_| SyncError::Decode(format!("internalDate {:?}", m.internal_date)))?,
        from: header("From"),
        subject: header("Subject"),
        gm_id: m.id,
        gm_thread_id: m.thread_id,
        snippet: m.snippet,
        labels: m.label_ids.into_iter().collect(),
    })
}

/// Fetches the newest `threads` Inbox threads for a new account (one-shot).
///
/// `getProfile` runs first, so its history id predates everything fetched after it, and
/// incremental sync from that cursor replays whatever arrives meanwhile. Messages reach the
/// store in batches of at most 100, each carrying that cursor. Returns it and the units spent.
pub fn bootstrap(
    account: AccountKey,
    threads: u32,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    emit: &mut impl FnMut(SyncBatch) -> Result<(), StoreError>,
) -> Result<(HistoryId, u32), SyncError> {
    let mut units = 0;
    let mut call = |req: Request| {
        units += req.cost();
        fetch(&req).map_err(SyncError::Api)
    };
    let profile: Profile = decode(&call(Request::Profile)?)?;
    let cursor = parse_history_id(&profile.history_id)?;
    let list: ThreadList =
        decode(&call(Request::ThreadsList { label: crate::model::INBOX.to_owned(), max: threads })?)?;
    let mut changes = Vec::new();
    for t in list.threads {
        let body = match call(Request::ThreadGet { id: t.id }) {
            Err(SyncError::Api(ApiError::NotFound)) => continue,
            other => other?,
        };
        let thread: GmailThread = decode(&body)?;
        for m in thread.messages {
            changes.push(HistoryChange::Added(meta(m)?));
        }
        if changes.len() >= 100 {
            emit(SyncBatch { account, changes: std::mem::take(&mut changes), cursor }).map_err(SyncError::Store)?;
        }
    }
    emit(SyncBatch { account, changes, cursor }).map_err(SyncError::Store)?;
    Ok((cursor, units))
}

/// Replays history after `cursor`, one store batch per history page (streaming).
///
/// `fetch` performs one call and returns the response body. `emit` hands a batch to the
/// store; each batch carries the cursor to save with it, so an interrupted run resumes
/// after the last committed page. Returns the final cursor and the units spent.
pub fn incremental(
    account: AccountKey,
    cursor: HistoryId,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    emit: &mut impl FnMut(SyncBatch) -> Result<(), StoreError>,
) -> Result<(HistoryId, u32), SyncError> {
    let mut units = 0;
    let mut page_token = None;
    let mut cursor = cursor;
    loop {
        let req = Request::HistoryList { start: cursor, page_token: page_token.take() };
        units += req.cost();
        let body = match fetch(&req) {
            Err(ApiError::NotFound) => return Err(SyncError::CursorExpired),
            other => other.map_err(SyncError::Api)?,
        };
        let page: HistoryPage = decode(&body)?;

        let mut fetched = BTreeSet::new();
        let mut changes = Vec::new();
        for record in &page.history {
            for added in &record.messages_added {
                let id = &added.message.id;
                if !fetched.insert(id.clone()) {
                    continue;
                }
                let req = Request::MessageGet { id: id.clone() };
                units += req.cost();
                match fetch(&req) {
                    Ok(body) => changes.push(HistoryChange::Added(parse_message(&body)?)),
                    // Deleted since the record was written; a later record says so too.
                    Err(ApiError::NotFound) => {}
                    Err(e) => return Err(SyncError::Api(e)),
                }
            }
            changes
                .extend(record.messages_deleted.iter().map(|d| HistoryChange::Deleted { gm_id: d.message.id.clone() }));
            changes.extend(record.labels_added.iter().map(|l| HistoryChange::LabelsAdded {
                gm_id: l.message.id.clone(),
                labels: l.label_ids.iter().cloned().collect(),
            }));
            changes.extend(record.labels_removed.iter().map(|l| HistoryChange::LabelsRemoved {
                gm_id: l.message.id.clone(),
                labels: l.label_ids.iter().cloned().collect(),
            }));
        }

        // Mid-replay, resume from the last record applied; at the end, from the mailbox's id.
        let next = match (&page.next_page_token, page.history.last()) {
            (None, _) => parse_history_id(&page.history_id)?,
            (Some(_), Some(last)) => parse_history_id(&last.id)?,
            (Some(_), None) => cursor,
        };
        // The next request restarts at `cursor` with the page token, so it must not move mid-replay.
        if page.next_page_token.is_none() {
            cursor = next;
        }
        emit(SyncBatch { account, changes, cursor: next }).map_err(SyncError::Store)?;
        match page.next_page_token {
            Some(t) => page_token = Some(t),
            None => return Ok((cursor, units)),
        }
    }
}

/// What a sync run does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Job {
    Bootstrap,
    Incremental,
    Resync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncState {
    Idle,
    Running { job: Job, attempt: u32 },
    Backoff { job: Job, attempt: u32 },
    AuthRequired { job: Job },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEvent {
    /// A poll timer, a push wake, focus, or network-up.
    Tick,
    Finished,
    CursorExpired,
    Failed(ApiError),
    SignedIn,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncAction {
    Run(Job),
    /// Arm the retry timer; its tick resumes the job.
    RetryAfterMs(u64),
    Nothing,
}

impl SyncState {
    /// A new account starts by bootstrapping.
    #[must_use]
    pub fn start() -> (SyncState, SyncAction) {
        (SyncState::Running { job: Job::Bootstrap, attempt: 0 }, SyncAction::Run(Job::Bootstrap))
    }
}

/// Backoff before retry `attempt` (1-based): 2 s doubling, capped at 5 min. The caller adds jitter.
#[must_use]
pub fn backoff_ms(attempt: u32) -> u64 {
    (2_000u64 << attempt.saturating_sub(1).min(8)).min(300_000)
}

/// The sync state machine. Pure: the sync thread performs the returned action.
#[must_use]
pub fn step(state: SyncState, event: SyncEvent) -> (SyncState, SyncAction) {
    use SyncState::{AuthRequired, Backoff, Idle, Running};
    match (state, event) {
        (Idle, SyncEvent::Tick) => (Running { job: Job::Incremental, attempt: 0 }, SyncAction::Run(Job::Incremental)),
        (Running { .. }, SyncEvent::CursorExpired) => {
            (Running { job: Job::Resync, attempt: 0 }, SyncAction::Run(Job::Resync))
        }
        (Running { job, attempt }, SyncEvent::Failed(ApiError::Transient | ApiError::Quota)) => {
            (Backoff { job, attempt: attempt + 1 }, SyncAction::RetryAfterMs(backoff_ms(attempt + 1)))
        }
        (Running { job, .. }, SyncEvent::Failed(ApiError::Auth)) => (AuthRequired { job }, SyncAction::Nothing),
        // A rejected request won't succeed on retry; the next tick starts over from the cursor.
        (Running { .. }, SyncEvent::Finished | SyncEvent::Failed(ApiError::NotFound | ApiError::Permanent(_))) => {
            (Idle, SyncAction::Nothing)
        }
        (Backoff { job, attempt }, SyncEvent::Tick) => (Running { job, attempt }, SyncAction::Run(job)),
        (AuthRequired { job }, SyncEvent::SignedIn) => (Running { job, attempt: 0 }, SyncAction::Run(job)),
        (state, _) => (state, SyncAction::Nothing),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_cursor_resyncs_and_transient_failures_back_off_then_resume_the_same_job() {
        let (s, a) = step(SyncState::Idle, SyncEvent::Tick);
        assert_eq!(a, SyncAction::Run(Job::Incremental));
        let (s, a) = step(s, SyncEvent::CursorExpired);
        assert_eq!(a, SyncAction::Run(Job::Resync));
        let (s, a) = step(s, SyncEvent::Failed(ApiError::Quota));
        assert_eq!(a, SyncAction::RetryAfterMs(2_000));
        let (s, _) = step(s, SyncEvent::Tick);
        let (s, a) = step(s, SyncEvent::Failed(ApiError::Transient));
        assert_eq!(a, SyncAction::RetryAfterMs(4_000));
        let (s, a) = step(s, SyncEvent::Tick);
        assert_eq!(a, SyncAction::Run(Job::Resync), "backoff resumes the resync, not an incremental run");
        let (s, _) = step(s, SyncEvent::Failed(ApiError::Auth));
        assert_eq!(step(s, SyncEvent::Tick).1, SyncAction::Nothing, "ticks don't run while signed out");
        assert_eq!(step(s, SyncEvent::SignedIn).1, SyncAction::Run(Job::Resync));
        assert_eq!(backoff_ms(30), 300_000);
    }

    #[test]
    fn status_codes_map_to_what_the_caller_does() {
        assert_eq!(ApiError::from_status(403, "userRateLimitExceeded"), ApiError::Quota);
        assert_eq!(ApiError::from_status(403, "insufficientPermissions"), ApiError::Permanent(403));
        assert_eq!(ApiError::from_status(503, ""), ApiError::Transient);
    }
}
