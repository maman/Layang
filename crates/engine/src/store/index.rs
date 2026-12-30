//! Search projections. Only the writer replaces a Gmail hit set; readers never wait for a request.
use super::{AccountKey, Connection, Reader, Result, Store, StoreMsg, ThreadKey, ThreadRow, params};
use crate::search;
use rusqlite::{functions::FunctionFlags, params_from_iter, types::Value};
use std::collections::BTreeSet;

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
    if conn.table_exists(None, "search_hit")? {
        return Ok(());
    }
    let tx = conn.transaction()?;
    tx.execute_batch(include_str!("search.sql"))?;
    tx.execute("INSERT INTO fts(fts) VALUES('rebuild')", [])?;
    {
        let mut stmt = tx.prepare("SELECT account_key,from_name,recipients FROM message")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            contacts(&tx, AccountKey(row.get(0)?), &row.get::<_, String>(1)?, &row.get::<_, String>(2)?)?;
        }
    }
    tx.commit()?;
    Ok(())
}

pub(super) fn contacts(conn: &Connection, account: AccountKey, from: &str, to: &str) -> Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO contact VALUES(?,?,?) ON CONFLICT DO UPDATE SET name=excluded.name
        WHERE contact.name='' AND excluded.name<>''",
    )?;
    let mut quoted = false;
    for field in [from, to] {
        for item in field.split(|ch| {
            if ch == '"' {
                quoted = !quoted;
            }
            ch == ',' && !quoted
        }) {
            let (name, address) = item.trim().strip_suffix('>').and_then(|s| s.rsplit_once('<')).unwrap_or(("", item));
            if address.contains('@') {
                stmt.execute(params![account.0, address.trim(), name.trim().trim_matches('"')])?;
            }
        }
    }
    Ok(())
}

impl Store {
    pub(crate) fn search_hits(&self, account: AccountKey, query: String, ids: Vec<String>) -> Result<()> {
        self.call(|reply| StoreMsg::SearchHits { account, query, ids, reply })
    }

    pub fn clear_search_hits(&self, account: AccountKey) -> Result<()> {
        self.call(|reply| StoreMsg::ClearSearch { account, reply })
    }
}

pub(super) fn save_hits(conn: &mut Connection, account: AccountKey, query: &str, ids: &[String]) -> Result<()> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM search_hit WHERE account_key=? AND query_norm=?", params![account.0, query])?;
    // A queued archive must win over a stale in:inbox result from Gmail.
    tx.execute(
        "INSERT INTO search_hit
        SELECT ?1,?2,m.thread_key,unixepoch(),max(m.internal_ts) FROM json_each(?3) hit
        CROSS JOIN message m ON m.account_key=?1 AND m.gm_id=hit.value
        WHERE m.labels_visible=m.labels_server GROUP BY m.thread_key",
        params![account.0, query, serde_json::json!(ids).to_string()],
    )?;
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

impl Reader {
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
        let mut stmt = self.conn.prepare_cached(r"SELECT address FROM contact WHERE account_key=?1 AND address LIKE ?2 ESCAPE '\'
            UNION SELECT address FROM contact WHERE account_key=?1 AND name LIKE ?2 ESCAPE '\' ORDER BY address LIMIT 8")?;
        let pattern = prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_") + "%";
        Ok(stmt.query_map(params![account.0, pattern], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
}
