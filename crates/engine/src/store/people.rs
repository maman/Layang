// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! People projections, independent of the Gmail-derived contact history.
use super::{AccountKey, Reader, Reply, Result, Store, StoreError, StoreMsg, Writer};
use crate::{
    oauth::encode,
    sync::{ApiError, SyncError},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;

pub(super) const SCHEMA: &str = "
CREATE TABLE people_cursor(account_key INT, other INT, token TEXT, run INT,
    PRIMARY KEY(account_key,other)) WITHOUT ROWID;
CREATE TABLE people(account_key INT, other INT, resource TEXT, address TEXT COLLATE NOCASE,
    name TEXT COLLATE NOCASE, photo TEXT, PRIMARY KEY(account_key,other,resource,address)) WITHOUT ROWID;
CREATE INDEX people_address ON people(account_key,address,other,resource);
CREATE INDEX people_name ON people(account_key,name,address);
CREATE TABLE people_stage(account_key INT, other INT, resource TEXT, address TEXT COLLATE NOCASE,
    name TEXT, photo TEXT, PRIMARY KEY(account_key,other,resource,address)) WITHOUT ROWID;
CREATE TRIGGER remove_people AFTER DELETE ON account BEGIN
    DELETE FROM people WHERE account_key=old.account_key;
    DELETE FROM people_stage WHERE account_key=old.account_key;
    DELETE FROM people_cursor WHERE account_key=old.account_key;
END;

ALTER TABLE contact ADD COLUMN frequency INT NOT NULL DEFAULT 0;
ALTER TABLE contact ADD COLUMN recent INT NOT NULL DEFAULT 0;
CREATE TABLE contact_sent(account_key INT, gm_id TEXT, address TEXT COLLATE NOCASE, ts INT,
    PRIMARY KEY(account_key,gm_id,address)) WITHOUT ROWID;
CREATE INDEX sent_recent ON contact_sent(account_key,address,ts DESC);
CREATE TRIGGER count_sent AFTER INSERT ON contact_sent BEGIN
    UPDATE contact SET frequency=frequency+1,recent=max(recent,new.ts)
        WHERE account_key=new.account_key AND address=new.address;
END;
CREATE TRIGGER discount_sent AFTER DELETE ON contact_sent BEGIN
    UPDATE contact SET frequency=frequency-1,recent=coalesce((SELECT ts FROM contact_sent
        WHERE account_key=old.account_key AND address=old.address ORDER BY ts DESC LIMIT 1),0)
        WHERE account_key=old.account_key AND address=old.address;
END;
CREATE TRIGGER remove_sent AFTER DELETE ON message BEGIN
    DELETE FROM contact_sent WHERE account_key=old.account_key AND gm_id=old.gm_id;
END;";

#[derive(Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub address: String,
    pub name: String,
    pub photo: Option<String>,
    pub frequency: i64,
    /// Most recent sent message's internal date, in milliseconds, or zero.
    pub recent: i64,
}

impl Reader {
    pub fn photo_url(&self, account: AccountKey, address: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .prepare_cached(
                "WITH owner(email) AS (
                    SELECT value FROM setting WHERE key=CASE WHEN ?1=1 THEN 'email' ELSE ?1||':email' END
                    AND EXISTS (SELECT 1 FROM setting s,json_each(s.value) a
                        WHERE s.key=CASE WHEN ?1=1 THEN 'sendAs' ELSE ?1||':sendAs' END
                        AND json_extract(a.value,'$.email')=?2 COLLATE NOCASE)
                 ) SELECT photo FROM people INDEXED BY people_address WHERE account_key=?1
                 AND address IN (?2,(SELECT email FROM owner)) AND photo IS NOT NULL
                 ORDER BY address=(SELECT email FROM owner) DESC,other,resource LIMIT 1",
            )?
            .query_row(params![account.0, address.trim()], |row| row.get(0))
            .optional()?)
    }

    pub fn suggestions(&self, account: AccountKey, prefix: &str) -> Result<Vec<Suggestion>> {
        // Separate prefix ranges let SQLite use each NOCASE index. Resolve names/photos
        // only for the best eight distinct addresses, preferring saved contacts.
        let mut stmt = self.conn.prepare_cached(
            r"WITH matches(address) AS (
            SELECT address FROM contact WHERE account_key=?1 AND address LIKE ?2 ESCAPE '\'
            UNION SELECT address FROM contact WHERE account_key=?1 AND name LIKE ?2 ESCAPE '\'
            UNION SELECT address FROM people WHERE account_key=?1 AND address LIKE ?2 ESCAPE '\'
            UNION SELECT address FROM people WHERE account_key=?1 AND name LIKE ?2 ESCAPE '\'
        ), best AS (
            SELECT m.address,c.name,coalesce(c.frequency,0) AS frequency,coalesce(c.recent,0) AS recent
            FROM matches m LEFT JOIN contact c ON c.account_key=?1 AND c.address=m.address
            ORDER BY frequency DESC,recent DESC,m.address LIMIT 8
        )
        SELECT b.address,coalesce((SELECT name FROM people INDEXED BY people_address
            WHERE account_key=?1 AND address=b.address AND name<>'' ORDER BY other,resource LIMIT 1),b.name,''),
            frequency,recent FROM best b
        ORDER BY frequency DESC,recent DESC,b.address",
        )?;
        let pattern = prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_") + "%";
        let mut rows: Vec<Suggestion> = stmt
            .query_map(params![account.0, pattern], |r| {
                Ok(Suggestion {
                    address: r.get(0)?,
                    name: r.get(1)?,
                    photo: None,
                    frequency: r.get(2)?,
                    recent: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        for row in &mut rows {
            row.photo = self.photo_url(account, &row.address)?;
        }
        Ok(rows)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(default, alias = "otherContacts")]
    connections: Vec<Person>,
    next_page_token: Option<String>,
    next_sync_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Person {
    resource_name: String,
    #[serde(default)]
    metadata: Metadata,
    #[serde(default)]
    email_addresses: Vec<Email>,
    #[serde(default)]
    names: Vec<Name>,
    #[serde(default)]
    photos: Vec<Photo>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Metadata {
    deleted: bool,
    primary: bool,
}

#[derive(Deserialize)]
struct Email {
    value: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Name {
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    metadata: Metadata,
}

#[derive(Deserialize)]
struct Photo {
    url: String,
    #[serde(default)]
    default: bool,
    #[serde(default)]
    metadata: Metadata,
}

#[derive(Clone, Copy)]
pub(super) struct Source {
    account: AccountKey,
    other: bool,
}

pub(super) enum Command {
    Begin(Source, Reply<(i64, Option<String>)>),
    Save {
        source: Source,
        run: i64,
        people: Vec<Person>,
        first: bool,
        full: bool,
        token: Option<String>,
        reply: Reply<()>,
    },
    Clear(Source, Reply<()>),
}

impl Command {
    pub(super) fn apply(self, writer: &mut Writer) {
        let conn = &mut writer.conn;
        match self {
            Self::Begin(source, reply) => drop(reply.send(source.begin(conn))),
            Self::Save { source, run, people, first, full, token, reply } => {
                drop(reply.send(source.save(conn, run, &people, first, full, token.as_deref())));
            }
            Self::Clear(source, reply) => drop(reply.send(source.clear(conn))),
        }
    }
}

const DISCARD: &str = "DELETE FROM people_stage WHERE account_key=? AND other=?";
const CLEAR: &str = "DELETE FROM people WHERE account_key=? AND other=?";

impl Source {
    fn clear(self, conn: &mut Connection) -> Result<()> {
        let tx = conn.transaction()?;
        for sql in [DISCARD, CLEAR, "DELETE FROM people_cursor WHERE account_key=? AND other=?"] {
            tx.execute(sql, params![self.account.0, self.other])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn begin(self, conn: &mut Connection) -> Result<(i64, Option<String>)> {
        let tx = conn.transaction()?;
        let key = params![self.account.0, self.other];
        if !tx.prepare_cached("SELECT 1 FROM account WHERE account_key=?")?.exists([self.account.0])? {
            return Err(StoreError::UnknownAccount(self.account));
        }
        // A later sync, permission revocation or account removal invalidates outstanding pages.
        let cursor = tx.query_row(
            "INSERT INTO people_cursor VALUES(?,?,NULL,random())
            ON CONFLICT DO UPDATE SET run=excluded.run RETURNING run,token",
            key,
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        tx.commit()?;
        Ok(cursor)
    }

    fn save(
        self,
        conn: &mut Connection,
        run: i64,
        people: &[Person],
        first: bool,
        full: bool,
        token: Option<&str>,
    ) -> Result<()> {
        let tx = conn.transaction()?;
        let key = params![self.account.0, self.other];
        if !tx
            .prepare_cached("SELECT 1 FROM people_cursor WHERE account_key=? AND other=? AND run=?")?
            .exists(params![self.account.0, self.other, run])?
        {
            return Err(StoreError::AccountConflict);
        }
        if first {
            tx.execute(DISCARD, key)?;
        }
        {
            let mut reset =
                tx.prepare_cached("DELETE FROM people_stage WHERE account_key=? AND other=? AND resource=?")?;
            let mut insert = tx.prepare_cached("INSERT OR IGNORE INTO people_stage VALUES(?,?,?,?,?,?)")?;
            for person in people {
                reset.execute(params![self.account.0, self.other, person.resource_name])?;
                let name = person
                    .names
                    .iter()
                    .filter(|n| !n.display_name.is_empty())
                    .max_by_key(|n| n.metadata.primary)
                    .map_or("", |n| n.display_name.as_str());
                let photo = person
                    .photos
                    .iter()
                    .filter(|p| !p.default && p.url.starts_with("https://"))
                    .max_by_key(|p| p.metadata.primary)
                    .map(|p| p.url.as_str());
                // Empty address marks removal, including edits dropping the last email.
                let mut addresses = person
                    .email_addresses
                    .iter()
                    .map(|e| e.value.trim())
                    .filter(|a| !person.metadata.deleted && a.contains('@'))
                    .peekable();
                if addresses.peek().is_none() {
                    insert.execute(params![
                        self.account.0,
                        self.other,
                        person.resource_name,
                        "",
                        "",
                        None::<String>
                    ])?;
                }
                for address in addresses {
                    insert.execute(params![self.account.0, self.other, person.resource_name, address, name, photo])?;
                }
            }
        }
        // Publish only complete snapshots/deltas together with their next cursor.
        if let Some(token) = token {
            tx.execute(
                if full {
                    CLEAR
                } else {
                    "DELETE FROM people WHERE account_key=?1 AND other=?2 AND resource IN
                    (SELECT resource FROM people_stage WHERE account_key=?1 AND other=?2)"
                },
                key,
            )?;
            tx.execute(
                "INSERT INTO people SELECT * FROM people_stage WHERE account_key=? AND other=? AND address<>''",
                key,
            )?;
            tx.execute(DISCARD, key)?;
            tx.execute(
                "UPDATE people_cursor SET token=? WHERE account_key=? AND other=?",
                params![token, self.account.0, self.other],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

impl Store {
    pub fn clear_people(&self, account: AccountKey, other: bool) -> Result<()> {
        self.call(|reply| StoreMsg::People(Command::Clear(Source { account, other }, reply)))
    }

    pub fn sync_people(
        &self,
        account: AccountKey,
        other: bool,
        mut fetch: impl FnMut(&str) -> std::result::Result<String, ApiError>,
    ) -> std::result::Result<(), SyncError> {
        let source = Source { account, other };
        let endpoint = if other { "otherContacts?readMask" } else { "people/me/connections?personFields" };
        let (run, mut token) =
            self.call(|reply| StoreMsg::People(Command::Begin(source, reply))).map_err(SyncError::Store)?;
        'sync: loop {
            let full = token.is_none();
            let mut base = format!(
                "https://people.googleapis.com/v1/{endpoint}=names,emailAddresses,photos,metadata&pageSize=100&requestSyncToken=true"
            );
            if let Some(token) = &token {
                base.push_str("&syncToken=");
                base.push_str(&encode(token));
            }
            let mut url = base.clone();
            loop {
                let page: Page = match fetch(&url) {
                    Ok(body) => serde_json::from_str(&body).map_err(|e| SyncError::Decode(e.to_string()))?,
                    Err(ApiError::Permanent(410)) if !full => {
                        token = None;
                        continue 'sync;
                    }
                    Err(e) => return Err(SyncError::Api(e)),
                };
                let next = page.next_page_token.filter(|t| !t.is_empty());
                let token = if next.is_none() {
                    Some(
                        page.next_sync_token
                            .filter(|t| !t.is_empty())
                            .ok_or_else(|| SyncError::Decode("missing nextSyncToken".into()))?,
                    )
                } else {
                    None
                };
                self.call(|reply| {
                    StoreMsg::People(Command::Save {
                        source,
                        run,
                        people: page.connections,
                        first: url == base,
                        full,
                        token,
                        reply,
                    })
                })
                .map_err(SyncError::Store)?;
                let Some(next) = next else { return Ok(()) };
                url = format!("{base}&pageToken={}", encode(&next));
            }
        }
    }
}
