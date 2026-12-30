// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Message bodies from `messages.get format=full`: walk the part tree Gmail already parsed,
//! decode the charset, sanitize HTML with ammonia, and compress for storage.

use std::fmt;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use serde::Deserialize;

use crate::model::{AttachmentMeta, BodyRow};

mod css;

/// Gmail's base64url, which may or may not be padded.
const B64: GeneralPurpose = GeneralPurpose::new(
    &base64::alphabet::URL_SAFE,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Debug)]
pub enum BodyError {
    Decode(String),
    Compress(std::io::Error),
}

impl fmt::Display for BodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BodyError::Decode(e) => write!(f, "unexpected message body: {e}"),
            BodyError::Compress(e) => write!(f, "zstd: {e}"),
        }
    }
}

impl std::error::Error for BodyError {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FullMessage {
    id: String,
    payload: Part,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Part {
    #[serde(default, rename = "partId")]
    id: String,
    #[serde(default)]
    mime_type: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    headers: Vec<Header>,
    #[serde(default)]
    body: PartBody,
    #[serde(default)]
    parts: Vec<Part>,
}

#[derive(Deserialize)]
struct Header {
    name: String,
    value: String,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct PartBody {
    attachment_id: Option<String>,
    #[serde(default)]
    size: i64,
    data: Option<String>,
}

/// A text part: its bytes are inline, or must be fetched with `attachments.get`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextSource {
    Inline(Vec<u8>),
    Attachment(String),
}

/// A text part before charset decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPart {
    pub source: TextSource,
    pub charset: String,
}

/// The parts of one message the store needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    pub gm_id: String,
    pub html: Option<TextPart>,
    pub text: Option<TextPart>,
    pub calendar: Option<TextPart>,
    pub attachments: Vec<AttachmentMeta>,
}

impl Part {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|h| h.name.eq_ignore_ascii_case(name)).map(|h| h.value.as_str())
    }

    fn is_attachment(&self) -> bool {
        !self.filename.is_empty()
            || self
                .header("Content-Disposition")
                .is_some_and(|d| d.trim_start().to_ascii_lowercase().starts_with("attachment"))
    }
}

/// Parses a `format=full` response into its first HTML part, first plain-text part, and attachments.
pub fn parse_full(json: &str) -> Result<Parts, BodyError> {
    let m: FullMessage = serde_json::from_str(json).map_err(|e| BodyError::Decode(e.to_string()))?;
    let mut parts = Parts { gm_id: m.id, html: None, text: None, calendar: None, attachments: Vec::new() };
    walk(&m.payload, &mut parts)?;
    Ok(parts)
}

fn walk(p: &Part, out: &mut Parts) -> Result<(), BodyError> {
    if !p.parts.is_empty() {
        return p.parts.iter().try_for_each(|c| walk(c, out));
    }
    let mime = p.mime_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let calendar = mime == "text/calendar";
    let content_id = p.header("Content-ID").map(|c| c.trim().trim_start_matches('<').trim_end_matches('>').to_owned());
    if let Some(att) = &p.body.attachment_id
        && (calendar || p.is_attachment() || content_id.is_some() || !mime.starts_with("text/"))
    {
        out.attachments.push(AttachmentMeta {
            part_id: p.id.clone(),
            gm_att_id: att.clone(),
            name: p.filename.clone(),
            mime: mime.clone(),
            size: p.body.size,
            content_id,
        });
        if !calendar {
            return Ok(());
        }
    }
    if p.is_attachment() && !calendar {
        return Ok(());
    }
    let slot = match mime.as_str() {
        "text/calendar" if p.body.size <= 1_048_576 => &mut out.calendar,
        "text/html" => &mut out.html,
        "text/plain" => &mut out.text,
        _ => return Ok(()),
    };
    if slot.is_some() {
        return Ok(());
    }
    let source = match (&p.body.data, &p.body.attachment_id) {
        (Some(data), Some(att)) if data.is_empty() => TextSource::Attachment(att.clone()),
        (Some(data), _) => TextSource::Inline(B64.decode(data).map_err(|e| BodyError::Decode(e.to_string()))?),
        (None, Some(att)) => TextSource::Attachment(att.clone()),
        (None, None) => TextSource::Inline(Vec::new()),
    };
    *slot = Some(TextPart { source, charset: charset(p.header("Content-Type").unwrap_or("")) });
    Ok(())
}

/// Decodes an `attachments.get` response's `data`.
pub fn attachment_data(json: &str) -> Result<Vec<u8>, BodyError> {
    #[derive(Deserialize)]
    struct Data {
        data: String,
    }
    let d: Data = serde_json::from_str(json).map_err(|e| BodyError::Decode(e.to_string()))?;
    B64.decode(d.data).map_err(|e| BodyError::Decode(e.to_string()))
}

fn charset(content_type: &str) -> String {
    content_type
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("charset"))
        .map_or_else(|| "utf-8".to_owned(), |(_, v)| v.trim().trim_matches('"').to_ascii_lowercase())
}

/// Windows-1252's 0x80–0x9F, where it differs from Latin-1; 0 marks an unassigned byte.
const CP1252_HIGH: [u16; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, 0,
    0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// Decodes UTF-8, ASCII, Latin-1, and Windows-1252. Other charsets decode as UTF-8 with
/// replacement characters; the second value is false for them.
#[must_use]
pub fn decode_text(bytes: &[u8], charset: &str) -> (String, bool) {
    match charset {
        "utf-8" | "utf8" | "us-ascii" | "ascii" => (String::from_utf8_lossy(bytes).into_owned(), true),
        "iso-8859-1" | "latin1" | "latin-1" => (bytes.iter().map(|&b| char::from(b)).collect(), true),
        "windows-1252" | "cp1252" => {
            let s = bytes
                .iter()
                .map(|&b| match b {
                    0x80..=0x9F => char::from_u32(u32::from(CP1252_HIGH[usize::from(b - 0x80)])).unwrap_or('\u{FFFD}'),
                    _ => char::from(b),
                })
                .map(|c| if c == '\0' { '\u{FFFD}' } else { c })
                .collect();
            (s, true)
        }
        _ => (String::from_utf8_lossy(bytes).into_owned(), false),
    }
}

/// An inert HTML fragment with safe inline formatting and local `cid:` images only.
#[must_use]
pub fn sanitize(html: &str) -> String {
    fragment(html, Arc::default())
}

fn fragment(html: &str, colors: Arc<css::Colors>) -> String {
    // Ammonia parses fragments, so a document's body tag (including its colours)
    // would disappear. Treat it as a container *before* running the allowlist.
    let mut source = html.to_owned();
    for (i, _) in html.match_indices('<') {
        let start = i + 1 + usize::from(html[i + 1..].starts_with('/'));
        if html.get(start..start + 4).is_some_and(|s| s.eq_ignore_ascii_case("body"))
            && html.as_bytes().get(start + 4).is_some_and(|c| c.is_ascii_whitespace() || *c == b'>')
        {
            source.replace_range(start..start + 4, "main");
        }
    }
    let mut b = ammonia::Builder::default();
    b.add_tags(["font", "center", "main"])
        .add_generic_attributes([
            "class",
            "id",
            "style",
            "width",
            "height",
            "align",
            "valign",
            "bgcolor",
            "border",
            "cellpadding",
            "cellspacing",
        ])
        .add_tag_attributes("font", ["color", "face", "size"])
        .url_schemes(["cid", "http", "https", "mailto", "tel"].into())
        .url_relative(ammonia::UrlRelative::Deny)
        .attribute_filter(move |tag, attr, value| match attr {
            "src" => {
                let (scheme, cid) = value.split_once(':')?;
                if tag == "img" && (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")) {
                    // Discard host, query and tracking parameters. Keep only a short image filename.
                    let url = ammonia::Url::parse(value).ok()?;
                    let name = url.path_segments()?.next_back().unwrap_or_default();
                    let name = if name.len() <= 64
                        && name.contains('.')
                        && name.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                    {
                        name
                    } else {
                        ""
                    };
                    return Some(format!("mail://blocked/{name}").into());
                }
                (scheme.eq_ignore_ascii_case("cid")
                    && !cid.is_empty()
                    && !cid.contains(['/', '\\', '?', '#', '%'])
                    && !matches!(cid, "." | ".."))
                .then(|| format!("mail://att/{cid}").into())
            }
            "id" if value.eq_ignore_ascii_case("m-body") => None,
            "style" => colors.declarations(value, false).map(Into::into),
            "bgcolor" | "color" => colors.legacy(tag, attr, value).map(Into::into),
            _ => Some(value.into()),
        });
    // Leave no fetchable source. Chromium renders the fallback even with scripts disabled.
    b.clean(&source)
        .to_string()
        .replace(r#" src="mail://blocked/""#, r#" data-blocked-image="" alt="Image blocked""#)
        .replace(r#" src="mail://blocked/"#, r#" data-blocked-image="" alt="Image blocked: "#)
}

fn message_html(html: &str) -> String {
    let colors = Arc::new(css::Colors::default());
    let fragment = fragment(html, Arc::clone(&colors));
    let styles = colors.styles(html);
    format!(r#"{styles}<article id="m-body" class="m {}">{fragment}</article>"#, colors.mode())
}

/// Text for the search index: the plain part, or the HTML with tags and entities removed.
fn index_text(text: Option<&str>, html: Option<&str>) -> String {
    if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
        return t.to_owned();
    }
    let Some(html) = html else { return String::new() };
    let stripped = ammonia::Builder::empty().clean(html).to_string();
    stripped
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Builds the stored row from decoded parts (on the worker pool in the app).
pub fn into_row(
    gm_id: String,
    html: Option<&str>,
    text: Option<String>,
    attachments: Vec<AttachmentMeta>,
) -> Result<BodyRow, BodyError> {
    let clean = html.map(message_html);
    let index = index_text(text.as_deref(), clean.as_deref());
    let plain = text.unwrap_or_else(|| index.clone());
    let zip = |s: &str| zstd::encode_all(s.as_bytes(), 3).map_err(BodyError::Compress);
    Ok(BodyRow {
        gm_id,
        html_z: clean.as_deref().map(zip).transpose()?,
        text_z: zip(&plain)?,
        index_text: index,
        attachments,
        invitation: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_html_scopes_both_palettes_and_indexes_only_text() {
        let input = r#"<style>body { background: white }
            @media only screen and (prefers-color-scheme: DARK) {
                body { background-color: #123 !important } .card, body p {color: rgb(230, 240, 250)}
            }</style><style media="(prefers-color-scheme: light)">.card {color: navy}</style><p class="card">Sale</p>"#;
        let row = into_row("1".into(), Some(input), None, vec![]).unwrap();
        let html = String::from_utf8(zstd::decode_all(row.html_z.unwrap().as_slice()).unwrap()).unwrap();
        assert_eq!(row.index_text, "Sale");
        assert!(html.starts_with("<style>#m-body{background:white;}"));
        assert!(html.contains("@media (prefers-color-scheme: dark){#m-body{background-color:#123 !important;}"));
        assert!(html.contains("#m-body .card,#m-body p{color:rgb(230, 240, 250);}"));
        assert!(html.contains("@media (prefers-color-scheme: light){#m-body .card{color:navy;}}"));
        assert!(
            html.ends_with(r#"</style><article id="m-body" class="m adaptive"><p class="card">Sale</p></article>"#)
        );
    }

    #[test]
    fn only_retained_colour_declarations_affect_mode() {
        assert!(message_html("<body bgcolor=white>hi").starts_with("<style>#m-body{background-color:white;}</style>"));
        for (html, mode) in [
            (r#"<!--<style>p{color:red}</style>--><p title="background:black">color:red</p>"#, "none"),
            ("<style>/* body{background:red} */@media(prefers-color-scheme:dark){p{padding:0}}</style>", "none"),
            ("<style>@media(prefers-color-scheme:light){p{color:green}}</style>", "fg_only"),
            ("<font color=red>hi</font>", "fg_only"),
            ("<p style='color:#123;background:transparent'>hi</p>", "fg_only"),
            ("<BODY bgcolor=white>hi</BODY>", "own_bg"),
            ("<table bgcolor='#fff'></table>", "own_bg"),
            ("<p style='color:red; BACKGROUND-COLOR: hsl(0 0% 80%)'>hi</p>", "own_bg"),
        ] {
            let result = message_html(html);
            assert!(result.contains(&format!(r#"class="m {mode}""#)), "{result}");
        }
    }

    #[test]
    fn blocked_images_keep_a_filename_but_no_remote_address() {
        let body = sanitize(
            r#"<img src="https://track.example/a/banner.jpg?user=private"><img src="http://track.example/pixel"><img src="cid:logo">"#,
        );
        assert!(body.contains(r#"alt="Image blocked: banner.jpg""#));
        assert!(body.contains(r#"alt="Image blocked""#));
        assert!(body.contains("mail://att/logo"));
        assert!(!body.contains("track.example") && !body.contains("private"));
    }

    #[test]
    fn no_active_content_external_loads_or_unscoped_rules() {
        let html = message_html(
            r#"<style>@import 'https://example.org';
            @font-face{font-family:evil;src:url(evil)} @keyframes evil {from{color:red}}
            body + aside {background:red} .x {animation:evil 1s;transition:all 1s;background:u\72l(evil);padding:4px}
            </style><div id="m-body" onclick="evil()" style="color:blue;background:url(evil);width:expression(evil)">
            <script>evil()</script><img src="https://example.org" srcset="evil"><img src="//evil"><img src="cid:../evil">
            <a href="javascript:evil()">link</a></div>"#,
        );
        assert!(html.starts_with(r#"<style>#m-body .x{padding:4px;}</style><article id="m-body" class="m fg_only">"#));
        assert!(html.contains(r#"style="color:blue;""#));
        assert_eq!(html.matches("id=\"m-body\"").count(), 1);
        for bad in ["evil", "src", "example.org", "script", "onclick", "url(", "transition", "animation", "@"] {
            assert!(!html.contains(bad), "{html}");
        }
    }

    #[test]
    fn full_payload_yields_first_html_and_text_parts_and_attachments_with_cid_rewritten() {
        let b64 = |s: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(s);
        let json = serde_json::json!({
            "id": "m1",
            "payload": { "mimeType": "multipart/mixed", "parts": [
                { "mimeType": "multipart/alternative", "parts": [
                    { "partId": "0.0", "mimeType": "text/plain",
                      "headers": [{ "name": "Content-Type", "value": "text/plain; charset=\"windows-1252\"" }],
                      "body": { "size": 9, "data": b64(b"caf\xe9 \x93hi\x94") } },
                    { "partId": "0.1", "mimeType": "text/html", "body": { "size": 99, "attachmentId": "big" } }
                ]},
                { "partId": "1", "mimeType": "image/png", "filename": "",
                  "headers": [{ "name": "Content-ID", "value": "<logo@x>" }],
                  "body": { "size": 5, "attachmentId": "att-logo" } },
                { "partId": "2", "mimeType": "text/plain", "filename": "notes.txt",
                  "body": { "size": 3, "attachmentId": "att-notes" } }
            ]}
        })
        .to_string();
        let p = parse_full(&json).unwrap();
        let text = p.text.unwrap();
        let TextSource::Inline(bytes) = &text.source else { panic!("inline text expected") };
        assert_eq!(decode_text(bytes, &text.charset), ("café \u{201C}hi\u{201D}".to_owned(), true));
        assert_eq!(p.html.unwrap().source, TextSource::Attachment("big".into()), "large HTML needs attachments.get");
        let atts: Vec<_> = p.attachments.iter().map(|a| (a.name.as_str(), a.content_id.as_deref())).collect();
        assert_eq!(
            atts,
            [("", Some("logo@x")), ("notes.txt", None)],
            "a text/plain file is an attachment, not the body"
        );

        let clean =
            sanitize(r#"<div onclick="x()">Hi<script>evil()</script><img src="cid:logo@x"><form><input></form></div>"#);
        assert_eq!(clean, r#"<div>Hi<img src="mail://att/logo@x"></div>"#);
        assert_eq!(index_text(None, Some("<p>Tom &amp; Jerry&nbsp;</p>")), "Tom & Jerry ");
    }
}
