// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! A single iTIP request or cancellation per Gmail message. The calendar journal has its own IDs and
//! lifecycle: these are neither thread mutations nor editable outgoing drafts.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use mail_builder::headers::date::Date;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Reader, Reply, Result, Store, StoreError, StoreMsg, Writer};
use crate::model::{AccountKey, BodyRow, OpId};
use crate::oauth::encode;
use crate::sync::{ApiError, Request, SyncError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    pub name: String,
    pub email: String,
    pub answer: String,
}

/// Dates retain their iCalendar form: YYYYMMDD (exclusive end), local time with
/// a TZID or floating time, or UTC with a trailing Z. No host-zone conversion.
#[expect(clippy::struct_excessive_bools, reason = "flat QML bindings for event and reply state")]
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Invitation {
    pub summary: String,
    pub start: String,
    pub end: String,
    pub timezone: String,
    pub end_timezone: String,
    pub previous_start: String,
    pub previous_end: String,
    pub previous_timezone: String,
    pub previous_end_timezone: String,
    pub location: String,
    pub organizer: String,
    pub organizer_name: String,
    pub guests: Vec<Guest>,
    pub attendees: Vec<String>,
    pub recurrence: String,
    pub recurrence_id: String,
    pub recurrence_timezone: String,
    pub uid: String,
    pub sequence: u32,
    pub answer: String,
    pub pending: bool,
    pub failed: bool,
    pub cancelled: bool,
    pub updated: bool,
    pub superseded: bool,
}

fn mailbox(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else { return false };
    s.len() <= 254
        && !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local.bytes().all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn address(uri: &str) -> Option<String> {
    let (scheme, email) = uri.split_once(':')?;
    (scheme.eq_ignore_ascii_case("mailto") && mailbox(email)).then(|| email.to_owned())
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        out.push(if c == '\\' {
            match chars.next() {
                Some('n' | 'N') => '\n',
                other => other.unwrap_or('\\'),
            }
        } else {
            c
        });
    }
    out
}

#[derive(Default)]
struct Parameters {
    zone: String,
    common_name: String,
    answer: String,
}

// A quoted parameter (e.g. CN="Doe: Jane") can itself contain delimiters.
fn property(line: &str) -> Option<(String, Parameters, &str)> {
    let mut quoted = false;
    let mut start = 0;
    let mut name = String::new();
    let mut params = Parameters::default();
    for (i, c) in line.char_indices() {
        if c == '"' {
            quoted = !quoted;
        }
        if quoted || !matches!(c, ':' | ';') {
            continue;
        }
        let field = &line[start..i];
        if start == 0 {
            name = field.to_ascii_uppercase();
        } else if let Some((key, param)) = field.split_once('=') {
            let param = param.trim_matches('"');
            if key.eq_ignore_ascii_case("TZID") {
                params.zone = param.into();
            } else if key.eq_ignore_ascii_case("CN") {
                params.common_name = unescape(param);
            } else if key.eq_ignore_ascii_case("PARTSTAT") {
                let status = param.to_ascii_lowercase();
                if matches!(status.as_str(), "accepted" | "tentative" | "declined") {
                    params.answer = status;
                }
            }
            if name == "RECURRENCE-ID" && key.eq_ignore_ascii_case("RANGE") {
                return None;
            }
        }
        if c == ':' {
            return Some((name, params, &line[i + 1..]));
        }
        start = i + 1;
    }
    None
}

fn date(value: &str) -> Option<String> {
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let time = value.strip_suffix('Z').unwrap_or(value);
    let valid = (value.len() == 8 && digits(value))
        || (time.len() == 15 && time.as_bytes()[8] == b'T' && digits(&time[..8]) && digits(&time[9..]));
    valid.then(|| value.into())
}

pub(crate) fn parse(source: &str) -> Option<Invitation> {
    if source.len() > 1_048_576 {
        return None;
    }
    let unfolded = source.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let mut path = Vec::new();
    let mut method = false;
    let mut event = false;
    let mut invite = Invitation::default();
    let mut seen = std::collections::BTreeSet::new();
    for line in unfolded.lines().filter(|line| !line.is_empty()) {
        let (name, Parameters { zone, common_name, answer }, value) = property(line)?;
        match name.as_str() {
            "BEGIN" => {
                let component = value.to_ascii_uppercase();
                if path.is_empty() && component != "VCALENDAR" {
                    return None;
                }
                if component == "VEVENT" {
                    if event || path.len() != 1 {
                        return None;
                    }
                    event = true;
                }
                path.push(component);
            }
            "END" => {
                if !path.pop()?.eq_ignore_ascii_case(value) {
                    return None;
                }
            }
            "METHOD" if path.len() == 1 => {
                let cancel = value.eq_ignore_ascii_case("CANCEL");
                if method || !(cancel || value.eq_ignore_ascii_case("REQUEST")) {
                    return None;
                }
                method = true;
                invite.cancelled |= cancel;
            }
            _ if path.len() == 2 && path[1] == "VEVENT" => {
                if matches!(name.as_str(), "UID" | "ORGANIZER" | "SEQUENCE" | "DTSTART" | "RECURRENCE-ID")
                    && !seen.insert(name.clone())
                {
                    return None;
                }
                match name.as_str() {
                    "SUMMARY" => invite.summary = unescape(value),
                    "LOCATION" => invite.location = unescape(value),
                    "DTSTART" => (invite.start, invite.timezone) = (date(value)?, zone),
                    "DTEND" => (invite.end, invite.end_timezone) = (date(value)?, zone),
                    "UID" => invite.uid = unescape(value),
                    "SEQUENCE" => invite.sequence = value.parse().ok()?,
                    "ORGANIZER" => (invite.organizer, invite.organizer_name) = (address(value)?, common_name),
                    "ATTENDEE" => {
                        if let Some(email) = address(value) {
                            invite.attendees.push(email.clone());
                            invite.guests.push(Guest { name: common_name, email, answer });
                        }
                    }
                    "RRULE" => invite.recurrence = value.into(),
                    "RDATE" if invite.recurrence.is_empty() => invite.recurrence = format!("RDATE:{value}"),
                    "RECURRENCE-ID" => (invite.recurrence_id, invite.recurrence_timezone) = (date(value)?, zone),
                    "STATUS" if value.eq_ignore_ascii_case("CANCELLED") => invite.cancelled = true,
                    _ => (),
                }
            }
            _ => (),
        }
    }
    invite.updated = invite.sequence > 0 && !invite.cancelled;
    (method
        && path.is_empty()
        && (!invite.start.is_empty() || invite.cancelled)
        && !invite.organizer.is_empty()
        && !invite.uid.is_empty()
        && invite.uid.len() <= 800
        && !invite.uid.contains(char::is_control))
    .then_some(invite)
}

pub(super) fn initialize(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS invitation(msg_key INTEGER PRIMARY KEY, data TEXT NOT NULL,
            event_key TEXT NOT NULL, sequence INTEGER NOT NULL, cancelled INTEGER NOT NULL,
            superseded INTEGER NOT NULL DEFAULT 0);
        CREATE INDEX IF NOT EXISTS invitation_event ON invitation(event_key);
        CREATE TABLE IF NOT EXISTS calendar_reply(op_id INTEGER PRIMARY KEY AUTOINCREMENT,
            msg_key INTEGER NOT NULL, answer TEXT NOT NULL, due INTEGER NOT NULL, state TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS reply_message ON calendar_reply(msg_key,op_id);
        CREATE INDEX IF NOT EXISTS reply_due ON calendar_reply(due) WHERE state='queued';
        CREATE TRIGGER IF NOT EXISTS retire_reply AFTER UPDATE OF superseded ON invitation WHEN NEW.superseded BEGIN
            DELETE FROM calendar_reply WHERE msg_key=NEW.msg_key;
        END;
        CREATE TRIGGER IF NOT EXISTS expire_invitation AFTER DELETE ON message BEGIN
            DELETE FROM invitation WHERE msg_key=OLD.msg_key;
            DELETE FROM calendar_reply WHERE msg_key=OLD.msg_key;
        END;",
    )?;
    Ok(())
}

pub(super) fn store(tx: &Transaction<'_>, msg: i64, body: &BodyRow) -> Result<()> {
    if let Some(invitation) = &body.invitation {
        // Gmail message IDs are immutable. Never retarget an already queued reply.
        let data = serde_json::to_string(invitation).map_err(|e| StoreError::Corrupt(e.into()))?;
        let key =
            json!([invitation.uid, invitation.organizer.to_ascii_lowercase(), invitation.recurrence_id]).to_string();
        tx.execute(
            "INSERT OR IGNORE INTO invitation(msg_key,data,event_key,sequence,cancelled) VALUES (?,?,?,?,?)",
            params![msg, data, key, invitation.sequence, invitation.cancelled],
        )?;
        // Backfill may deliver the oldest revision last. Retire its journal in the
        // same transaction, so even a dispatch waiting on events.list loses its claim.
        tx.execute(
            "UPDATE invitation SET superseded=1 WHERE superseded=0 AND msg_key IN (
            SELECT msg_key FROM invitation JOIN message USING(msg_key) WHERE event_key=?1
                AND account_key=(SELECT account_key FROM message WHERE msg_key=?2)
            ORDER BY sequence DESC,cancelled DESC,internal_ts DESC,msg_key DESC LIMIT -1 OFFSET 1)",
            params![key, msg],
        )?;
    }
    Ok(())
}

fn decode(data: &str) -> Result<Invitation> {
    serde_json::from_str(data).map_err(|e| StoreError::Corrupt(e.into()))
}

impl Reader {
    pub fn invitation(&self, account: AccountKey, gm_id: &str) -> Result<Option<Invitation>> {
        let row = self
            .conn
            .query_row(
                "SELECT data, COALESCE(answer,''), COALESCE(state='queued',0),
                    COALESCE(state IN ('failed','uncertain'),0), superseded,
                    (SELECT old.data FROM invitation old JOIN message m USING(msg_key)
                     WHERE m.account_key=message.account_key AND old.event_key=invitation.event_key
                        AND old.sequence<invitation.sequence AND old.cancelled=0
                     ORDER BY old.sequence DESC,m.internal_ts DESC,old.msg_key DESC LIMIT 1)
            FROM message JOIN invitation USING(msg_key) LEFT JOIN calendar_reply USING(msg_key)
            WHERE account_key=? AND gm_id=? ORDER BY op_id DESC LIMIT 1",
                params![account.0, gm_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get::<_, Option<String>>(5)?,
                    ))
                },
            )
            .optional()?;
        let Some((data, answer, pending, failed, superseded, previous)) = row else { return Ok(None) };
        let mut invite = Invitation { answer, pending, failed, superseded, ..decode(&data)? };
        if let Some(previous) = previous {
            let old = decode(&previous)?;
            invite.previous_start = old.start;
            invite.previous_end = old.end;
            invite.previous_timezone = old.timezone;
            invite.previous_end_timezone = old.end_timezone;
        }
        if invite.answer.is_empty() && !superseded && !invite.cancelled {
            let key = if account.0 == 1 { "email".to_owned() } else { format!("{}:email", account.0) };
            if let Some(email) = self.setting(&key)?
                && let Some(guest) = invite.guests.iter().find(|g| g.email.eq_ignore_ascii_case(&email))
            {
                invite.answer.clone_from(&guest.answer);
            }
        }
        Ok(Some(invite))
    }
}

pub(super) enum Command {
    Queue(AccountKey, String, String, i64, Reply<OpId>),
    Undo(OpId, i64, Reply<()>),
    Next(AccountKey, i64, Reply<Option<(OpId, Invitation, String)>>),
    Claim(OpId, Reply<bool>),
    Finish(OpId, &'static str, Reply<()>),
}

/// Keep the entire desktop Undo window free of network side effects.
pub const RSVP_DELAY_MS: i64 = 8_000;

impl Command {
    pub(super) fn apply(self, writer: &mut Writer) {
        let conn = &writer.conn;
        match self {
            Self::Queue(account, id, answer, now, reply) => {
                let result = conn.query_row(
                    "INSERT INTO calendar_reply(msg_key,answer,due,state)
                    SELECT msg_key,?3,?4,'queued' FROM message JOIN invitation USING(msg_key)
                    WHERE cancelled=0 AND superseded=0
                    AND account_key=?1 AND gm_id=?2 AND ?3 IN ('accepted','tentative','declined')
                    AND ?3 != COALESCE((SELECT CASE WHEN state!='failed' THEN answer END
                        FROM calendar_reply r WHERE r.msg_key=message.msg_key ORDER BY op_id DESC LIMIT 1),'')
                    RETURNING op_id",
                    params![account.0, id, answer, now.saturating_add(RSVP_DELAY_MS)],
                    |r| r.get(0).map(OpId),
                );
                drop(reply.send(result.map_err(Into::into)));
            }
            Self::Undo(op, now, reply) => {
                // Only the top queued answer may be undone. The previous row (possibly
                // itself offline) then becomes visible and dispatchable again.
                let result = conn.execute(
                    "DELETE FROM calendar_reply WHERE op_id=? AND state='queued' AND due>=?
                    AND NOT EXISTS (SELECT 1 FROM calendar_reply r WHERE r.msg_key=calendar_reply.msg_key
                    AND r.op_id>calendar_reply.op_id)",
                    params![op.0, now],
                );
                drop(reply.send(match result {
                    Ok(0) => Err(StoreError::UnknownOp(op)),
                    Ok(_) => Ok(()),
                    Err(e) => Err(e.into()),
                }));
            }
            Self::Next(account, now, reply) => {
                let result = conn
                    .query_row(
                        "SELECT op_id,data,answer,strftime('%Y%m%dT%H%M%SZ',?2/1000,'unixepoch')
                    FROM calendar_reply c JOIN invitation USING(msg_key) JOIN message USING(msg_key)
                    WHERE account_key=?1 AND state='queued' AND due<=?2 AND op_id=(SELECT MAX(op_id)
                    FROM calendar_reply WHERE msg_key=c.msg_key) ORDER BY due LIMIT 1",
                        params![account.0, now],
                        |r| Ok((OpId(r.get(0)?), r.get::<_, String>(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional();
                drop(reply.send(result.map_err(StoreError::from).and_then(|row| {
                    row.map(|(op, data, answer, stamp)| Ok((op, Invitation { answer, ..decode(&data)? }, stamp)))
                        .transpose()
                })));
            }
            Self::Claim(op, reply) => {
                // Persist uncertainty *before* a non-idempotent call, including across crashes.
                let result = conn.execute(
                    "UPDATE calendar_reply SET state='uncertain' WHERE op_id=? AND state='queued'
                    AND NOT EXISTS (SELECT 1 FROM calendar_reply r WHERE r.msg_key=calendar_reply.msg_key
                    AND r.op_id>calendar_reply.op_id)",
                    [op.0],
                );
                drop(reply.send(result.map(|n| n == 1).map_err(Into::into)));
            }
            Self::Finish(op, state, reply) => {
                let result = conn.execute("UPDATE calendar_reply SET state=? WHERE op_id=?", params![state, op.0]);
                drop(reply.send(result.map(|_| ()).map_err(Into::into)));
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum CalendarRequest {
    Get(String),
    Patch(String, String),
    Gmail(Request),
}

const EVENTS: &str = "https://www.googleapis.com/calendar/v3/calendars/primary/events";

impl Store {
    pub fn rsvp(&self, account: AccountKey, gm_id: &str, answer: &str, now: i64) -> Result<OpId> {
        self.call(|reply| StoreMsg::Calendar(Command::Queue(account, gm_id.into(), answer.into(), now, reply)))
    }

    pub fn undo_rsvp(&self, op: OpId, now: i64) -> Result<()> {
        self.call(|reply| StoreMsg::Calendar(Command::Undo(op, now, reply)))
    }

    pub fn dispatch_rsvp(
        &self,
        account: AccountKey,
        email: &str,
        calendar_granted: bool,
        now: i64,
        mut fetch: impl FnMut(CalendarRequest) -> std::result::Result<String, ApiError>,
    ) -> std::result::Result<bool, SyncError> {
        let Some((op, invite, stamp)) =
            self.call(|reply| StoreMsg::Calendar(Command::Next(account, now, reply))).map_err(SyncError::Store)?
        else {
            return Ok(false);
        };
        let finish =
            |state| self.call(|reply| StoreMsg::Calendar(Command::Finish(op, state, reply))).map_err(SyncError::Store);
        let request = if calendar_granted {
            let url = format!("{EVENTS}?iCalUID={}", encode(&invite.uid));
            fetch(CalendarRequest::Get(url)).map_err(SyncError::Api).and_then(|list| invite.patch(&list, email))
        } else {
            Ok(None)
        };
        let request = match request.and_then(|patch| match patch {
            Some(request) => Ok(request),
            None => invite.imip(email, now, &stamp),
        }) {
            Ok(request) => request,
            Err(error) => {
                if matches!(error, SyncError::Decode(_) | SyncError::Api(ApiError::Permanent(_) | ApiError::NotFound)) {
                    finish("failed")?;
                }
                return Err(error);
            }
        };
        if !self.call(|reply| StoreMsg::Calendar(Command::Claim(op, reply))).map_err(SyncError::Store)? {
            return Ok(false);
        }
        let result = fetch(request);
        finish(match result {
            Ok(_) => "sent",
            Err(ApiError::Transient) => "uncertain",
            Err(ApiError::NotFound | ApiError::Permanent(_)) => "failed",
            Err(_) => "queued",
        })?;
        result.map(|_| true).map_err(SyncError::Api)
    }
}

fn invalid() -> SyncError {
    SyncError::Decode("unsafe or ambiguous calendar reply".into())
}

impl Invitation {
    fn patch(&self, list: &str, email: &str) -> std::result::Result<Option<CalendarRequest>, SyncError> {
        let page: Value = serde_json::from_str(list).map_err(|_| invalid())?;
        let items = page["items"].as_array().ok_or_else(invalid)?;
        if !page["nextPageToken"].is_null() {
            return Err(invalid());
        }
        if items.is_empty() {
            return Ok(None);
        }
        // Never apply an exception to the master. Only match an explicit original
        // UTC instant or date; local times would require timezone and DST resolution.
        let mut matches = items.iter().filter(|e| {
            if self.recurrence_id.is_empty() {
                e["recurringEventId"].is_null() && e["originalStartTime"].is_null()
            } else {
                let start = &e["originalStartTime"];
                let original = start["date"].as_str().or_else(|| start["dateTime"].as_str());
                original.is_some_and(|s| {
                    (s.len() == 10 || s.ends_with('Z')) && s.replace(['-', ':'], "") == self.recurrence_id
                })
            }
        });
        let event = matches.next().ok_or_else(invalid)?;
        if matches.next().is_some()
            || event["status"] == "cancelled"
            || event["iCalUID"].as_str().is_some_and(|uid| uid != self.uid)
            || event["sequence"].as_u64().is_some_and(|seq| seq > u64::from(self.sequence))
            || event["organizer"]["email"].as_str().is_some_and(|addr| !addr.eq_ignore_ascii_case(&self.organizer))
        {
            return Err(invalid());
        }
        let id = event["id"].as_str().filter(|s| !s.is_empty() && !matches!(*s, "." | "..")).ok_or_else(invalid)?;
        let attendees = event["attendees"].as_array().ok_or_else(invalid)?;
        let me = attendees
            .iter()
            .find(|a| a["self"] == true)
            .or_else(|| {
                attendees
                    .iter()
                    .find(|a| a["self"].is_null() && a["email"].as_str().is_some_and(|s| s.eq_ignore_ascii_case(email)))
            })
            .and_then(|a| a["email"].as_str())
            .filter(|s| mailbox(s))
            .ok_or_else(invalid)?;
        let body = json!({"attendeesOmitted":true,"attendees":[{"email":me,"responseStatus":self.answer}]});
        Ok(Some(CalendarRequest::Patch(format!("{EVENTS}/{}?sendUpdates=all", encode(id)), body.to_string())))
    }

    fn imip(&self, email: &str, now: i64, stamp: &str) -> std::result::Result<CalendarRequest, SyncError> {
        if !mailbox(email)
            || !mailbox(&self.organizer)
            || !self.attendees.iter().any(|a| a.eq_ignore_ascii_case(email))
            || self.uid.contains(char::is_control)
        {
            return Err(invalid());
        }
        let mut instance = String::new();
        if !self.recurrence_id.is_empty() {
            let id = date(&self.recurrence_id).ok_or_else(invalid)?;
            let zone = &self.recurrence_timezone;
            let param = if id.len() == 8 {
                ";VALUE=DATE".into()
            } else if zone.is_empty() {
                String::new()
            } else if zone.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_-+".contains(&b)) {
                format!(";TZID={zone}")
            } else {
                return Err(invalid());
            };
            instance = format!("RECURRENCE-ID{param}:{id}\r\n");
        }
        // No invite-supplied display names, subject, description, or parameters in headers.
        let organizer = &self.organizer;
        let uid = self.uid.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,");
        let sequence = self.sequence;
        let status = self.answer.to_ascii_uppercase();
        let date = Date::new(now / 1000).to_rfc822();
        let raw = format!(
            "From: {email}\r\nTo: {organizer}\r\nDate: {date}\r\nSubject: Invitation response\r\n\
            MIME-Version: 1.0\r\nContent-Type: text/calendar; charset=UTF-8; method=REPLY\r\n\
            Content-Transfer-Encoding: 8bit\r\n\r\nBEGIN:VCALENDAR\r\nPRODID:-//Layang//Mail//EN\r\n\
            VERSION:2.0\r\nMETHOD:REPLY\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nDTSTAMP:{stamp}\r\nSEQUENCE:{sequence}\r\n\
            {instance}ORGANIZER:mailto:{organizer}\r\nATTENDEE;PARTSTAT={status}:mailto:{email}\r\n\
            END:VEVENT\r\nEND:VCALENDAR\r\n"
        );
        Ok(CalendarRequest::Gmail(Request::Send { id: None, raw: URL_SAFE_NO_PAD.encode(raw) }))
    }
}
