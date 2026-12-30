// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Search projections. Only the writer replaces a Gmail hit set; readers never wait for a request.
use super::{AccountKey, Connection, Reader, Result, Store, StoreMsg, ThreadKey, ThreadRow, params};
use crate::{model::MessageMeta, search};
use rusqlite::{OptionalExtension, functions::FunctionFlags, params_from_iter, types::Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn register(conn: &Connection) -> Result<()> {
    conn.create_scalar_function(
        "mail_text",
        1,
        FunctionFlags::SQLITE_DETERMINISTIC | FunctionFlags::SQLITE_UTF8,
        |ctx| {
            let Some(bytes) = ctx.get_raw(0).as_blob_or_null()? else { return Ok(String::new()) };
            let text = zstd::decode_all(bytes).map_err(|e| rusqlite::Error::UserFunctionError(Box::new(e)))?;
            Ok(String::from_utf8_lossy(&text).into_owned())
        },
    )?;
    Ok(())
}

pub(super) fn initialize(conn: &mut Connection) -> Result<()> {
    register(conn)?;
    if conn.table_exists(None, "people_cursor")? {
        return Ok(());
    }
    let tx = conn.transaction()?;
    if !tx.table_exists(None, "search_hit")? {
        tx.execute_batch(include_str!("search.sql"))?;
        tx.execute("INSERT INTO fts(fts) VALUES('rebuild')", [])?;
    }
    tx.execute_batch(super::people::SCHEMA)?;
    {
        let mut stmt = tx.prepare(
            "SELECT account_key,gm_id,from_name,recipients,cc,bcc,
            instr(' '||labels_server||' ',' SENT ')>0,internal_ts FROM message",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let fields = [row.get::<_, String>(2)?, row.get(3)?, row.get(4)?, row.get(5)?];
            project(
                &tx,
                AccountKey(row.get(0)?),
                &row.get::<_, String>(1)?,
                fields.each_ref().map(String::as_str),
                row.get::<_, bool>(6)?.then_some(row.get(7)?),
            )?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(super) fn contacts(conn: &Connection, account: AccountKey, m: &MessageMeta) -> Result<()> {
    project(
        conn,
        account,
        &m.gm_id,
        [&m.from, &m.to, &m.cc, &m.bcc],
        m.labels.contains("SENT").then_some(m.internal_ts),
    )
}

fn project(conn: &Connection, account: AccountKey, id: &str, fields: [&str; 4], sent: Option<i64>) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO contact(account_key,address,name) VALUES(?,?,?) ON CONFLICT DO UPDATE SET name=excluded.name
        WHERE contact.name='' AND excluded.name<>''",
    )?;
    conn.prepare_cached("DELETE FROM contact_sent WHERE account_key=? AND gm_id=?")?.execute(params![account.0, id])?;
    let mut insert = conn.prepare_cached("INSERT OR IGNORE INTO contact_sent VALUES(?,?,?,?)")?;
    for (i, field) in fields.into_iter().enumerate() {
        let mut quoted = false;
        for item in field.split(|ch| {
            if ch == '"' {
                quoted = !quoted;
            }
            ch == ',' && !quoted
        }) {
            let (name, address) = item.trim().strip_suffix('>').and_then(|s| s.rsplit_once('<')).unwrap_or(("", item));
            if address.contains('@') {
                stmt.execute(params![account.0, address.trim(), name.trim().trim_matches('"')])?;
                if let Some(ts) = sent.filter(|_| i != 0) {
                    insert.execute(params![account.0, id, address.trim(), ts])?;
                }
            }
        }
    }
    Ok(())
}

impl Store {
    pub(crate) fn search_hits(
        &self,
        account: AccountKey,
        query: String,
        ids: Vec<String>,
        append: bool,
        next: Option<String>,
    ) -> Result<()> {
        self.call(|reply| StoreMsg::SearchHits { account, query, ids, append, next, reply })
    }

    pub fn clear_search_hits(&self, account: AccountKey) -> Result<()> {
        self.call(|reply| StoreMsg::ClearSearch { account, reply })
    }
}

pub(super) fn clear(conn: &mut Connection, account: AccountKey) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM search_hit WHERE account_key=?", [account.0])?;
    tx.execute("DELETE FROM search_cursor WHERE account_key=?", [account.0])?;
    tx.commit()?;
    Ok(())
}

pub(super) fn save_hits(
    conn: &mut Connection,
    account: AccountKey,
    query: &str,
    ids: &[String],
    append: bool,
    next: Option<&str>,
) -> Result<()> {
    let tx = conn.transaction()?;
    if !append {
        tx.execute("DELETE FROM search_hit WHERE account_key=? AND query_norm=?", params![account.0, query])?;
    }
    // A queued archive must win over a stale in:inbox result from Gmail.
    tx.execute(
        "INSERT INTO search_hit
        SELECT ?1,?2,m.thread_key,unixepoch(),max(m.internal_ts) FROM json_each(?3) hit
        CROSS JOIN message m ON m.account_key=?1 AND m.gm_id=hit.value
        WHERE m.labels_visible=m.labels_server GROUP BY m.thread_key
        ON CONFLICT(account_key,query_norm,thread_key) DO UPDATE SET
          sort_ts=max(search_hit.sort_ts,excluded.sort_ts),fetched_at=excluded.fetched_at",
        params![account.0, query, serde_json::json!(ids).to_string()],
    )?;
    tx.execute("INSERT OR REPLACE INTO search_cursor VALUES(?,?,?,unixepoch())", params![account.0, query, next])?;
    tx.commit()?;
    Ok(())
}

fn statement(q: &search::Query, accounts: &[AccountKey], limit: usize) -> (String, Vec<Value>) {
    let (sql, mut values) = search::to_sql(q, accounts.len());
    values.extend(accounts.iter().map(|a| a.0.into()));
    values.push(i64::try_from(limit).unwrap_or(i64::MAX).into());
    (sql, values)
}

fn thread(row: &rusqlite::Row<'_>) -> rusqlite::Result<ThreadRow> {
    Ok(ThreadRow {
        time: row.get(0)?,
        thread: ThreadKey(row.get(1)?),
        subject: row.get(2)?,
        participants: row.get(3)?,
        snippet: row.get(4)?,
        msg_count: row.get(5)?,
        unread: row.get(6)?,
        woken: row.get(7)?,
    })
}

const HITS: &str = "SELECT h.sort_ts,t.thread_key,t.subject,t.participants,t.snippet,t.msg_count,t.unread,t.woken
    FROM search_hit h JOIN thread t ON t.thread_key=h.thread_key AND t.account_key=h.account_key
    WHERE h.account_key=? AND h.query_norm=? AND h.fetched_at>unixepoch()-604800 ORDER BY 1 DESC,2 DESC LIMIT ?";

pub const SEARCH_PAGE: usize = 25;

#[derive(Debug)]
pub struct SearchPage {
    pub rows: Vec<ThreadRow>,
    pub local_more: bool,
    pub first: Vec<AccountKey>,
    pub next: BTreeMap<AccountKey, String>,
}

impl Reader {
    /// Look one thread past the visible prefix. Gmail's page size counts messages,
    /// so neither a full response nor its length tells us whether another thread exists.
    pub fn search_page(&self, accounts: &[AccountKey], query: &str, limit: usize) -> Result<SearchPage> {
        let query = search::normalize(query);
        let mut rows = self.search(accounts, &query, limit + 1)?.unwrap_or_default();
        let local_more = rows.len() > limit;
        rows.truncate(limit);
        let server_only = search::parse(&query).is_none();
        let mut first = Vec::new();
        let mut next = BTreeMap::new();
        let mut cursor = self.conn.prepare_cached(
            "SELECT next_token FROM search_cursor
            WHERE account_key=?1 AND query_norm=?2 AND fetched_at>unixepoch()-604800",
        )?;
        for &account in accounts {
            let saved: Option<Option<String>> = cursor.query_row(params![account.0, query], |r| r.get(0)).optional()?;
            if server_only {
                if saved.is_none() && !self.conn.prepare_cached("SELECT 1 FROM search_hit WHERE account_key=? AND query_norm=? AND fetched_at>unixepoch()-604800")?.exists(params![account.0,query])? {
                    first.push(account);
                }
            } else if rows.len() < 5 {
                first.push(account);
            }
            if let Some(Some(token)) = saved {
                next.insert(account, token);
            }
        }
        Ok(SearchPage { rows, local_more, first, next })
    }

    pub fn search_plan(&self, accounts: &[AccountKey], query: &str, limit: usize) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        if let Some(q) = search::parse(query) {
            let (sql, values) = statement(&q, accounts, limit);
            let mut stmt = self.conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
            for row in stmt.query_map(params_from_iter(values), |r| r.get(3))? {
                lines.push(row?);
            }
        }
        let mut stmt = self.conn.prepare(&format!("EXPLAIN QUERY PLAN {HITS}"))?;
        for row in stmt.query_map(params![1, query, limit], |r| r.get(3))? {
            lines.push(row?);
        }
        Ok(lines)
    }

    /// `None` means Gmail-only syntax with no previously downloaded matches.
    pub fn search(&self, accounts: &[AccountKey], query: &str, limit: usize) -> Result<Option<Vec<ThreadRow>>> {
        let query = search::normalize(query);
        let parsed = search::parse(&query);
        let mut rows = Vec::new();
        if let Some(q) = &parsed {
            let (sql, values) = statement(q, accounts, limit);
            let mut stmt = self.conn.prepare_cached(&sql)?;
            for row in stmt.query_map(params_from_iter(values), thread)? {
                rows.push(row?);
            }
        }
        let mut hits = self.conn.prepare_cached(HITS)?;
        let n = rows.len();
        for account in accounts {
            for row in hits.query_map(params![account.0, query, limit], thread)? {
                rows.push(row?);
            }
        }
        if rows.len() != n {
            rows.sort_unstable_by_key(|r| std::cmp::Reverse((r.time, r.thread)));
            let mut seen = BTreeSet::new();
            rows.retain(|r| seen.insert(r.thread));
            rows.truncate(limit);
        }
        Ok((parsed.is_some() || !rows.is_empty()).then_some(rows))
    }

    pub fn contact_suggestions(&self, account: AccountKey, prefix: &str) -> Result<Vec<String>> {
        Ok(self.suggestions(account, prefix)?.into_iter().map(|s| s.address).collect())
    }
}
