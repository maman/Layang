// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! History sync: replay `history.list` from the stored cursor into store batches,
//! and the per-account state machine that decides what to run next.

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

use crate::model::{AccountKey, DueOp, HistoryChange, HistoryId, LabelChange, MessageMeta, OpOutcome, SyncBatch};
use crate::store::StoreError;

/// Every network failure, by what the caller does about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApiError {
    /// 401 after a refresh, or `invalid_grant`.
    Auth,
    /// The desktop is locked or preparing for sleep.
    DesktopInactive,
    PortalMissing,
    KeyringUnavailable,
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
            ApiError::DesktopInactive => f.write_str("desktop is locked or asleep"),
            ApiError::PortalMissing => f.write_str("the Secret portal is unavailable"),
            ApiError::KeyringUnavailable => f.write_str("could not access the keyring"),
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
    UnverifiedForwardingAddress,
    Api(ApiError),
    Decode(String),
    Store(StoreError),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SyncError::CursorExpired => f.write_str("history cursor expired"),
            SyncError::UnverifiedForwardingAddress => f.write_str("verify this forwarding address in Gmail first"),
            SyncError::Api(e) => write!(f, "gmail: {e}"),
            SyncError::Decode(e) => write!(f, "unexpected response: {e}"),
            SyncError::Store(e) => write!(f, "store: {e}"),
        }
    }
}

impl std::error::Error for SyncError {}

/// Which threads or messages a list call selects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filter {
    Label(String),
    /// Gmail search syntax, such as `newer_than:1y`.
    Query(String),
}

impl Filter {
    fn param(&self) -> String {
        match self {
            Filter::Label(l) => format!("labelIds={}", crate::oauth::encode(l)),
            Filter::Query(q) => format!("q={}", crate::oauth::encode(q)),
        }
    }
}

/// One Gmail API call the sync loop needs. The transport turns it into an HTTP request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    Profile,
    SaveDraft {
        id: Option<String>,
        raw: String,
    },
    Send {
        id: Option<String>,
        raw: String,
    },
    DiscardDraft {
        id: String,
    },
    Watch {
        topic: String,
    },
    LabelsList,
    SendAsList,
    FiltersList,
    ForwardingAddresses,
    ThreadsList {
        filter: Filter,
        max: u32,
        page_token: Option<String>,
    },
    ThreadGet {
        id: String,
    },
    /// Search pages are smaller than the id-only resync pages.
    MessagesList {
        filter: Option<Filter>,
        page_token: Option<String>,
    },
    HistoryList {
        start: HistoryId,
        page_token: Option<String>,
    },
    MessageGet {
        id: String,
    },
    MessageFull {
        id: String,
    },
    AttachmentGet {
        msg: String,
        id: String,
    },
    ThreadModify {
        id: String,
        change: LabelChange,
    },
    /// `spec` is the filter resource without its id.
    FilterCreate {
        spec: String,
    },
    FilterDelete {
        id: String,
    },
    SignaturePatch {
        email: String,
        html: String,
    },
}

/// Base of every Gmail API path.
pub const GMAIL_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me/";

const METADATA: &str = "format=metadata&metadataHeaders=From&metadataHeaders=Subject&metadataHeaders=To&metadataHeaders=Cc&metadataHeaders=Bcc&metadataHeaders=List-Id&metadataHeaders=Delivered-To&metadataHeaders=Message-ID&metadataHeaders=Authentication-Results";
const MESSAGE_FIELDS: &str = "id,threadId,labelIds,snippet,internalDate,sizeEstimate,payload/headers";

fn page(token: Option<&String>) -> String {
    token.map_or_else(String::new, |t| format!("&pageToken={}", crate::oauth::encode(t)))
}

impl Request {
    /// Quota units the call costs.
    #[must_use]
    pub fn cost(&self) -> u32 {
        match self {
            Request::Profile
            | Request::LabelsList
            | Request::SendAsList
            | Request::FiltersList
            | Request::ForwardingAddresses => 1,
            Request::HistoryList { .. } => 2,
            Request::MessagesList { .. }
            | Request::FilterCreate { .. }
            | Request::FilterDelete { .. }
            | Request::SignaturePatch { .. } => 5,
            Request::ThreadsList { .. } | Request::ThreadModify { .. } => 10,
            Request::MessageGet { .. } | Request::AttachmentGet { .. } => 20,
            Request::ThreadGet { .. } => 40,
            Request::MessageFull { .. } => 60,
            Request::SaveDraft { .. } | Request::DiscardDraft { .. } => 15,
            Request::Watch { .. } | Request::Send { .. } => 100,
        }
    }

    /// Path and query under [`GMAIL_BASE`].
    #[must_use]
    pub fn path(&self) -> String {
        match self {
            Request::Profile => "profile?fields=historyId,emailAddress".to_owned(),
            Request::SaveDraft { id: None, .. } => "drafts?fields=id".into(),
            Request::SaveDraft { id: Some(id), .. } => format!("drafts/{}?fields=id", crate::oauth::encode(id)),
            Request::DiscardDraft { id } => format!("drafts/{}", crate::oauth::encode(id)),
            Request::Send { id: Some(_), .. } => "drafts/send?fields=id,threadId".into(),
            Request::Send { id: None, .. } => "messages/send?fields=id,threadId".into(),
            Request::Watch { .. } => "watch?fields=expiration".to_owned(),
            Request::LabelsList => "labels?fields=labels(id,name,type,labelListVisibility)".to_owned(),
            Request::FiltersList => "settings/filters?fields=filter(id,criteria,action)".to_owned(),
            Request::ForwardingAddresses => {
                "settings/forwardingAddresses?fields=forwardingAddresses(forwardingEmail,verificationStatus)".to_owned()
            }
            Request::SendAsList => {
                "settings/sendAs?fields=sendAs(sendAsEmail,displayName,isPrimary,verificationStatus,signature)"
                    .to_owned()
            }
            Request::ThreadsList { filter, max, page_token } => format!(
                "threads?{}&maxResults={max}&fields=threads(id),nextPageToken{}",
                filter.param(),
                page(page_token.as_ref())
            ),
            Request::ThreadGet { id } => format!("threads/{id}?{METADATA}&fields=messages({MESSAGE_FIELDS})"),
            Request::MessagesList { filter, page_token } => format!(
                "messages?includeSpamTrash={}&maxResults={}&fields=messages({}),nextPageToken{}{}",
                !matches!(filter, Some(Filter::Query(q)) if !crate::search::include_spam_trash(q)),
                if matches!(filter, Some(Filter::Query(_))) { crate::store::SEARCH_PAGE } else { 500 },
                if matches!(filter, Some(Filter::Query(_))) { "id,threadId" } else { "id" },
                filter.as_ref().map_or_else(String::new, |f| format!("&{}", f.param())),
                page(page_token.as_ref())
            ),
            Request::HistoryList { start, page_token } => format!(
                "history?startHistoryId={start}&maxResults=500&historyTypes=messageAdded\
                 &historyTypes=messageDeleted&historyTypes=labelAdded&historyTypes=labelRemoved{}",
                page(page_token.as_ref())
            ),
            Request::MessageGet { id } => format!("messages/{id}?{METADATA}&fields={MESSAGE_FIELDS}"),
            Request::MessageFull { id } => format!("messages/{id}?format=full&fields=id,payload"),
            Request::AttachmentGet { msg, id } => format!("messages/{msg}/attachments/{id}?fields=data"),
            Request::ThreadModify { id, .. } => format!("threads/{id}/modify?fields=id"),
            Request::FilterCreate { .. } => "settings/filters?fields=id".to_owned(),
            Request::FilterDelete { id } => format!("settings/filters/{}", crate::oauth::encode(id)),
            Request::SignaturePatch { email, .. } => {
                format!("settings/sendAs/{}?fields=signature", crate::oauth::encode(email))
            }
        }
    }

    /// The JSON body of a POST or PUT.
    #[must_use]
    pub fn body(&self) -> Option<String> {
        match self {
            Request::SaveDraft { raw, .. } => Some(serde_json::json!({"message":{"raw":raw}}).to_string()),
            Request::Send { id: Some(id), raw } => Some(serde_json::json!({"id":id,"message":{"raw":raw}}).to_string()),
            Request::Send { id: None, raw } => Some(serde_json::json!({"raw":raw}).to_string()),
            Request::Watch { topic } => Some(
                serde_json::json!({
                    "topicName": topic, "labelIds": ["INBOX"], "labelFilterBehavior": "include"
                })
                .to_string(),
            ),
            Request::ThreadModify { change, .. } => {
                Some(serde_json::json!({ "addLabelIds": change.add, "removeLabelIds": change.remove }).to_string())
            }
            Request::FilterCreate { spec } => Some(spec.clone()),
            Request::SignaturePatch { html, .. } => Some(serde_json::json!({"signature":html}).to_string()),
            _ => None,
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
    #[serde(rename = "threadId")]
    thread_id: Option<String>,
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
    size_estimate: i64,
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

pub fn forwarding_addresses(
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
) -> Result<Vec<String>, SyncError> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Address {
        forwarding_email: String,
        verification_status: Option<String>,
    }
    #[derive(Deserialize)]
    struct Addresses {
        #[serde(default, rename = "forwardingAddresses")]
        addresses: Vec<Address>,
    }
    let response: Addresses = decode(&fetch(&Request::ForwardingAddresses).map_err(SyncError::Api)?)?;
    Ok(response
        .addresses
        .into_iter()
        .filter(|a| a.verification_status.as_deref() == Some("accepted"))
        .map(|a| a.forwarding_email)
        .collect())
}

/// Recheck the destination at save time in case it was removed while the editor was open.
pub fn create_forwarding_filter(
    query: &str,
    address: &str,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
) -> Result<String, SyncError> {
    #[derive(Deserialize)]
    struct Created {
        id: String,
    }
    if !forwarding_addresses(fetch)?.iter().any(|a| a == address) {
        return Err(SyncError::UnverifiedForwardingAddress);
    }
    let request = Request::FilterCreate {
        spec: serde_json::json!({"criteria":{"query":query},"action":{"forward":address}}).to_string(),
    };
    let created: Created = decode(&fetch(&request).map_err(SyncError::Api)?)?;
    Ok(created.id)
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
#[serde(rename_all = "camelCase")]
struct ThreadList {
    #[serde(default)]
    threads: Vec<ThreadRef>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdPage {
    #[serde(default)]
    messages: Vec<MessageRef>,
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct LabelList {
    #[serde(default)]
    labels: Vec<ThreadRef>,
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
    // Only the first result can describe Gmail's delivery hop. A failed SPF or DKIM
    // check alone doesn't mean DMARC failed, and absence is not a failure.
    let auth = header("Authentication-Results").to_ascii_lowercase();
    let mut results = auth.split(';');
    let failed_sender_domain = if results.next().map(str::trim) == Some("mx.google.com") {
        results.find_map(|result| {
            let mut fields = result.split_ascii_whitespace();
            if fields.next()? != "dmarc=fail" {
                return None;
            }
            let domain = fields.find_map(|field| field.strip_prefix("header.from="))?;
            (!domain.is_empty()
                && domain.len() <= 253
                && domain.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-')))
            .then(|| domain.to_owned())
        })
    } else {
        None
    };
    Ok(MessageMeta {
        failed_sender_domain,
        internal_ts: m
            .internal_date
            .parse()
            .map_err(|_| SyncError::Decode(format!("internalDate {:?}", m.internal_date)))?,
        from: header("From"),
        to: header("To"),
        cc: header("Cc"),
        bcc: header("Bcc"),
        list_id: header("List-Id"),
        delivered_to: header("Delivered-To"),
        rfc822_id: header("Message-ID"),
        size_estimate: m.size_estimate,
        mailing_list: !header("List-Id").is_empty(),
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
/// store with the completed and total thread counts. Only the final batch advances the
/// cursor, so an interrupted first download can restart. Returns it and the units spent.
pub fn bootstrap(
    account: AccountKey,
    threads: u32,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    emit: &mut impl FnMut(SyncBatch, usize, usize) -> Result<(), StoreError>,
) -> Result<(HistoryId, u32), SyncError> {
    let mut units = 0;
    let mut call = |req: Request| {
        units += req.cost();
        fetch(&req).map_err(SyncError::Api)
    };
    let profile: Profile = decode(&call(Request::Profile)?)?;
    let cursor = parse_history_id(&profile.history_id)?;
    let list: ThreadList = decode(&call(Request::ThreadsList {
        filter: Filter::Label(crate::model::INBOX.to_owned()),
        max: threads,
        page_token: None,
    })?)?;
    let mut changes = Vec::new();
    let total = list.threads.len();
    for (index, t) in list.threads.into_iter().enumerate() {
        let body = match call(Request::ThreadGet { id: t.id }) {
            Err(SyncError::Api(ApiError::NotFound)) => continue,
            other => other?,
        };
        let thread: GmailThread = decode(&body)?;
        for m in thread.messages {
            changes.push(HistoryChange::Added(Box::new(meta(m)?)));
        }
        let done = index + 1;
        if done < total && (done == 1 || done % 5 == 0 || changes.len() >= 100) {
            emit(SyncBatch { account, changes: std::mem::take(&mut changes), cursor: None }, done, total)
                .map_err(SyncError::Store)?;
        }
    }
    emit(SyncBatch { account, changes, cursor: Some(cursor) }, total, total).map_err(SyncError::Store)?;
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
                    Ok(body) => changes.push(HistoryChange::Added(Box::new(parse_message(&body)?))),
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
        emit(SyncBatch { account, changes, cursor: Some(next) }).map_err(SyncError::Store)?;
        match page.next_page_token {
            Some(t) => page_token = Some(t),
            None => return Ok((cursor, units)),
        }
    }
}

fn get(
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    units: &mut u32,
    req: &Request,
) -> Result<String, SyncError> {
    *units += req.cost();
    fetch(req).map_err(SyncError::Api)
}

/// Streams every id a `messages.list` selects, page by page, to `each`.
fn list_ids(
    filter: Option<&Filter>,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    units: &mut u32,
    mut each: impl FnMut(String),
) -> Result<(), SyncError> {
    let mut page_token = None;
    loop {
        let req = Request::MessagesList { filter: filter.cloned(), page_token: page_token.take() };
        let page: IdPage = decode(&get(fetch, units, &req)?)?;
        page.messages.into_iter().for_each(|m| each(m.id));
        match page.next_page_token {
            Some(t) => page_token = Some(t),
            None => return Ok(()),
        }
    }
}

/// Sends one journaled op to Gmail (one-shot) and says what the store should do with it.
/// `attempts` is how often it failed before, for the backoff.
pub fn dispatch(
    op: &DueOp,
    attempts: u32,
    now_ms: i64,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
) -> OpOutcome {
    let req = Request::ThreadModify { id: op.gm_thread_id.clone(), change: op.change.clone() };
    match fetch(&req) {
        Ok(_) => OpOutcome::Done,
        Err(ApiError::NotFound | ApiError::Permanent(_)) => OpOutcome::Dropped,
        // Auth also waits: the queue resumes once the user signs in again and a retry succeeds.
        Err(
            ApiError::Transient
            | ApiError::Quota
            | ApiError::Auth
            | ApiError::DesktopInactive
            | ApiError::PortalMissing
            | ApiError::KeyringUnavailable,
        ) => OpOutcome::Retry {
            not_before: now_ms.saturating_add(i64::try_from(backoff_ms(attempts + 1)).unwrap_or(i64::MAX)),
        },
    }
}

/// Rebuilds label membership after `history.list` answered 404, keeping the cache (one-shot).
///
/// `getProfile` gives the new cursor first. Then id-only listings, 500 ids per 5 units, say
/// which cached messages still exist and which labels each carries; Inbox messages the cache
/// lacks are fetched with metadata. Only ids that are cached or in the Inbox are kept in
/// memory. Batches before the last keep the old cursor, so an interrupted resync runs again.
pub fn resync(
    account: AccountKey,
    local: Vec<(String, crate::model::Labels)>,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    emit: &mut impl FnMut(SyncBatch) -> Result<(), StoreError>,
) -> Result<(HistoryId, u32), SyncError> {
    use std::collections::BTreeMap;
    let mut units = 0;
    let profile: Profile = decode(&get(fetch, &mut units, &Request::Profile)?)?;
    let cursor = parse_history_id(&profile.history_id)?;
    let local: BTreeMap<String, crate::model::Labels> = local.into_iter().collect();

    let mut inbox = BTreeSet::new();
    let inbox_filter = Filter::Label(crate::model::INBOX.to_owned());
    list_ids(Some(&inbox_filter), fetch, &mut units, |id| {
        inbox.insert(id);
    })?;
    let mut alive = BTreeSet::new();
    list_ids(None, fetch, &mut units, |id| {
        if local.contains_key(&id) {
            alive.insert(id);
        }
    })?;
    let labels: LabelList = decode(&get(fetch, &mut units, &Request::LabelsList)?)?;
    let mut membership: BTreeMap<String, crate::model::Labels> = BTreeMap::new();
    for label in labels.labels {
        let filter = Filter::Label(label.id.clone());
        list_ids(Some(&filter), fetch, &mut units, |id| {
            if local.contains_key(&id) || inbox.contains(&id) {
                membership.entry(id).or_default().insert(label.id.clone());
            }
        })?;
    }

    let mut changes = Vec::new();
    for (id, old) in &local {
        if !alive.contains(id) {
            changes.push(HistoryChange::Deleted { gm_id: id.clone() });
            continue;
        }
        let new = membership.remove(id).unwrap_or_default();
        let removed: crate::model::Labels = old.difference(&new).cloned().collect();
        let added: crate::model::Labels = new.difference(old).cloned().collect();
        if !removed.is_empty() {
            changes.push(HistoryChange::LabelsRemoved { gm_id: id.clone(), labels: removed });
        }
        if !added.is_empty() {
            changes.push(HistoryChange::LabelsAdded { gm_id: id.clone(), labels: added });
        }
    }
    for id in inbox.iter().filter(|id| !local.contains_key(*id)) {
        match get(fetch, &mut units, &Request::MessageGet { id: id.clone() }) {
            Ok(body) => changes.push(HistoryChange::Added(Box::new(parse_message(&body)?))),
            Err(SyncError::Api(ApiError::NotFound)) => {}
            Err(e) => return Err(e),
        }
        if changes.len() >= 500 {
            emit(SyncBatch { account, changes: std::mem::take(&mut changes), cursor: None })
                .map_err(SyncError::Store)?;
        }
    }
    emit(SyncBatch { account, changes, cursor: Some(cursor) }).map_err(SyncError::Store)?;
    Ok((cursor, units))
}

/// Where background download stands for one account, stored as a setting between runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Backfill {
    /// All of Inbox first, so counts become exact early.
    Inbox {
        page_token: Option<String>,
    },
    /// Then the rest of the last 12 months.
    Recent {
        page_token: Option<String>,
    },
    Done,
}

impl Backfill {
    #[must_use]
    pub fn encode(&self) -> String {
        match self {
            Backfill::Inbox { page_token } => format!("inbox {}", page_token.as_deref().unwrap_or("")),
            Backfill::Recent { page_token } => format!("recent {}", page_token.as_deref().unwrap_or("")),
            Backfill::Done => "done".to_owned(),
        }
    }

    /// Reads a stored state; anything unreadable starts over, which only costs quota.
    #[must_use]
    pub fn decode(s: &str) -> Backfill {
        let (stage, token) = s.split_once(' ').unwrap_or((s, ""));
        let page_token = Some(token.trim().to_owned()).filter(|t| !t.is_empty());
        match stage {
            "recent" => Backfill::Recent { page_token },
            "done" => Backfill::Done,
            _ => Backfill::Inbox { page_token },
        }
    }
}

/// Downloads one page of up to `threads` threads (async, resumable), skipping threads already
/// cached. Returns the next state and the units spent; `Inbox` → `Recent` means Inbox is complete.
pub fn backfill_step(
    account: AccountKey,
    state: &Backfill,
    threads: u32,
    is_known: impl Fn(&str) -> bool,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    emit: &mut impl FnMut(SyncBatch) -> Result<(), StoreError>,
) -> Result<(Backfill, u32), SyncError> {
    let (filter, page_token) = match state {
        Backfill::Inbox { page_token } => (Filter::Label(crate::model::INBOX.to_owned()), page_token.clone()),
        Backfill::Recent { page_token } => (Filter::Query("newer_than:1y".to_owned()), page_token.clone()),
        Backfill::Done => return Ok((Backfill::Done, 0)),
    };
    let mut units = 0;
    let list: ThreadList =
        decode(&get(fetch, &mut units, &Request::ThreadsList { filter, max: threads, page_token })?)?;
    let mut changes = Vec::new();
    for t in list.threads.into_iter().filter(|t| !is_known(&t.id)) {
        let body = match get(fetch, &mut units, &Request::ThreadGet { id: t.id }) {
            Err(SyncError::Api(ApiError::NotFound)) => continue,
            other => other?,
        };
        let thread: GmailThread = decode(&body)?;
        for m in thread.messages {
            changes.push(HistoryChange::Added(Box::new(meta(m)?)));
        }
    }
    emit(SyncBatch { account, changes, cursor: None }).map_err(SyncError::Store)?;
    let next = match (state, list.next_page_token) {
        (Backfill::Inbox { .. }, Some(t)) => Backfill::Inbox { page_token: Some(t) },
        (Backfill::Inbox { .. }, None) => Backfill::Recent { page_token: None },
        (_, Some(t)) => Backfill::Recent { page_token: Some(t) },
        (_, None) => Backfill::Done,
    };
    Ok((next, units))
}

/// Fetches, decodes, and sanitizes one message body (one-shot), ready for the store.
pub fn fetch_body(
    gm_id: &str,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    units: &mut u32,
) -> Result<crate::model::BodyRow, SyncError> {
    use crate::body::{self, TextSource};
    let json = get(fetch, units, &Request::MessageFull { id: gm_id.to_owned() })?;
    let parts = body::parse_full(&json).map_err(|e| SyncError::Decode(e.to_string()))?;
    let mut read = |part: Option<body::TextPart>| -> Result<Option<String>, SyncError> {
        let Some(part) = part else { return Ok(None) };
        let bytes = match part.source {
            TextSource::Inline(b) => b,
            TextSource::Attachment(id) => {
                let json = get(fetch, units, &Request::AttachmentGet { msg: gm_id.to_owned(), id })?;
                body::attachment_data(&json).map_err(|e| SyncError::Decode(e.to_string()))?
            }
        };
        Ok(Some(body::decode_text(&bytes, &part.charset).0))
    };
    let html = read(parts.html)?;
    let text = read(parts.text)?;
    let calendar = match read(parts.calendar) {
        Err(SyncError::Api(ApiError::NotFound | ApiError::Permanent(_))) => None,
        other => other?,
    };
    let mut row = body::into_row(parts.gm_id, html.as_deref(), text, parts.attachments)
        .map_err(|e| SyncError::Decode(e.to_string()))?;
    row.invitation = calendar.as_deref().and_then(crate::store::calendar::parse);
    Ok(row)
}

/// Commit the metadata and the Gmail-only matches before notifying a reader. A failed
/// request leaves the previous hit set available offline. Return counts, never UI rows.
pub fn server_search(
    account: AccountKey,
    query: &str,
    page_token: Option<String>,
    reader: &crate::store::Reader,
    store: &crate::store::Store,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
) -> Result<(usize, u32), SyncError> {
    let mut units = 0;
    let query = crate::search::normalize(query);
    let append = page_token.is_some();
    let page = search_page(&query, page_token, fetch, &mut units)?;
    let ids = search_metadata(account, page.messages, reader, store, fetch, &mut units)?;
    let n = ids.len();
    store.search_hits(account, query, ids, append, page.next_page_token).map_err(SyncError::Store)?;
    Ok((n, units))
}

/// Preview one Gmail page without replacing the main search's hits or continuation.
pub fn filter_preview(
    account: AccountKey,
    query: &str,
    reader: &crate::store::Reader,
    store: &crate::store::Store,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
) -> Result<(Vec<crate::model::ThreadRow>, usize, bool), SyncError> {
    let mut units = 0;
    let mut page = search_page(&crate::search::normalize(query), None, fetch, &mut units)?;
    let mut threads = BTreeSet::new();
    page.messages.retain(|m| threads.insert(m.thread_id.clone().unwrap_or_else(|| m.id.clone())));
    let count = page.messages.len();
    page.messages.truncate(3);
    let ids = search_metadata(account, page.messages, reader, store, fetch, &mut units)?;
    let rows = reader.rows_for_messages(account, &ids).map_err(SyncError::Store)?;
    Ok((rows, count, page.next_page_token.is_some()))
}

fn search_page(
    query: &str,
    page_token: Option<String>,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    units: &mut u32,
) -> Result<IdPage, SyncError> {
    let req = Request::MessagesList { filter: Some(Filter::Query(query.to_owned())), page_token };
    decode(&get(fetch, units, &req)?)
}

fn search_metadata(
    account: AccountKey,
    messages: Vec<MessageRef>,
    reader: &crate::store::Reader,
    store: &crate::store::Store,
    fetch: &mut impl FnMut(&Request) -> Result<String, ApiError>,
    units: &mut u32,
) -> Result<Vec<String>, SyncError> {
    let mut ids = Vec::new();
    let mut changes = Vec::new();
    for MessageRef { id, .. } in messages {
        if reader.has_message(account, &id).map_err(SyncError::Store)? {
            ids.push(id);
            continue;
        }
        match get(fetch, units, &Request::MessageGet { id: id.clone() }) {
            Ok(body) => {
                changes.push(HistoryChange::Added(Box::new(parse_message(&body)?)));
                ids.push(id);
            }
            Err(SyncError::Api(ApiError::NotFound)) => {}
            Err(e) => return Err(e),
        }
    }
    if !changes.is_empty() {
        store.apply_sync(SyncBatch { account, changes, cursor: None }).map_err(SyncError::Store)?;
    }
    Ok(ids)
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
    WaitingForAccess { job: Job },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEvent {
    /// A poll timer, a push wake, focus, or network-up.
    Tick,
    Finished,
    CursorExpired,
    Failed(ApiError),
    SignedIn,
    /// `AccountAccess` permits work again after unlock, resume or explicit retry.
    AccessRestored,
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
        (Idle, SyncEvent::Tick | SyncEvent::AccessRestored) => {
            (Running { job: Job::Incremental, attempt: 0 }, SyncAction::Run(Job::Incremental))
        }
        (Running { .. }, SyncEvent::CursorExpired) => {
            (Running { job: Job::Resync, attempt: 0 }, SyncAction::Run(Job::Resync))
        }
        (Running { job, attempt }, SyncEvent::Failed(ApiError::Transient | ApiError::Quota)) => {
            (Backoff { job, attempt: attempt + 1 }, SyncAction::RetryAfterMs(backoff_ms(attempt + 1)))
        }
        (Running { job, .. }, SyncEvent::Failed(ApiError::Auth)) => (AuthRequired { job }, SyncAction::Nothing),
        (
            Running { job, .. },
            SyncEvent::Failed(ApiError::DesktopInactive | ApiError::PortalMissing | ApiError::KeyringUnavailable),
        ) => (SyncState::WaitingForAccess { job }, SyncAction::Nothing),
        (SyncState::WaitingForAccess { job }, SyncEvent::AccessRestored | SyncEvent::SignedIn) => {
            (Running { job, attempt: 0 }, SyncAction::Run(job))
        }
        // A rejected request won't succeed on retry; the next tick starts over from the cursor.
        (Running { .. }, SyncEvent::Finished | SyncEvent::Failed(ApiError::NotFound | ApiError::Permanent(_))) => {
            (Idle, SyncAction::Nothing)
        }
        (Backoff { job, attempt }, SyncEvent::Tick | SyncEvent::AccessRestored) => {
            (Running { job, attempt }, SyncAction::Run(job))
        }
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
    fn wakes_cannot_resume_a_job_waiting_for_keyring_access() {
        let (running, _) = SyncState::start();
        for reason in [ApiError::DesktopInactive, ApiError::PortalMissing, ApiError::KeyringUnavailable] {
            let (waiting, action) = step(running, SyncEvent::Failed(reason));
            assert_eq!(action, SyncAction::Nothing);
            assert_eq!(step(waiting, SyncEvent::Tick), (waiting, SyncAction::Nothing));
            assert_eq!(step(waiting, SyncEvent::AccessRestored).1, SyncAction::Run(Job::Bootstrap));
        }
    }

    #[test]
    fn status_codes_map_to_what_the_caller_does() {
        assert_eq!(ApiError::from_status(403, "userRateLimitExceeded"), ApiError::Quota);
        assert_eq!(ApiError::from_status(403, "insufficientPermissions"), ApiError::Permanent(403));
        assert_eq!(ApiError::from_status(503, ""), ApiError::Transient);
    }
}
