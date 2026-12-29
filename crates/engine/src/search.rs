//! Local search: the subset of Gmail's search operators the cache can answer, turned into
//! SQL over `message` plus an FTS5 `MATCH` in a subquery. Shared with the `KRunner` helper.

use rusqlite::types::Value;

/// A parsed local query. Every condition must hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    /// FTS5 terms, each with the column it is limited to, if any.
    terms: Vec<(Option<&'static str>, String)>,
    /// Label ids the message must carry (`in:`, `label:`, `is:starred`, `is:unread`).
    labels: Vec<String>,
    /// Label ids the message must not carry (`is:read`).
    without: Vec<String>,
    has_attachment: bool,
    /// Milliseconds since the epoch, UTC midnight of the given day.
    before: Option<i64>,
    after: Option<i64>,
}

/// Parses a query, or returns `None` when it needs the server: negation, `OR`, or an
/// operator outside `from:`, `subject:`, `is:`, `in:`, `label:` (system labels),
/// `has:attachment`, `before:`, and `after:`.
#[must_use]
pub fn parse(query: &str) -> Option<Query> {
    let mut q = Query::default();
    for word in words(query) {
        if word.starts_with('-') || word == "OR" || word.starts_with('{') || word.starts_with('(') {
            return None;
        }
        let Some((key, value)) = word.split_once(':').filter(|(k, _)| !k.is_empty() && !k.contains('"')) else {
            q.terms.push((None, word.trim_matches('"').to_owned()));
            continue;
        };
        let value = value.trim_matches('"');
        match (key.to_ascii_lowercase().as_str(), value.to_ascii_lowercase().as_str()) {
            ("from", _) => q.terms.push((Some("people"), value.to_owned())),
            ("subject", _) => q.terms.push((Some("subject"), value.to_owned())),
            ("is", "unread") => q.labels.push("UNREAD".into()),
            ("is", "read") => q.without.push("UNREAD".into()),
            ("is", "starred") => q.labels.push("STARRED".into()),
            ("is", "important") => q.labels.push("IMPORTANT".into()),
            ("in" | "label", l @ ("inbox" | "sent" | "starred" | "important" | "spam" | "trash" | "draft")) => {
                q.labels.push(l.to_ascii_uppercase());
            }
            ("has", "attachment") => q.has_attachment = true,
            ("before", d) => q.before = Some(day_ms(d)?),
            ("after", d) => q.after = Some(day_ms(d)?),
            _ => return None,
        }
    }
    Some(q)
}

/// Splits on whitespace, keeping `"quoted phrases"` (also after `key:`) as one word.
fn words(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in query.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `2026/12/29` or `2026-12-29` as milliseconds at UTC midnight.
fn day_ms(d: &str) -> Option<i64> {
    let mut parts = d.split(['/', '-']).map(str::parse::<i64>);
    let (y, m, day) = (parts.next()?.ok()?, parts.next()?.ok()?, parts.next()?.ok()?);
    if parts.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400_000)
}

/// FTS5 text with every term quoted, so user input can't use FTS5 syntax.
fn match_expr(terms: &[(Option<&'static str>, String)]) -> String {
    terms
        .iter()
        .map(|(col, t)| {
            let quoted = format!("\"{}\"", t.replace('"', "\"\""));
            col.map_or(quoted.clone(), |c| format!("{c} : {quoted}"))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// SQL and its leading parameters. The caller appends one value per account, then the limit.
#[must_use]
pub fn to_sql(q: &Query, accounts: usize) -> (String, Vec<Value>) {
    let mut sql = String::from(
        "SELECT MAX(m.internal_ts), t.thread_key, t.subject, t.participants, t.snippet, t.msg_count, t.unread,
                t.woken
         FROM message m JOIN thread t ON t.thread_key = m.thread_key WHERE 1",
    );
    let mut values: Vec<Value> = Vec::new();
    let terms: Vec<_> = q.terms.iter().filter(|(_, t)| !t.is_empty()).cloned().collect();
    if !terms.is_empty() {
        sql.push_str(" AND m.msg_key IN (SELECT rowid FROM fts WHERE fts MATCH ?)");
        values.push(match_expr(&terms).into());
    }
    for l in &q.labels {
        sql.push_str(" AND ' ' || m.labels_visible || ' ' LIKE ?");
        values.push(format!("% {l} %").into());
    }
    for l in &q.without {
        sql.push_str(" AND ' ' || m.labels_visible || ' ' NOT LIKE ?");
        values.push(format!("% {l} %").into());
    }
    if q.has_attachment {
        sql.push_str(" AND EXISTS (SELECT 1 FROM attachment a WHERE a.msg_key = m.msg_key)");
    }
    if let Some(t) = q.before {
        sql.push_str(" AND m.internal_ts < ?");
        values.push(t.into());
    }
    if let Some(t) = q.after {
        sql.push_str(" AND m.internal_ts >= ?");
        values.push(t.into());
    }
    sql.push_str(" AND m.account_key IN (");
    sql.push_str(&vec!["?"; accounts].join(", "));
    sql.push_str(") GROUP BY t.thread_key ORDER BY 1 DESC, 2 DESC LIMIT ?");
    (sql, values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operators_parse_and_unknown_or_negated_queries_go_to_the_server() {
        let q = parse(r#"from:ann subject:"q3 plan" budget is:unread in:inbox after:2026/01/31"#).unwrap();
        assert_eq!(
            match_expr(&q.terms),
            r#"people : "ann" subject : "q3 plan" "budget""#,
            "phrases stay together and every term is quoted"
        );
        assert_eq!(q.labels, ["UNREAD", "INBOX"]);
        // 2026-01-31 is day 20,484 after the epoch.
        assert_eq!(q.after, Some(20_484 * 86_400_000));
        assert_eq!(day_ms("1970-01-01"), Some(0));
        assert_eq!(day_ms("2000/03/01"), Some(11_017 * 86_400_000));
        for server_only in ["-from:ann", "a OR b", "larger:5M", "label:work", "older_than:1y", "after:2026/13/01"] {
            assert_eq!(parse(server_only), None, "{server_only}");
        }
        // FTS5 syntax in user text is quoted, not interpreted.
        assert_eq!(match_expr(&parse(r#"NEAR(a b) x"y"#).unwrap().terms), r#""NEAR(a" "b)" "x""y""#);
    }
}
