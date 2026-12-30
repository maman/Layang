//! Gmail settings for the Settings window and mail dialogs: filters, forwarding
//! addresses and signatures, read from the cache's per-account settings. Sync
//! doesn't download them yet, so they hold only what a fixture wrote; writes stay
//! in the QML views until the engine dispatches filter and signature changes.
#![allow(unsafe_code, reason = "cxx-qt generates the C++ ABI boundary")]
#![allow(
    clippy::unused_self,
    clippy::unnecessary_box_returns,
    reason = "cxx-qt invokables take self, and its generated constructor returns a Box"
)]
use cxx_qt_lib::QString;
use engine::model::{AccountKey, ThreadKey};
use engine::store::Reader;
use serde_json::{Value, json};

use super::{ACCOUNT, state_dir};

#[cxx_qt::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    extern "RustQt" {
        #[qobject]
        type GmailSettings = super::GmailSettingsRust;
        #[qinvokable]
        fn filters(self: &GmailSettings, account: i64) -> QString;
        #[qinvokable]
        fn forwarding(self: &GmailSettings, account: i64) -> QString;
        #[qinvokable]
        fn signatures(self: &GmailSettings, account: i64) -> QString;
        #[qinvokable]
        fn preview(self: &GmailSettings, account: i64, query: &QString) -> QString;
        #[qinvokable]
        fn inbox_threads_from(self: &GmailSettings, account: i64, address: &QString, thread: i64) -> i64;
    }
}

#[derive(Debug, Default)]
pub struct GmailSettingsRust;

fn reader() -> Option<Reader> {
    Reader::open(&state_dir().ok()?.join("mail.db")).ok()
}

fn setting(account: i64, key: &str) -> Value {
    let key = if AccountKey(account) == ACCOUNT { key.to_owned() } else { format!("{account}:{key}") };
    reader()
        .and_then(|r| r.setting(&key).ok().flatten())
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or(Value::Null)
}

impl ffi::GmailSettings {
    /// The account's Gmail filters as a JSON array of filter resources.
    fn filters(&self, account: i64) -> QString {
        let filters = setting(account, "filters");
        QString::from(&json!(filters.as_array().cloned().unwrap_or_default()).to_string())
    }

    /// The account's accepted forwarding addresses as a JSON array of `{email, name}`,
    /// named after the mail each address sent.
    fn forwarding(&self, account: i64) -> QString {
        let reader = reader();
        let addresses = setting(account, "forwarding");
        let accepted: Vec<Value> = addresses
            .as_array()
            .into_iter()
            .flatten()
            .filter(|a| a["verificationStatus"] == "accepted")
            .filter_map(|a| a["forwardingEmail"].as_str())
            .map(|email| {
                let name = reader.as_ref().and_then(|r| r.sender_name(email).ok().flatten());
                json!({ "email": email, "name": name.unwrap_or_default() })
            })
            .collect();
        QString::from(&json!(accepted).to_string())
    }

    /// The account's send-as signatures as a JSON object from address to HTML.
    fn signatures(&self, account: i64) -> QString {
        let signatures: serde_json::Map<String, Value> = setting(account, "sendAs")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| Some((a["email"].as_str()?.to_owned(), a["signature"].as_str().unwrap_or("").into())))
            .collect();
        QString::from(&Value::Object(signatures).to_string())
    }

    /// Up to three cached conversations matching a Gmail search and how many match,
    /// as `{count, rows: [{from, subject, time}]}`; count is -1 when only Gmail can answer.
    fn preview(&self, account: i64, query: &QString) -> QString {
        let rows = reader().and_then(|r| r.search(&[AccountKey(account)], &query.to_string(), 1000).ok().flatten());
        let preview = rows.map_or_else(
            || json!({ "count": -1, "rows": [] }),
            |rows| {
                let first: Vec<Value> = rows
                    .iter()
                    .take(3)
                    .map(|t| {
                        let from = t.participants.split(',').next().unwrap_or_default();
                        let from = from.split_once('<').map_or(from, |(name, _)| name).trim();
                        json!({ "from": from, "subject": t.subject, "time": t.time })
                    })
                    .collect();
                json!({ "count": rows.len(), "rows": first })
            },
        );
        QString::from(&preview.to_string())
    }

    /// Inbox conversations with a message from `address`, other than `thread`.
    fn inbox_threads_from(&self, account: i64, address: &QString, thread: i64) -> i64 {
        reader()
            .and_then(|r| r.inbox_threads_from(AccountKey(account), &address.to_string(), ThreadKey(thread)).ok())
            .unwrap_or(0)
    }
}
