// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Small, positive CSS grammar for mail. Never copy an arbitrary rule or function
//! into a style element: in particular, no escapes, strings, `<`, or URL tokens.

use std::fmt::Write as _;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

// Ammonia's attribute callback must be Send + Sync. Track the strongest colour
// mode seen in emitted declarations, not words in the message or discarded CSS.
#[derive(Default)]
pub(super) struct Colors {
    mode: AtomicU8,
    body_background: OnceLock<String>,
}

impl Colors {
    pub(super) fn mode(&self) -> &'static str {
        match self.mode.load(Ordering::Relaxed) {
            0 => "none",
            1 => "fg_only",
            2 => "own_bg",
            _ => "adaptive",
        }
    }

    fn record(&self, background: bool, dark: bool) {
        self.mode.fetch_max(
            if dark {
                3
            } else if background {
                2
            } else {
                1
            },
            Ordering::Relaxed,
        );
    }

    pub(super) fn legacy<'a>(&self, tag: &str, attr: &str, value: &'a str) -> Option<&'a str> {
        let value = value.trim();
        if !color(&value.to_ascii_lowercase()) || value.eq_ignore_ascii_case("transparent") {
            return None;
        }
        self.record(attr == "bgcolor", false);
        // The original body is now a main element, where bgcolor has no effect.
        if tag == "main" && attr == "bgcolor" {
            let _ = self.body_background.set(value.to_owned());
        }
        Some(value)
    }

    pub(super) fn declarations(&self, input: &str, dark: bool) -> Option<String> {
        let mut out = String::new();
        for decl in tokens(input).split(';') {
            let Some((property, value)) = decl.split_once(':') else { continue };
            let property = property.trim().to_ascii_lowercase();
            let (value, priority) = match value.split_once('!') {
                Some((v, p)) if p.trim().eq_ignore_ascii_case("important") => (v.trim(), " !important"),
                Some(_) => continue,
                None => (value.trim(), ""),
            };
            match property.as_str() {
                "color" | "background" | "background-color" => {
                    let lower = value.to_ascii_lowercase();
                    if !color(&lower) {
                        continue;
                    }
                    if lower != "transparent" {
                        self.record(property != "color", dark);
                    }
                }
                "width" | "min-width" | "max-width" | "height" | "min-height" | "max-height" | "display" | "margin"
                | "margin-top" | "margin-bottom" | "margin-left" | "margin-right" | "padding" | "padding-top"
                | "padding-bottom" | "padding-left" | "padding-right" | "border" | "border-top" | "border-bottom"
                | "border-left" | "border-right" | "border-radius" | "border-collapse" | "border-spacing"
                | "border-color" | "border-width" | "border-style" | "table-layout" | "font" | "font-size"
                | "font-family" | "font-weight" | "font-style" | "line-height" | "letter-spacing" | "text-align"
                | "text-decoration" | "text-transform" | "vertical-align" | "white-space" | "overflow-wrap"
                | "word-break" => {
                    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_alphanumeric() || b" #.%-,/".contains(&c))
                    {
                        continue;
                    }
                }
                _ => continue,
            }
            let _ = write!(out, "{property}:{value}{priority};");
        }
        (!out.is_empty()).then_some(out)
    }

    pub(super) fn styles(&self, html: &str) -> String {
        let mut out = String::new();
        if let Some(bg) = self.body_background.get() {
            let _ = write!(out, "<style>#m-body{{background-color:{bg};}}</style>");
        }
        if !html.as_bytes().windows(6).any(|s| s.eq_ignore_ascii_case(b"<style")) {
            return out;
        }
        // Use the HTML parser to distinguish real style tags from comments, text,
        // scripts and attributes. This intermediate serialization is never served.
        let sheets = ammonia::Builder::empty()
            .rm_clean_content_tags(["style"])
            .add_tags(["style"])
            .generic_attributes([].into())
            .add_tag_attributes("style", ["media"])
            .attribute_filter(|_, _, v| Some(media(v).unwrap_or("skip").into()))
            .clean(html)
            .to_string();
        for sheet in sheets.split("</style>") {
            let Some((_, sheet)) = sheet.split_once("<style") else { continue };
            let Some((attrs, body)) = sheet.split_once('>') else { continue };
            let condition = attrs.trim().strip_prefix("media=\"").and_then(|m| m.strip_suffix('"')).unwrap_or("");
            if condition != "skip" {
                let rules = self.rules(&tokens(body), condition);
                if !rules.is_empty() {
                    let _ = write!(out, "<style>{rules}</style>");
                }
            }
        }
        out
    }

    fn rules(&self, mut css: &str, condition: &str) -> String {
        let mut out = String::new();
        while let Some((head, rest)) = css.split_once([';', '{']) {
            if css.as_bytes()[head.len()] == b';' {
                css = rest;
                continue;
            }
            let mut depth = 1;
            let Some(end) = rest.bytes().position(|c| {
                match c {
                    b'{' => depth += 1,
                    b'}' => depth -= 1,
                    _ => (),
                }
                depth == 0
            }) else {
                break;
            };
            let body = &rest[..end];
            css = &rest[end + 1..];
            let head = head.trim();
            if head.starts_with('@') {
                if condition.is_empty()
                    && head.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("@media"))
                    && let Some(scheme @ ("dark" | "light")) = media(&head[6..])
                {
                    out.push_str(&self.rules(body, scheme));
                }
                continue;
            }
            if body.contains('{') {
                continue;
            }
            let selectors = head.split(',').filter_map(selector).collect::<Vec<_>>().join(",");
            if !selectors.is_empty()
                && let Some(decls) = self.declarations(body, condition == "dark")
            {
                let _ = write!(out, "{selectors}{{{decls}}}");
            }
        }
        if condition.is_empty() || out.is_empty() {
            out
        } else {
            format!("@media (prefers-color-scheme: {condition}){{{out}}}")
        }
    }
}

fn media(input: &str) -> Option<&'static str> {
    let query = input.split_ascii_whitespace().collect::<String>().to_ascii_lowercase();
    match query.strip_prefix("onlyscreenand").or_else(|| query.strip_prefix("screenand")).unwrap_or(&query) {
        "" | "all" | "screen" => Some(""),
        "(prefers-color-scheme:dark)" => Some("dark"),
        "(prefers-color-scheme:light)" => Some("light"),
        _ => None,
    }
}

fn selector(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_alphanumeric() || b" .#_*>-".contains(&c)) {
        return None;
    }
    for root in ["html body", "body", "html"] {
        if s.get(..root.len()).is_some_and(|p| p.eq_ignore_ascii_case(root)) {
            let tail = &s[root.len()..];
            if tail.is_empty() || tail.starts_with([' ', '>']) {
                return Some(format!("#m-body{tail}"));
            }
        }
    }
    Some(format!("#m-body {s}"))
}

// Mask strings/escapes and strip comments before looking for delimiters. The
// sentinel is outside every allowlist, so unsupported values fail closed.
fn tokens(input: &str) -> String {
    let mut out = String::new();
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.next_if_eq(&'*').is_some() => {
                while let Some(ch) = chars.next() {
                    if ch == '*' && chars.next_if_eq(&'/').is_some() {
                        break;
                    }
                }
                out.push(' ');
            }
            '\'' | '"' => {
                out.push('?');
                while let Some(ch) = chars.next() {
                    if ch == c {
                        break;
                    }
                    if ch == '\\' {
                        chars.next();
                    }
                }
            }
            '\\' => {
                chars.next();
                out.push('?');
            }
            c if c.is_ascii_whitespace() => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

fn color(s: &str) -> bool {
    if let Some(hex) = s.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit());
    }
    if let Some((name, args)) = s.split_once('(')
        && let Some(args) = args.strip_suffix(')')
    {
        return matches!(name, "rgb" | "rgba" | "hsl" | "hsla")
            && args.bytes().all(|c| c.is_ascii_digit() || b" .%,-+/".contains(&c))
            && matches!(args.split([' ', ',', '/']).filter(|n| !n.is_empty()).count(), 3 | 4);
    }
    named_color(s)
}

fn named_color(s: &str) -> bool {
    const NAMES: &str = "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato transparent turquoise violet wheat white whitesmoke yellow yellowgreen";
    NAMES.split_ascii_whitespace().any(|name| name == s)
}
