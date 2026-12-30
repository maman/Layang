// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! Google sign-in for an installed app: PKCE S256, a loopback redirect, and token refresh.
//! Google's Desktop app clients also need their (public) client secret on every token call.

use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::http::Http;
use crate::sync::ApiError;
use crate::vault::{Vault, VaultError};

const AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
pub const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.appdata";
pub const SCOPES: &str = "openid email https://www.googleapis.com/auth/gmail.modify \
                          https://www.googleapis.com/auth/gmail.settings.basic \
                          https://www.googleapis.com/auth/contacts.readonly \
                          https://www.googleapis.com/auth/contacts.other.readonly \
                          https://www.googleapis.com/auth/calendar.events.owned";

#[derive(Clone, Copy, Debug, Default)]
pub struct Grants {
    pub contacts: bool,
    pub other_contacts: bool,
    pub calendar: bool,
}

impl Grants {
    #[must_use]
    pub fn from_scopes(scopes: &str) -> Self {
        let mut grants = Self::default();
        for scope in scopes.split_whitespace() {
            match scope {
                "https://www.googleapis.com/auth/contacts.readonly" => grants.contacts = true,
                "https://www.googleapis.com/auth/contacts.other.readonly" => grants.other_contacts = true,
                "https://www.googleapis.com/auth/calendar.events.owned" => grants.calendar = true,
                _ => (),
            }
        }
        grants
    }
}
const GMAIL_SCOPES: [&str; 2] =
    ["https://www.googleapis.com/auth/gmail.modify", "https://www.googleapis.com/auth/gmail.settings.basic"];
const CALLBACK_HTML: &str = include_str!("oauth-callback.html");

/// The app's OAuth client. Both values are public for installed apps but are kept out of logs.
#[derive(Clone)]
pub struct OAuthClient {
    id: String,
    secret: String,
}

impl OAuthClient {
    #[must_use]
    pub fn new(id: String, secret: String) -> OAuthClient {
        OAuthClient { id, secret }
    }
}

impl fmt::Debug for OAuthClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OAuthClient { id: <redacted>, secret: <redacted> }")
    }
}

#[derive(Debug)]
pub enum OAuthError {
    Io(std::io::Error),
    /// The redirect's `state` didn't match, so it isn't ours.
    StateMismatch,
    /// The user declined, or Google returned this `error` value or did not grant Gmail access.
    Denied(String),
    /// The caller cancelled while the browser was still open.
    Cancelled,
    WrongAccount,
    Storage,
    TimedOut,
    Api(ApiError),
    /// The token endpoint rejected the request with this `error` value, such as `invalid_grant`.
    Rejected(String),
    Decode(String),
}

impl fmt::Display for OAuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OAuthError::Io(e) => write!(f, "loopback listener: {e}"),
            OAuthError::StateMismatch => f.write_str("redirect state does not match"),
            OAuthError::Denied(e) => write!(f, "sign-in not granted: {e}"),
            OAuthError::Cancelled => f.write_str("sign-in cancelled"),
            OAuthError::WrongAccount => f.write_str("sign in with the original Google account"),
            OAuthError::Storage => f.write_str("could not store the account credentials"),
            OAuthError::TimedOut => f.write_str("sign-in timed out"),
            OAuthError::Api(e) => write!(f, "token endpoint: {e}"),
            OAuthError::Rejected(e) => write!(f, "token request rejected: {e}"),
            OAuthError::Decode(e) => write!(f, "unexpected token response: {e}"),
        }
    }
}

impl std::error::Error for OAuthError {}

impl From<std::io::Error> for OAuthError {
    fn from(e: std::io::Error) -> Self {
        OAuthError::Io(e)
    }
}

/// Tokens from a finished sign-in.
pub struct SignedIn {
    pub scopes: String,
    pub refresh_token: Zeroizing<String>,
    pub access: AccessToken,
    /// Google's stable account id, from the id token.
    pub sub: String,
    pub email: String,
}

impl fmt::Debug for SignedIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignedIn").field("sub", &self.sub).finish_non_exhaustive()
    }
}

pub struct AccessToken {
    pub token: Zeroizing<String>,
    pub expires_at: Instant,
}

impl fmt::Debug for AccessToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccessToken").field("expires_at", &self.expires_at).finish_non_exhaustive()
    }
}

/// Window visibility is independent of desktop lock and sleep.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopEvent {
    Locked,
    Unlocked,
    Suspend,
    Resume,
    Retry,
    Push,
}

#[derive(Debug, Default)]
pub struct AccountAccess {
    token: Option<AccessToken>,
    events: Option<Receiver<DesktopEvent>>,
    locked: bool,
    sleeping: bool,
    wake_pending: bool,
    blocked: Option<ApiError>,
}

impl AccountAccess {
    /// Wait for the desktop to confirm it is awake and unlocked before opening the vault.
    pub fn watch(events: Receiver<DesktopEvent>) -> Result<Self, ApiError> {
        let mut access = Self { events: Some(events), locked: true, ..Self::default() };
        access.wait(Duration::ZERO)?;
        Ok(access)
    }

    /// A real unlock or resume interrupts the poll interval. Paused accounts have no timer.
    pub fn wait(&mut self, interval: Duration) -> Result<(), ApiError> {
        let deadline = Instant::now() + interval;
        loop {
            if !self.paused() && std::mem::take(&mut self.wake_pending) {
                return Ok(());
            }
            let events = self.events.as_ref().ok_or(ApiError::DesktopInactive)?;
            let event = if self.paused() {
                events.recv().map_err(|_| ApiError::DesktopInactive)?
            } else {
                match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                    Ok(event) => event,
                    Err(RecvTimeoutError::Timeout) => return Ok(()),
                    Err(RecvTimeoutError::Disconnected) => {
                        self.desktop(DesktopEvent::Locked);
                        return Err(ApiError::DesktopInactive);
                    }
                }
            };
            if self.desktop(event) {
                return Ok(());
            }
        }
    }

    /// Observe events queued during a blocking keyring or network call.
    pub fn update_desktop(&mut self) -> Result<bool, ApiError> {
        let mut catch_up = false;
        while let Some(events) = &self.events {
            match events.try_recv() {
                Ok(event) => catch_up |= self.desktop(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.desktop(DesktopEvent::Locked);
                    return Err(ApiError::DesktopInactive);
                }
            }
        }
        Ok(catch_up && !self.paused())
    }

    /// Returns true once when the caller should catch up from the stored cursor.
    pub fn desktop(&mut self, event: DesktopEvent) -> bool {
        let was_paused = self.paused();
        match event {
            DesktopEvent::Push => self.wake_pending = !was_paused,
            DesktopEvent::Locked => self.locked = true,
            DesktopEvent::Suspend => self.sleeping = true,
            DesktopEvent::Resume => self.sleeping = false,
            DesktopEvent::Unlocked if !self.locked => return false,
            DesktopEvent::Unlocked | DesktopEvent::Retry => {
                if event == DesktopEvent::Unlocked {
                    self.locked = false;
                }
                // Unlocking a desktop cannot repair a revoked Google grant.
                if self.blocked != Some(ApiError::Auth) {
                    self.blocked = None;
                }
            }
        }
        if self.locked || self.sleeping {
            self.token = None;
            self.wake_pending = false;
        }
        was_paused && !self.paused()
    }

    #[must_use]
    pub fn paused(&self) -> bool {
        self.locked || self.sleeping || self.blocked.is_some()
    }

    fn ready(&mut self) -> Result<(), ApiError> {
        self.update_desktop()?;
        if self.locked || self.sleeping {
            return Err(ApiError::DesktopInactive);
        }
        self.blocked.map_or(Ok(()), Err)
    }

    fn exchange<T>(&mut self, renew: impl FnOnce() -> Result<T, ApiError>) -> Result<T, ApiError> {
        self.ready()?;
        let result = renew().inspect_err(|&error| {
            if matches!(error, ApiError::KeyringUnavailable | ApiError::PortalMissing | ApiError::Auth) {
                self.blocked = Some(error);
            }
        })?;
        self.ready()?;
        Ok(result)
    }

    /// Return the identity proof to the relay caller. Keep Gmail access local.
    pub fn identity(&mut self, http: &Http, client: &OAuthClient, sub: &str) -> Result<Zeroizing<String>, ApiError> {
        let tokens = self.exchange(|| renew_tokens(http, client, sub))?;
        self.token = Some(AccessToken { token: tokens.access_token, expires_at: expiry(tokens.expires_in) });
        tokens.id_token.ok_or(ApiError::Transient)
    }

    /// Polls and pushes may renew while unlocked. A cancelled unlock must not prompt on every tick.
    pub fn request(
        &mut self,
        renew: impl FnOnce() -> Result<AccessToken, ApiError>,
        mut send: impl FnMut(&str) -> Result<String, ApiError>,
    ) -> Result<String, ApiError> {
        self.ready()?;
        if let Some(access) = &self.token
            && access.expires_at.saturating_duration_since(Instant::now()) > Duration::from_mins(5)
        {
            match send(&access.token) {
                Err(ApiError::Auth) => (),
                result => return result,
            }
        }
        self.token = None;
        let access = self.exchange(renew)?;
        if access.expires_at <= Instant::now() {
            return Err(ApiError::Transient);
        }
        let result = send(&access.token);
        if matches!(result, Err(ApiError::Auth)) {
            self.blocked = Some(ApiError::Auth);
        } else {
            self.token = Some(access);
        }
        result
    }
}

/// Drop the platform keyring before sending anything over the network.
pub fn renew_access(http: &Http, client: &OAuthClient, sub: &str) -> Result<AccessToken, ApiError> {
    let tokens = renew_tokens(http, client, sub)?;
    Ok(AccessToken { token: tokens.access_token, expires_at: expiry(tokens.expires_in) })
}

fn renew_tokens(http: &Http, client: &OAuthClient, sub: &str) -> Result<TokenResponse, ApiError> {
    let token = Vault::open()
        .and_then(|vault| vault.load(sub))
        .map_err(|e| match e {
            VaultError::PortalMissing => ApiError::PortalMissing,
            VaultError::Unavailable(_) | VaultError::Store(_) => ApiError::KeyringUnavailable,
        })?
        .ok_or(ApiError::Auth)?;
    refresh_tokens(http, client, &token).map_err(|e| match e {
        OAuthError::Api(error) => error,
        OAuthError::Rejected(reason) if reason == "invalid_grant" => ApiError::Auth,
        _ => ApiError::Transient,
    })
}

/// The S256 challenge for a PKCE verifier (RFC 7636).
fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn random_token() -> Result<String, OAuthError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| OAuthError::Io(std::io::Error::other(e.to_string())))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// A handle that cancels a pending sign-in from another thread.
#[derive(Clone, Debug)]
pub struct Cancellation {
    cancelled: Arc<AtomicBool>,
    addr: SocketAddr,
}

impl Cancellation {
    /// Wakes the waiting loop and makes `finish` return `OAuthError::Cancelled`.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(250));
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

/// A sign-in waiting for the browser to come back to the loopback port.
pub struct Authorization {
    /// Open this in the user's browser.
    pub url: String,
    listener: TcpListener,
    redirect_uri: String,
    state: String,
    verifier: Zeroizing<String>,
    addr: SocketAddr,
    cancelled: Arc<AtomicBool>,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authorization").field("redirect_uri", &self.redirect_uri).finish_non_exhaustive()
    }
}

/// Starts a sign-in: listens on a random loopback port and builds the consent URL.
pub fn begin(client: &OAuthClient, drive: bool) -> Result<Authorization, OAuthError> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let redirect_uri = format!("http://127.0.0.1:{}", addr.port());
    let verifier = Zeroizing::new(random_token()?);
    let state = random_token()?;
    let url = format!(
        "{AUTH_URL}?response_type=code&access_type=offline&prompt=consent&code_challenge_method=S256\
         &client_id={}&redirect_uri={}&scope={}&code_challenge={}&state={}",
        encode(&client.id),
        encode(&redirect_uri),
        if drive { encode(&format!("{SCOPES} {DRIVE_SCOPE}")) } else { encode(SCOPES) },
        challenge(&verifier),
        state
    );
    Ok(Authorization {
        url,
        listener,
        redirect_uri,
        state,
        verifier,
        addr,
        cancelled: Arc::new(AtomicBool::new(false)),
    })
}

impl Authorization {
    /// A handle the UI can use to cancel the wait for the browser.
    #[must_use]
    pub fn cancellation(&self) -> Cancellation {
        Cancellation { cancelled: Arc::clone(&self.cancelled), addr: self.addr }
    }

    fn check_cancelled(&self) -> Result<(), OAuthError> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err(OAuthError::Cancelled);
        }
        Ok(())
    }

    fn wait_for_redirect(&self, timeout: Duration) -> Result<(TcpStream, String), OAuthError> {
        self.listener.set_nonblocking(true)?;
        let deadline = Instant::now() + timeout;
        loop {
            self.check_cancelled()?;
            match self.listener.accept() {
                Ok((stream, _)) => {
                    self.check_cancelled()?;
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    let mut line = Zeroizing::new(String::new());
                    BufReader::new(&stream).read_line(&mut line)?;
                    // "GET /?code=…&state=… HTTP/1.1"; anything else, such as /favicon.ico, is ignored.
                    let Some(target) = line.split_whitespace().nth(1).filter(|t| t.starts_with("/?")) else {
                        let _ = respond(&stream, 404, "Not Found", "");
                        continue;
                    };
                    match parse_redirect(target, &self.state) {
                        Ok(code) => return Ok((stream, code)),
                        Err(error) => {
                            if matches!(&error, OAuthError::Denied(_)) {
                                let _ = respond(&stream, 200, "OK", &denied_page());
                            } else {
                                let _ = respond(&stream, 400, "Bad Request", &failed_page());
                            }
                            return Err(error);
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    self.check_cancelled()?;
                    if Instant::now() > deadline {
                        return Err(OAuthError::TimedOut);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Waits for the redirect, answers the browser, and exchanges the code (one-shot).
    pub fn finish(
        self,
        http: &Http,
        client: &OAuthClient,
        timeout: Duration,
        save: impl FnOnce(&SignedIn) -> Result<(), OAuthError>,
    ) -> Result<SignedIn, OAuthError> {
        let (stream, code) = self.wait_for_redirect(timeout)?;
        let code = Zeroizing::new(code);
        let form = token_form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("code_verifier", &self.verifier),
            ("redirect_uri", &self.redirect_uri),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
        ]);
        let result = Self::exchange(http, form).and_then(|account| {
            self.check_cancelled()?;
            save(&account)?;
            Ok(account)
        });
        match &result {
            Ok(signed_in) => {
                let _ = respond(&stream, 200, "OK", &success_page(&signed_in.email));
            }
            Err(OAuthError::Denied(_)) => {
                let _ = respond(&stream, 200, "OK", &denied_page());
            }
            Err(_) => {
                let _ = respond(&stream, 502, "Bad Gateway", &failed_page());
            }
        }
        result
    }

    fn exchange(http: &Http, form: Zeroizing<String>) -> Result<SignedIn, OAuthError> {
        let tokens = token_call(http, form)?;
        if let Some(granted) = tokens.scope.as_deref()
            && !has_gmail_scopes(granted)
        {
            return Err(OAuthError::Denied("Gmail access was not granted".into()));
        }
        let refresh_token = tokens.refresh_token.ok_or_else(|| OAuthError::Decode("no refresh_token".into()))?;
        let id_token = tokens.id_token.ok_or_else(|| OAuthError::Decode("no id_token".into()))?;
        let claims = id_claims(&id_token)?;
        Ok(SignedIn {
            scopes: tokens.scope.unwrap_or_default(),
            refresh_token,
            access: AccessToken { token: tokens.access_token, expires_at: expiry(tokens.expires_in) },
            sub: claims.sub,
            email: claims.email,
        })
    }
}

fn has_gmail_scopes(granted: &str) -> bool {
    GMAIL_SCOPES.iter().all(|&required| granted.split_whitespace().any(|scope| scope == required))
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn callback_page(title: &str, heading: &str, detail: &str) -> String {
    CALLBACK_HTML.replace("{{TITLE}}", title).replace("{{HEADING}}", heading).replace("{{DETAIL}}", detail)
}

fn success_page(email: &str) -> String {
    let detail = if email.is_empty() {
        "Your Google account was added. Layang is downloading your recent mail.".to_owned()
    } else {
        format!("{} was added. Layang is downloading your recent mail.", escape_html(email))
    };
    callback_page("Signed in · Layang", "<span class=\"ok\">✓</span> You're signed in to Layang", &detail)
}

fn denied_page() -> String {
    callback_page(
        "Access not granted · Layang",
        "Layang didn't get access to Gmail",
        "The Gmail permission was not ticked, so Layang can't read or send your email. Layang shows a Try Again button.",
    )
}

fn failed_page() -> String {
    callback_page(
        "Sign-in failed · Layang",
        "Layang couldn't finish signing in",
        "Something went wrong while Layang finished signing in. Layang shows a Try Again button.",
    )
}

fn respond(stream: &TcpStream, status: u16, reason: &str, body: &str) -> std::io::Result<()> {
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} {reason}\r\ncontent-type: text/html; charset=utf-8\r\ncontent-length: {}\r\ncache-control: no-store\r\nconnection: close\r\n\r\n{body}",
        body.len()
    )?;
    stream.flush()
}

/// Exchanges a refresh token for a new access token (one-shot).
pub fn refresh(http: &Http, client: &OAuthClient, refresh_token: &str) -> Result<AccessToken, OAuthError> {
    let tokens = refresh_tokens(http, client, refresh_token)?;
    Ok(AccessToken { token: tokens.access_token, expires_at: expiry(tokens.expires_in) })
}

fn refresh_tokens(http: &Http, client: &OAuthClient, refresh_token: &str) -> Result<TokenResponse, OAuthError> {
    let form = token_form(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", &client.id),
        ("client_secret", &client.secret),
    ]);
    token_call(http, form)
}

fn expiry(expires_in: u64) -> Instant {
    Instant::now() + Duration::from_secs(expires_in)
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: Zeroizing<String>,
    expires_in: u64,
    refresh_token: Option<Zeroizing<String>>,
    id_token: Option<Zeroizing<String>>,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
}

/// Reserve the worst-case encoded size so growing the form never frees a partial secret.
fn token_form(fields: &[(&str, &str)]) -> Zeroizing<String> {
    let capacity = fields.iter().map(|(k, v)| k.len() + 2 + 3 * v.len()).sum();
    let mut form = Zeroizing::new(String::with_capacity(capacity));
    for (key, value) in fields {
        if !form.is_empty() {
            form.push('&');
        }
        form.push_str(key);
        form.push('=');
        encode_into(value, &mut form);
    }
    form
}

fn token_call(http: &Http, form: Zeroizing<String>) -> Result<TokenResponse, OAuthError> {
    let res = http.post_form(TOKEN_URL, form).map_err(OAuthError::Api)?;
    let body = Zeroizing::new(res.body);
    if res.status == 200 {
        return serde_json::from_str(&body).map_err(|e| OAuthError::Decode(e.to_string()));
    }
    match serde_json::from_str::<TokenError>(&body) {
        Ok(e) if (400..500).contains(&res.status) => Err(OAuthError::Rejected(e.error)),
        _ => Err(OAuthError::Api(ApiError::from_status(res.status, ""))),
    }
}

#[derive(Deserialize)]
struct IdClaims {
    sub: String,
    #[serde(default)]
    email: String,
}

/// Reads the id token's claims. The token came straight from Google's token endpoint over
/// TLS, so `OpenID` Connect allows using it without checking its signature.
fn id_claims(id_token: &str) -> Result<IdClaims, OAuthError> {
    let payload = id_token.split('.').nth(1).ok_or_else(|| OAuthError::Decode("id_token shape".into()))?;
    let json = URL_SAFE_NO_PAD.decode(payload).map_err(|e| OAuthError::Decode(e.to_string()))?;
    serde_json::from_slice(&json).map_err(|e| OAuthError::Decode(e.to_string()))
}

/// Pulls the code out of the redirect's query, checking `state` first.
fn parse_redirect(target: &str, state: &str) -> Result<String, OAuthError> {
    let query = target.split_once('?').map_or("", |(_, q)| q);
    let mut code = None;
    let mut got_state = None;
    let mut error = None;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = decode(v);
        match k {
            "code" => code = Some(v),
            "state" => got_state = Some(v),
            "error" => error = Some(v),
            _ => {}
        }
    }
    if got_state.as_deref() != Some(state) {
        return Err(OAuthError::StateMismatch);
    }
    if let Some(e) = error {
        return Err(OAuthError::Denied(e));
    }
    code.filter(|c| !c.is_empty()).ok_or_else(|| OAuthError::Denied("no code".into()))
}

/// Percent-encodes everything outside RFC 3986's unreserved set.
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    encode_into(s, &mut out);
    out
}

fn encode_into(s: &str, out: &mut String) {
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            const HEX: &[u8; 16] = b"0123456789ABCDEF";
            out.extend(['%', char::from(HEX[usize::from(b >> 4)]), char::from(HEX[usize::from(b & 15)])]);
        }
    }
}

/// Decodes `%XX` and `+` in a query value; malformed escapes are kept as they are.
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() => {
                let hex = |c: u8| match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    _ => c - b'A' + 10,
                };
                out.push(hex(b[i + 1]) * 16 + hex(b[i + 2]));
                i += 2;
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpStream;
    use std::thread;

    #[test]
    fn cancellation_wakes_and_ends_the_redirect_wait() {
        let client = OAuthClient::new("id".into(), "secret".into());
        let auth = begin(&client, false).unwrap();
        assert!(!auth.url.contains("drive.appdata"));
        let cancel = auth.cancellation();
        let waiting = thread::spawn(move || auth.wait_for_redirect(Duration::from_mins(1)));
        thread::sleep(Duration::from_millis(50));
        cancel.cancel();
        assert!(matches!(waiting.join().unwrap(), Err(OAuthError::Cancelled)));
    }

    #[test]
    fn denied_redirect_serves_the_denied_page() {
        let client = OAuthClient::new("id".into(), "secret".into());
        let auth = begin(&client, true).unwrap();
        assert!(auth.url.contains(&encode(&format!("{SCOPES} {DRIVE_SCOPE}"))));
        let addr = auth.addr;
        let state = auth.state.clone();
        let waiting = thread::spawn(move || auth.wait_for_redirect(Duration::from_secs(5)));
        let mut stream = TcpStream::connect(addr).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        write!(stream, "GET /?error=access_denied&state={state} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(matches!(waiting.join().unwrap(), Err(OAuthError::Denied(reason)) if reason == "access_denied"));
        assert!(response.contains("Layang didn't get access to Gmail"));
        assert!(response.contains("You can close this tab and return to the app."));
        assert!(response.contains("<svg"));
    }

    #[test]
    fn callback_pages_escape_email_and_keep_the_shared_layout() {
        let page = success_page("ayu<script>@example.com");
        assert!(page.contains("ayu&lt;script&gt;@example.com"));
        assert!(!page.contains("ayu<script>"));
        assert!(page.contains("You're signed in to Layang"));
        assert!(page.contains("You can close this tab and return to the app."));
        assert!(page.contains("<svg"));
        assert!(!page.contains("{{"));
        assert!(denied_page().contains("Layang didn't get access to Gmail"));
        assert!(failed_page().contains("Layang couldn't finish signing in"));
    }

    #[test]
    fn both_gmail_scopes_must_be_granted() {
        assert!(has_gmail_scopes(
            "openid https://www.googleapis.com/auth/gmail.modify https://www.googleapis.com/auth/gmail.settings.basic"
        ));
        assert!(!has_gmail_scopes("openid https://www.googleapis.com/auth/gmail.modify"));
        assert!(!has_gmail_scopes("openid email"));
    }

    #[test]
    fn background_renews_before_expiry_and_reuses_live_access() {
        let mut account = AccountAccess::default();
        let live = || Ok(AccessToken { token: Zeroizing::new("live".into()), expires_at: expiry(3600) });
        let no_unlock = || Err(ApiError::KeyringUnavailable);
        let send = |token: &str| {
            assert_eq!(token, "live");
            Ok(String::new())
        };
        account.request(live, send).unwrap();
        account.request(no_unlock, send).unwrap();
        for seconds in [300, 0] {
            account.token = Some(AccessToken { token: Zeroizing::new("old".into()), expires_at: expiry(seconds) });
            account.request(live, send).unwrap();
        }
    }

    #[test]
    fn push_during_a_request_wakes_the_next_wait_but_never_bypasses_lock() {
        use DesktopEvent::{Locked, Push, Unlocked};
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(Unlocked).unwrap();
        let mut account = AccountAccess::watch(rx).unwrap();
        tx.send(Push).unwrap();
        account.update_desktop().unwrap();
        tx.send(Locked).unwrap();
        tx.send(Push).unwrap();
        drop(tx);
        // A pending wake returns before the receiver disconnects. The locked wake cannot.
        assert_eq!(account.wait(Duration::from_secs(1)), Ok(()));
        assert_eq!(account.wait(Duration::from_secs(1)), Err(ApiError::DesktopInactive));
    }

    #[test]
    fn lock_during_renewal_discards_the_result_before_sending() {
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(DesktopEvent::Unlocked).unwrap();
        let mut account = AccountAccess::watch(rx).unwrap();
        let result = account.request(
            || {
                tx.send(DesktopEvent::Locked).unwrap();
                Ok(AccessToken { token: Zeroizing::new("live".into()), expires_at: expiry(3600) })
            },
            |_| unreachable!(),
        );
        assert_eq!(result, Err(ApiError::DesktopInactive));
        tx.send(DesktopEvent::Unlocked).unwrap();
        account.wait(Duration::from_mins(1)).unwrap();
        assert_eq!(account.request(|| Err(ApiError::Transient), |_| unreachable!()), Err(ApiError::Transient));
    }

    #[test]
    fn sleep_and_lock_require_both_resume_and_unlock_in_either_order() {
        use DesktopEvent::{Locked, Resume, Suspend, Unlocked};
        let mut account = AccountAccess::default();
        let live = || Ok(AccessToken { token: Zeroizing::new("live".into()), expires_at: expiry(3600) });
        let send = |_: &str| Ok(String::new());
        for (first, last) in [(Resume, Unlocked), (Unlocked, Resume)] {
            account.request(live, send).unwrap();
            assert!(!account.desktop(Locked));
            assert!(!account.desktop(Suspend));
            assert!(!account.desktop(first));
            assert_eq!(account.request(live, send), Err(ApiError::DesktopInactive));
            assert!(account.desktop(last));
            assert!(!account.desktop(last));
            assert_eq!(account.request(|| Err(ApiError::Transient), send), Err(ApiError::Transient));
        }
        assert!(!account.desktop(Suspend));
        assert!(account.desktop(Resume));
    }

    #[test]
    fn cancelled_unlock_stays_paused_until_retry_or_real_unlock() {
        use DesktopEvent::{Locked, Retry, Unlocked};
        let mut account = AccountAccess::default();
        let send = |_: &str| Ok(String::new());
        for error in [ApiError::PortalMissing, ApiError::KeyringUnavailable] {
            assert_eq!(account.request(|| Err(error), send), Err(error));
            assert!(!account.desktop(DesktopEvent::Push));
            assert!(!account.desktop(Unlocked));
            assert_eq!(account.request(|| Err(ApiError::Transient), send), Err(error));
            if error == ApiError::PortalMissing {
                assert!(account.desktop(Retry));
            } else {
                assert!(!account.desktop(Locked));
                assert!(account.desktop(Unlocked));
            }
        }
    }

    #[test]
    fn background_replaces_a_rejected_bearer_only_once() {
        let mut account = AccountAccess::default();
        let token = |s: &str| Ok(AccessToken { token: Zeroizing::new(s.into()), expires_at: expiry(3600) });
        account.request(|| token("old"), |_| Ok(String::new())).unwrap();
        let mut tried = Vec::new();
        let result = account.request(
            || token("new"),
            |value| {
                tried.push(value.to_owned());
                Err(ApiError::Auth)
            },
        );
        assert_eq!(tried, ["old", "new"]);
        assert_eq!(result, Err(ApiError::Auth));
        assert!(!account.desktop(DesktopEvent::Locked));
        assert!(!account.desktop(DesktopEvent::Unlocked));
        assert_eq!(account.request(|| token("new"), |_| Ok(String::new())), Err(ApiError::Auth));
    }

    #[test]
    fn pkce_challenge_matches_rfc_7636_appendix_b() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn redirect_needs_our_state_before_its_code_or_error_counts() {
        assert_eq!(parse_redirect("/?state=s1&code=4%2F0Ab_x&scope=a+b", "s1").unwrap(), "4/0Ab_x");
        assert!(matches!(parse_redirect("/?state=other&code=x", "s1"), Err(OAuthError::StateMismatch)));
        assert!(matches!(parse_redirect("/?code=x", "s1"), Err(OAuthError::StateMismatch)));
        assert!(
            matches!(parse_redirect("/?error=access_denied&state=s1", "s1"), Err(OAuthError::Denied(e)) if e == "access_denied")
        );
        assert_eq!(decode("a%2"), "a%2");
        assert_eq!(encode("a b/é"), "a%20b%2F%C3%A9");
    }
}
