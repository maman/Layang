// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Gmail queries over the local message cache. Unsupported syntax stays on the server.

use rusqlite::types::Value;

/// Only whitespace outside phrases is insignificant. In particular, case matters for `OR`.
#[must_use]
pub fn normalize(raw: &str) -> String {
    let mut out = String::new();
    let (mut quoted, mut escaped, mut space) = (false, false, false);
    for c in raw.chars() {
        if !quoted && c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        if c == '"' && !escaped {
            quoted = !quoted;
        }
        escaped = quoted && !escaped && c == '\\';
        out.push(c);
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    conditions: Vec<Expr>,
    anywhere: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Expr {
    And(Vec<Self>),
    Or(Vec<Self>),
    Not(Box<Self>),
    Match(String),
    Flag(&'static str),
    Compare(&'static str, i64),
    Relative(&'static str, String),
    Label(String),
    UserLabel(String),
    Snoozed,
    All,
}

#[derive(Debug, PartialEq, Eq)]
enum Token {
    Open(char),
    Close(char),
    Minus,
    Or,
    Word(String),
    Phrase(String),
}

fn lex(raw: &str) -> Option<Vec<Token>> {
    if raw.len() > 8192 || raw.contains('\0') {
        return None;
    }
    let mut tokens = Vec::new();
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        tokens.push(match c {
            c if c.is_whitespace() => continue,
            '(' | '{' => Token::Open(if c == '(' { ')' } else { '}' }),
            '}' | ')' => Token::Close(c),
            '-' => Token::Minus,
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => s.push(chars.next()?),
                        c => s.push(c),
                    }
                }
                Token::Phrase(s)
            }
            _ => {
                let mut word = c.to_string();
                while let Some(next) = chars.next_if(|x| !x.is_whitespace() && !"(){}\"".contains(*x)) {
                    word.push(next);
                }
                if word == "OR" { Token::Or } else { Token::Word(word) }
            }
        });
        if tokens.len() > 128 {
            return None;
        }
    }
    Some(tokens)
}

/// Split simple conjunctions into Gmail filter fields. Moving a term out of an
/// alternative or grouping can change which messages the filter acts on.
#[must_use]
pub fn filter_criteria(raw: &str) -> serde_json::Value {
    let fallback = || serde_json::json!({"query": raw});
    let Some(tokens) = lex(raw) else { return fallback() };
    if raw.contains('\\') {
        return fallback();
    }
    let mut criteria = serde_json::json!({});
    let mut words = Vec::new();
    let mut tokens = tokens.into_iter();
    while let Some(token) = tokens.next() {
        let (field, value) = match token {
            Token::Word(word) if word.eq_ignore_ascii_case("has:attachment") => {
                criteria["hasAttachment"] = true.into();
                continue;
            }
            Token::Word(word) => {
                if matches!(word.as_str(), "AND" | "AROUND") {
                    return fallback();
                }
                let Some((key, value)) = word.split_once(':') else {
                    words.push(word);
                    continue;
                };
                let field = match key.to_ascii_lowercase().as_str() {
                    "from" => "from",
                    "to" => "to",
                    "subject" => "subject",
                    _ => return fallback(),
                };
                let value = if value.is_empty() {
                    let Some(Token::Phrase(s)) = tokens.next() else { return fallback() };
                    s
                } else {
                    value.to_owned()
                };
                (field, value)
            }
            Token::Minus => match tokens.next() {
                Some(Token::Word(s)) if !s.contains(':') => ("negatedQuery", s),
                Some(Token::Phrase(s)) => ("negatedQuery", format!("\"{s}\"")),
                _ => return fallback(),
            },
            Token::Phrase(s) => {
                words.push(format!("\"{s}\""));
                continue;
            }
            _ => return fallback(),
        };
        if value.trim().is_empty() || !criteria[field].is_null() {
            return fallback();
        }
        criteria[field] = value.into();
    }
    if !words.is_empty() {
        criteria["query"] = words.join(" ").into();
    }
    criteria
}

struct Parser {
    tokens: std::iter::Peekable<std::vec::IntoIter<Token>>,
    anywhere: bool,
    unsupported: bool,
}

impl Parser {
    // Gmail's OR joins adjacent operands; braces make all siblings alternatives.
    fn group(&mut self, end: Option<char>, field: &str, negative: bool, depth: usize) -> Option<Vec<Expr>> {
        if depth > 16 {
            return None;
        }
        let mut terms = Vec::new();
        while !matches!(self.tokens.peek(), None | Some(Token::Close(_))) {
            let mut alternatives = vec![self.atom(field, negative, depth)?];
            while self.tokens.next_if_eq(&Token::Or).is_some() {
                alternatives.push(self.atom(field, negative, depth)?);
            }
            terms.push(combine(alternatives, true)?);
        }
        if self.tokens.next() != end.map(Token::Close) || (end.is_some() && terms.is_empty()) {
            return None;
        }
        Some(terms)
    }

    fn atom(&mut self, inherited: &str, negative: bool, depth: usize) -> Option<Expr> {
        let minus = self.tokens.next_if_eq(&Token::Minus).is_some();
        let negative = negative ^ minus;
        let mut token = self.tokens.next()?;
        let mut field = inherited.to_owned();
        if let Token::Word(word) = &token {
            if word == "AROUND" || word == "AND" {
                self.unsupported = true;
            }
            if let Some((key, value)) = word.split_once(':') {
                if key.is_empty() || !inherited.is_empty() {
                    return None;
                }
                field = key.to_ascii_lowercase();
                token = if value.is_empty() { self.tokens.next()? } else { Token::Word(value.to_owned()) };
            }
        }
        let expr = match token {
            Token::Open(close) => combine(self.group(Some(close), &field, negative, depth + 1)?, close == '}')?,
            Token::Word(s) | Token::Phrase(s) if !s.trim().is_empty() => {
                let lower = s.to_ascii_lowercase();
                if !negative
                    && matches!(field.as_str(), "in" | "label")
                    && matches!(lower.as_str(), "spam" | "trash" | "anywhere")
                {
                    self.anywhere = true;
                }
                // Keep parsing server-only queries to determine includeSpamTrash.
                condition(&field, &s, &lower).unwrap_or_else(|| {
                    self.unsupported = true;
                    Expr::All
                })
            }
            _ => return None,
        };
        Some(if minus { Expr::Not(Box::new(expr)) } else { expr })
    }
}

// Submit text-only subtrees as one FTS expression, including field-scoped OR groups.
fn combine(mut items: Vec<Expr>, or: bool) -> Option<Expr> {
    if items.len() == 1 {
        return items.pop();
    }
    merge_matches(&mut items, or);
    if items.len() == 1 {
        items.pop()
    } else if or {
        Some(Expr::Or(items))
    } else {
        Some(Expr::And(items))
    }
}

fn merge_matches(items: &mut Vec<Expr>, or: bool) {
    if !or && items.iter().any(|e| matches!(e, Expr::And(_))) {
        let nested = std::mem::take(items);
        for item in nested {
            if let Expr::And(terms) = item {
                items.extend(terms);
            } else {
                items.push(item);
            }
        }
    }
    let mut text = Vec::new();
    items.retain(|item| {
        if let Expr::Match(s) = item {
            text.push(s.clone());
            false
        } else {
            true
        }
    });
    if !text.is_empty() {
        let separator = if or { " OR " } else { " AND " };
        items.push(Expr::Match(format!("({})", text.join(separator))));
    }
}

fn read(raw: &str) -> Option<(Query, bool)> {
    let mut parser = Parser { tokens: lex(raw)?.into_iter().peekable(), anywhere: false, unsupported: false };
    let mut conditions = parser.group(None, "", false, 0)?;
    merge_matches(&mut conditions, false);
    Some((Query { conditions, anywhere: parser.anywhere }, parser.unsupported))
}

/// `None` means the query cannot be answered locally.
#[must_use]
pub fn parse(raw: &str) -> Option<Query> {
    let (query, unsupported) = read(raw)?;
    (!unsupported).then_some(query)
}

/// Also works for server-only operators alongside explicit Spam/Trash scopes.
#[must_use]
pub fn include_spam_trash(raw: &str) -> bool {
    read(raw).is_some_and(|(query, _)| query.anywhere)
}

fn condition(field: &str, value: &str, lower: &str) -> Option<Expr> {
    let column = match field {
        "" => "",
        "from" => "sender",
        "to" => "recipients",
        "cc" => "cc",
        "bcc" => "bcc",
        "subject" => "subject",
        "filename" => "filenames",
        "list" => "list_id",
        "deliveredto" => "delivered_to",
        "rfc822msgid" => "rfc822_id",
        _ => return filter(field, value, lower),
    };
    let phrase = value.replace('"', "\"\"");
    Some(Expr::Match(if column.is_empty() { format!("\"{phrase}\"") } else { format!("{column} : \"{phrase}\"") }))
}

fn filter(field: &str, value: &str, lower: &str) -> Option<Expr> {
    Some(match (field, lower) {
        ("is" | "in" | "label", "unread") => Expr::Flag("unread=1"),
        ("is" | "in" | "label", "read") => Expr::Flag("unread=0"),
        ("is" | "in" | "label", "starred") => Expr::Flag("starred=1"),
        ("is" | "in" | "label", "important") => Expr::Flag("important=1"),
        ("is" | "in", "snoozed") => Expr::Snoozed,
        ("has", "attachment") => Expr::Flag("has_attachment=1"),
        ("has", "drive") => Expr::Flag("has_drive=1"),
        ("has", "userlabels") => Expr::Flag("has_userlabels=1"),
        ("has", "nouserlabels") => Expr::Flag("has_userlabels=0"),
        ("in", "anywhere" | "all") => Expr::All,
        ("in" | "label", "drafts") => Expr::Label("DRAFT".into()),
        ("in" | "label", "inbox" | "sent" | "draft" | "spam" | "trash" | "chat" | "muted") => {
            Expr::Label(lower.to_ascii_uppercase())
        }
        ("label", _) => Expr::UserLabel(value.to_owned()),
        ("category", "personal" | "primary") => Expr::Label("CATEGORY_PERSONAL".into()),
        ("category", "social" | "promotions" | "updates" | "forums") => {
            Expr::Label(format!("CATEGORY_{}", lower.to_ascii_uppercase()))
        }
        ("after", _) => Expr::Compare("internal_ts >=", day_ms(value)?),
        ("before", _) => Expr::Compare("internal_ts <", day_ms(value)?),
        ("older_than" | "newer_than", _) => {
            let (number, unit) = lower.split_at_checked(lower.len().checked_sub(1)?)?;
            let unit = match unit {
                "d" => "days",
                "m" => "months",
                "y" => "years",
                _ => return None,
            };
            let count = number.parse::<u32>().ok()?;
            if count == 0 || count > 9999 {
                return None;
            }
            Expr::Relative(if field == "older_than" { "<" } else { ">=" }, format!("-{count} {unit}"))
        }
        ("larger" | "size", _) => Expr::Compare("size_estimate >", bytes(lower)?),
        ("smaller", _) => Expr::Compare("size_estimate <", bytes(lower)?),
        _ => return None,
    })
}

fn bytes(size: &str) -> Option<i64> {
    let size = size.strip_suffix('b').unwrap_or(size);
    let (number, scale) = match size.as_bytes().last()? {
        b'k' => (&size[..size.len() - 1], 1024),
        b'm' => (&size[..size.len() - 1], 1024 * 1024),
        b'g' => (&size[..size.len() - 1], 1024 * 1024 * 1024),
        _ => (size, 1),
    };
    i64::try_from(number.parse::<u64>().ok()?).ok()?.checked_mul(scale)
}

/// Gmail date literals use midnight PST (08:00 UTC); numeric dates are epoch seconds.
fn day_ms(d: &str) -> Option<i64> {
    if d.bytes().all(|c| c.is_ascii_digit()) {
        return d.parse::<i64>().ok()?.checked_mul(1000);
    }
    let separator = if d.contains('/') { '/' } else { '-' };
    let mut parts = d.split(separator);
    let year = parts.next()?;
    let y = year.parse::<i64>().ok()?;
    let m = parts.next()?.parse::<i64>().ok()?;
    let day = parts.next()?.parse::<i64>().ok()?;
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let max_day = match m {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if parts.next().is_some() || year.len() != 4 || y < 1 || !(1..=max_day).contains(&day) {
        return None;
    }
    // Days from 1970-01-01 in the proleptic Gregorian calendar (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400_000 + 28_800_000)
}

#[derive(Default)]
struct Sql {
    values: Vec<Value>,
    labels: Vec<String>,
}

impl Sql {
    fn bind(&mut self, value: impl Into<Value>) -> String {
        self.values.push(value.into());
        format!("?{}", self.values.len())
    }

    fn predicate(&mut self, expr: &Expr) -> String {
        match expr {
            Expr::And(items) | Expr::Or(items) => {
                let join = if matches!(expr, Expr::And(_)) { " AND " } else { " OR " };
                let parts: Vec<_> = items.iter().map(|item| self.predicate(item)).collect();
                format!("({})", parts.join(join))
            }
            Expr::Not(item) => format!("NOT ({})", self.predicate(item)),
            Expr::Match(text) => {
                format!("EXISTS (SELECT 1 FROM fts WHERE rowid=m.msg_key AND fts MATCH {})", self.bind(text.clone()))
            }
            Expr::Flag(test) => format!("m.{test}"),
            Expr::Compare(test, n) => format!("m.{test} {}", self.bind(*n)),
            Expr::Relative(op, modifier) => {
                format!("m.internal_ts {op} unixepoch('now', {}, 'floor') * 1000", self.bind(modifier.clone()))
            }
            Expr::Label(id) => {
                format!("instr(' ' || m.labels_visible || ' ', ' ' || {} || ' ') > 0", self.bind(id.clone()))
            }
            Expr::UserLabel(name) => {
                let arg = self.bind(name.clone());
                let table = format!("label{}", self.labels.len());
                self.labels.push(format!("{table} AS MATERIALIZED (
                    SELECT a.account_key, j.value ->> 0 AS id FROM accounts a
                    JOIN setting s ON s.key = CASE a.account_key WHEN 1 THEN 'labels' ELSE a.account_key || ':labels' END
                    JOIN json_each(CASE WHEN json_valid(s.value) THEN s.value END) j
                    WHERE j.value ->> 1 = {arg} COLLATE NOCASE OR j.value ->> 0 = {arg} COLLATE NOCASE)"));
                format!(
                    "EXISTS (SELECT 1 FROM {table} l WHERE l.account_key=m.account_key
                    AND instr(' ' || m.labels_visible || ' ', ' ' || l.id || ' ') > 0)"
                )
            }
            Expr::Snoozed => "m.thread_key IN (SELECT thread_key FROM snooze WHERE tombstone=0)".into(),
            Expr::All => "1".into(),
        }
    }
}

fn text_page(mut tables: Vec<String>, args: &[String], arg: &str, filters: &[String], limit: usize) -> String {
    let recent = args
        .iter()
        .map(|key| format!("SELECT msg_key,internal_ts,thread_key FROM message WHERE account_key={key}"))
        .collect::<Vec<_>>()
        .join(" UNION ALL ");
    // Backfill can insert old messages last. Bound the posting scan by actual rowids
    // and exclude ties at the cutoff: some of those may lie outside this range.
    tables.push(format!("recent AS MATERIALIZED ({recent} ORDER BY internal_ts DESC,thread_key DESC LIMIT 1536)"));
    let matches = format!(
        "SELECT max(m.internal_ts) AS ts,m.thread_key FROM fts CROSS JOIN message m
        WHERE fts MATCH {arg} AND m.msg_key=fts.rowid AND {}",
        filters.join(" AND ")
    );
    tables.push(format!(
        "page AS MATERIALIZED ({matches}
        AND fts.rowid BETWEEN (SELECT min(msg_key) FROM recent) AND (SELECT max(msg_key) FROM recent)
        AND m.internal_ts > (SELECT min(internal_ts) FROM recent) GROUP BY m.thread_key)"
    ));
    tables.push(format!(
        "results AS (SELECT * FROM page WHERE (SELECT count(*) FROM page)>=?{limit}
        UNION ALL {matches} AND (SELECT count(*) FROM page)<?{limit} GROUP BY m.thread_key
        ORDER BY 1 DESC,2 DESC LIMIT ?{limit})"
    ));
    format!(
        "WITH {} SELECT results.ts,t.thread_key,t.subject,t.participants,t.snippet,t.msg_count,t.unread,t.woken
        FROM results CROSS JOIN thread t ON t.thread_key=results.thread_key ORDER BY 1 DESC,2 DESC",
        tables.join(",")
    )
}

/// One row per thread, ordered by its newest matching message. Append account keys then LIMIT
/// to the returned parameters. Numbered slots let the newer-message check reuse the same values.
#[must_use]
pub fn to_sql(q: &Query, accounts: usize) -> (String, Vec<Value>) {
    let mut sql = Sql::default();
    let mut filters = Vec::new();
    let mut fts = None;
    let mut candidate = None;
    let mut sizes = Vec::new();
    for expr in &q.conditions {
        if let Expr::Match(text) = expr {
            fts = Some(sql.bind(text.clone()));
            continue;
        }
        // thread_label is a candidate index only: another message in the same thread can
        // carry a different label. Don't materialize the usually large Inbox posting list.
        candidate = candidate.or_else(|| match expr {
            Expr::UserLabel(_) => Some(format!(
                "SELECT tl.thread_key FROM label{} l CROSS JOIN thread_label tl
                 WHERE tl.account_key=l.account_key AND tl.label_id=l.id",
                sql.labels.len()
            )),
            Expr::Label(id) if id != "INBOX" => Some(format!(
                "SELECT thread_key FROM thread_label WHERE account_key IN (@accounts) AND label_id=?{}",
                sql.values.len() + 1
            )),
            _ => None,
        });
        let predicate = sql.predicate(expr);
        if matches!(expr, Expr::Compare(test, _) if test.starts_with("size_estimate")) {
            sizes.push(predicate.clone());
        }
        filters.push(predicate);
    }
    if !q.anywhere {
        filters.push(
            "instr(' ' || m.labels_visible || ' ', ' SPAM ')=0 AND instr(' ' || m.labels_visible || ' ', ' TRASH ')=0"
                .into(),
        );
    }
    let mut args: Vec<_> = (1..=accounts).map(|n| format!("?{}", sql.values.len() + n)).collect();
    let keys = args.join(", ");
    let mut tables = Vec::new();
    if !sql.labels.is_empty() {
        let rows =
            if args.is_empty() { "SELECT NULL WHERE 0".into() } else { format!("VALUES ({})", args.join("),(")) };
        tables.push(format!("accounts(account_key) AS ({rows})"));
        tables.extend(sql.labels);
    }
    if let Some(arg) = fts
        && accounts > 0
    {
        let limit = sql.values.len() + accounts + 1;
        filters.push(format!("m.account_key IN ({keys})"));
        return (text_page(tables, &args, &arg, &filters, limit), sql.values);
    }
    let mut ordered = "message m";
    // Probe a bounded prefix of the posting list. Rare hits warrant indexed lookups and
    // sorting; common hits are cheaper to test in date order, stopping at LIMIT.
    let selective = if let Some(select) = candidate {
        let select = select.replace("@accounts", &keys);
        Some((select.clone(), "message m INDEXED BY msg_by_thread", format!("m.thread_key IN ({select})")))
    } else if !sizes.is_empty() {
        ordered = "message m INDEXED BY msg_date";
        Some((
            format!("SELECT 1 FROM message m WHERE m.account_key IN ({keys}) AND {}", sizes.join(" AND ")),
            "message m",
            "1".into(),
        ))
    } else {
        if q.conditions.contains(&Expr::Snoozed) {
            ordered = "message m INDEXED BY msg_by_thread";
        }
        None
    };
    let newer = filters.join(" AND ").replace("m.", "n.");
    let select = |source: &str, filters: &[String]| {
        format!(
            "SELECT m.internal_ts, m.thread_key, t.subject, t.participants, t.snippet, t.msg_count, t.unread, t.woken
        FROM {source} CROSS JOIN thread t ON t.thread_key=m.thread_key WHERE {} AND
        NOT EXISTS (SELECT 1 FROM message n INDEXED BY msg_by_thread
        WHERE n.thread_key=m.thread_key AND (n.internal_ts,n.msg_key) > (m.internal_ts,m.msg_key) AND {newer})",
            filters.join(" AND ")
        )
    };
    let mut branches = Vec::new();
    if let Some((probe, source, test)) = selective {
        tables.push(format!("broad AS MATERIALIZED (SELECT EXISTS ({probe} LIMIT 1 OFFSET 2048) AS yes)"));
        let mut rare = filters.clone();
        rare.push(test);
        let rare = select(&format!("broad CROSS JOIN {source}"), &rare);
        branches.push(format!("{rare} AND NOT broad.yes AND m.account_key IN ({keys})"));
        // Gate the actual index seek. A standalone boolean can still walk every date entry.
        for arg in &mut args {
            *arg = format!("CASE WHEN (SELECT yes FROM broad) THEN {arg} END");
        }
    }
    let select = select(ordered, &filters);
    // A small multi-account inbox can merge sorted index cursors instead of sorting all accounts.
    if (1..=8).contains(&accounts) {
        branches.extend(args.iter().map(|arg| format!("{select} AND m.account_key={arg}")));
    } else {
        branches.push(format!("{select} AND m.account_key IN ({})", args.join(", ")));
    }
    let prefix = if tables.is_empty() { String::new() } else { format!("WITH {} ", tables.join(", ")) };
    let body = branches.join(" UNION ALL ");
    (format!("{prefix}{body} ORDER BY m.internal_ts DESC, m.thread_key DESC LIMIT ?"), sql.values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::{Connection, params_from_iter};

    #[test]
    fn filters_preserve_search_meaning() {
        assert_eq!(
            filter_criteria(r#"from:github.com to:me subject:"pull request" has:attachment -merged review"#),
            serde_json::json!({"from":"github.com","to":"me","subject":"pull request","hasAttachment":true,"negatedQuery":"merged","query":"review"})
        );
        for raw in [
            "from:a OR from:b",
            "{from:a to:b}",
            "subject:(a b)",
            "from:a from:b",
            "-a -b",
            "from:a is:unread",
            "subject:\"unfinished",
        ] {
            assert_eq!(filter_criteria(raw), serde_json::json!({"query":raw}));
        }
    }

    #[test]
    fn scopes_and_normalization() {
        assert_eq!(normalize("  subject:\"a  b\\\"   c\" \t OR\n from:Ann "), r#"subject:"a  b\"   c" OR from:Ann"#);
        for query in
            ["in:ANYWHERE unknown:field", "{label:spam in:trash}", "in:(spam OR sent)", "in:trash a AROUND 2 b"]
        {
            assert!(include_spam_trash(query), "{query}");
        }
        for query in ["in:inbox", "-in:spam", "-(in:trash OR in:spam)", r#"subject:"in:anywhere""#] {
            assert!(!include_spam_trash(query), "{query}");
        }
    }

    #[test]
    fn bounds_and_server_fallback() {
        assert_eq!(day_ms("1970-01-01"), Some(28_800_000));
        assert_eq!(day_ms("2000/03/01"), Some(11_017 * 86_400_000 + 28_800_000));
        assert_eq!(day_ms("1700000000"), Some(1_700_000_000_000));
        for query in [
            "after:2023/02/29",
            "after:9223372036854775807",
            "before:2020/11/31",
            "newer_than:3h",
            "size:-2",
            "larger:9223372036854775807M",
            "unknown:abc",
            "has:unknown",
            "is:unknown",
            "in:unknown",
            "category:unknown",
            "a AROUND 5 b",
            "-",
            "from:",
            "{}",
            "a OR",
            "(a}",
            "\"unclosed",
            "\0",
        ] {
            assert_eq!(parse(query), None, "{query}");
        }
        assert!(parse(&"x".repeat(8193)).is_none());
        assert!(parse(&"x ".repeat(129)).is_none());
        assert!(parse(&format!("{}a{}", "(".repeat(17), ")".repeat(17))).is_none());
    }

    #[test]
    fn matching_messages_and_newest_per_thread() -> rusqlite::Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(r#"
            CREATE TABLE message(msg_key INTEGER PRIMARY KEY,account_key INT,thread_key INT,internal_ts INT,labels_visible TEXT,
                unread INT,starred INT,important INT,has_attachment INT,has_drive INT,has_userlabels INT,size_estimate INT);
            CREATE INDEX msg_by_thread ON message(thread_key,internal_ts);
            CREATE INDEX msg_date ON message(account_key,internal_ts DESC,thread_key DESC);
            CREATE TABLE thread(thread_key INTEGER PRIMARY KEY,subject,participants,snippet,msg_count,unread,woken);
            CREATE TABLE snooze(thread_key INTEGER PRIMARY KEY,tombstone);
            CREATE TABLE thread_label(account_key INT,label_id TEXT,thread_key INT);
            CREATE TABLE setting(key TEXT PRIMARY KEY,value TEXT);
            CREATE VIRTUAL TABLE fts USING fts5(subject,sender,recipients,cc,bcc,snippet,body,filenames,list_id,delivered_to,rfc822_id);
            INSERT INTO message VALUES
                (1,1,10,1000,'INBOX Label_1 CATEGORY_PERSONAL',1,1,1,1,1,1,2048),
                (2,1,10,2000,'INBOX',0,0,0,0,0,0,20),
                (3,1,10,2000,'INBOX',0,0,0,0,0,0,20),
                (4,1,20,3000,'SPAM',0,0,0,0,0,0,20),
                (5,2,30,4000,'TRASH',0,0,0,0,0,0,20),
                (6,2,40,2000,'Label_2',0,0,0,0,0,1,20);
            INSERT INTO thread(thread_key) SELECT DISTINCT thread_key FROM message;
            INSERT INTO thread_label VALUES (1,'Label_1',10),(1,'CATEGORY_PERSONAL',10),(1,'SPAM',20),(2,'TRASH',30),(2,'Label_2',40);
            INSERT INTO setting VALUES ('labels','[["Label_1","Team mail"]]'),('2:labels','[["Label_2","Team mail"]]');
            INSERT INTO snooze VALUES (10,0),(40,1);
            INSERT INTO fts VALUES ('Q3 plan','Ann','Bob','Carol','Dan','hello','budget','memo.pdf','news.example','abc@example','id@example');
            INSERT INTO fts(subject,sender) VALUES ('Q4','Ann'),('Q4','Ann');
        "#)?;
        let run = |raw: &str| -> rusqlite::Result<Vec<(i64, i64)>> {
            let (sql, mut params) = to_sql(&parse(raw).unwrap(), 2);
            params.extend([1.into(), 2.into(), 50.into()]);
            let mut stmt = db.prepare(&sql)?;
            assert_eq!(stmt.column_count(), 8);
            stmt.query_map(params_from_iter(params), |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
        };
        for query in [
            r#"from:ann to:bob cc:carol bcc:dan subject:"Q3 plan" hello budget"#,
            "filename:pdf list:news.example deliveredto:abc@example rfc822msgid:<id@example>",
            "is:unread is:starred is:important has:attachment has:drive has:userlabels",
            "in:inbox category:primary is:snoozed",
            "after:1 before:2 older_than:1y -newer_than:1m older_than:1d",
            "larger:1k size:2047 smaller:1MB",
            "subject:(Q3 OR Q5) -from:Bob",
            "{from:Zed is:unread}",
            "(from:Ann -subject:Q4)",
            "label:Label_1",
        ] {
            assert_eq!(run(query)?, [(1000, 10)], "{query}");
        }
        assert_eq!(run("is:read has:nouserlabels")?, [(2000, 10)]);
        assert_eq!(run("from:{ann bob}")?, [(2000, 10)]);
        assert_eq!(run(r#"label:"team mail""#)?, [(2000, 40), (1000, 10)]);
        assert_eq!(run(r#"label:"Team mail" subject:Q4"#)?, []);
        assert_eq!(run("in:trash")?, [(4000, 30)]);
        assert_eq!(run("in:spam")?, [(3000, 20)]);
        assert_eq!(run("in:anywhere")?, [(4000, 30), (3000, 20), (2000, 40), (2000, 10)]);
        assert_eq!(run("")?, [(2000, 40), (2000, 10)]);
        db.execute_batch(
            "WITH RECURSIVE gen(n) AS (SELECT 100 UNION ALL SELECT n+1 FROM gen WHERE n<2300)
            INSERT INTO message SELECT n,1,n,n,'INBOX',0,0,0,0,0,0,20 FROM gen;
            INSERT INTO thread(thread_key) SELECT thread_key FROM message WHERE msg_key>=100;
            INSERT INTO fts(rowid,sender) SELECT msg_key,'Ann' FROM message WHERE msg_key>=100;",
        )?;
        let broad = run("from:ann")?;
        assert_eq!(broad.len(), 50);
        assert_eq!(broad[0], (2300, 2300));
        assert_eq!(run("smaller:100")?, broad);
        db.execute("UPDATE message SET internal_ts=9000 WHERE msg_key=100", [])?;
        assert_eq!(run("from:ann")?[0], (9000, 100));
        assert_eq!(run("from:ann before:1")?.first(), Some(&(999, 999)));
        Ok(())
    }
}
