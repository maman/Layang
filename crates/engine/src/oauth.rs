//! Google sign-in for an installed app: PKCE S256, a loopback redirect, and token refresh.
//! Google's Desktop app clients also need their (public) client secret on every token call.

use std::fmt;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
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
pub const SCOPES: &str = "openid email https://www.googleapis.com/auth/gmail.modify \
                          https://www.googleapis.com/auth/gmail.settings.basic";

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
    /// The user declined, or Google returned this `error` value.
    Denied(String),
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

/// A wake may use an existing bearer but must never trigger an unlock dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interaction {
    Background,
    Foreground,
}

#[derive(Debug, Default)]
pub struct AccountAccess {
    token: Option<AccessToken>,
}

impl AccountAccess {
    /// Clear on desktop lock, suspend, account removal or expiry.
    pub fn clear(&mut self) {
        self.token = None;
    }

    /// Reuse a live bearer. Only foreground work can acquire one, including after a 401.
    pub fn request(
        &mut self,
        interaction: Interaction,
        renew: impl FnOnce() -> Result<AccessToken, ApiError>,
        mut send: impl FnMut(&str) -> Result<String, ApiError>,
    ) -> Result<String, ApiError> {
        if let Some(access) = &self.token
            && Instant::now() < access.expires_at
        {
            match send(&access.token) {
                Err(ApiError::Auth) => (),
                result => return result,
            }
        }
        self.clear();
        if interaction == Interaction::Background {
            return Err(ApiError::NeedsForeground);
        }
        let access = renew()?;
        if access.expires_at <= Instant::now() {
            return Err(ApiError::Transient);
        }
        let result = send(&access.token);
        if !matches!(result, Err(ApiError::Auth)) {
            self.token = Some(access);
        }
        result
    }
}

/// Drop the platform keyring before sending anything over the network.
pub fn renew_access(http: &Http, client: &OAuthClient, sub: &str) -> Result<AccessToken, ApiError> {
    let token = Vault::open()
        .and_then(|vault| vault.load(sub))
        .map_err(|e| match e {
            VaultError::PortalMissing => ApiError::PortalMissing,
            VaultError::Unavailable(_) | VaultError::Store(_) => ApiError::KeyringUnavailable,
        })?
        .ok_or(ApiError::Auth)?;
    refresh(http, client, &token).map_err(|e| match e {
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

/// A sign-in waiting for the browser to come back to the loopback port.
pub struct Authorization {
    /// Open this in the user's browser.
    pub url: String,
    listener: TcpListener,
    redirect_uri: String,
    state: String,
    verifier: Zeroizing<String>,
}

impl fmt::Debug for Authorization {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Authorization").field("redirect_uri", &self.redirect_uri).finish_non_exhaustive()
    }
}

/// Starts a sign-in: listens on a random loopback port and builds the consent URL.
pub fn begin(client: &OAuthClient) -> Result<Authorization, OAuthError> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let redirect_uri = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let verifier = Zeroizing::new(random_token()?);
    let state = random_token()?;
    let url = format!(
        "{AUTH_URL}?response_type=code&access_type=offline&prompt=consent&code_challenge_method=S256\
         &client_id={}&redirect_uri={}&scope={}&code_challenge={}&state={}",
        encode(&client.id),
        encode(&redirect_uri),
        encode(SCOPES),
        challenge(&verifier),
        state
    );
    Ok(Authorization { url, listener, redirect_uri, state, verifier })
}

impl Authorization {
    /// Waits for the redirect, answers the browser, and exchanges the code (one-shot).
    pub fn finish(self, http: &Http, client: &OAuthClient, timeout: Duration) -> Result<SignedIn, OAuthError> {
        self.listener.set_nonblocking(true)?;
        let deadline = Instant::now() + timeout;
        let code = loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false)?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    let mut line = Zeroizing::new(String::new());
                    BufReader::new(&stream).read_line(&mut line)?;
                    // "GET /?code=…&state=… HTTP/1.1"; anything else, such as /favicon.ico, is ignored.
                    let Some(target) = line.split_whitespace().nth(1).filter(|t| t.starts_with("/?")) else {
                        let _ = (&stream).write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
                        continue;
                    };
                    let result = parse_redirect(target, &self.state);
                    let page = if result.is_ok() {
                        "Layang is signed in. You can close this tab and return to the app."
                    } else {
                        "Layang was not given access. You can close this tab and return to the app."
                    };
                    let _ = write!(
                        &stream,
                        "HTTP/1.1 200 OK\r\ncontent-type: text/plain; charset=utf-8\r\ncontent-length: {}\r\n\r\n{page}",
                        page.len()
                    );
                    break Zeroizing::new(result?);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() > deadline {
                        return Err(OAuthError::TimedOut);
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                Err(e) => return Err(e.into()),
            }
        };
        let form = token_form(&[
            ("grant_type", "authorization_code"),
            ("code", &code),
            ("code_verifier", &self.verifier),
            ("redirect_uri", &self.redirect_uri),
            ("client_id", &client.id),
            ("client_secret", &client.secret),
        ]);
        let tokens = token_call(http, form)?;
        let refresh_token = tokens.refresh_token.ok_or_else(|| OAuthError::Decode("no refresh_token".into()))?;
        let id_token = tokens.id_token.ok_or_else(|| OAuthError::Decode("no id_token".into()))?;
        let claims = id_claims(&id_token)?;
        Ok(SignedIn {
            refresh_token,
            access: AccessToken { token: tokens.access_token, expires_at: expiry(tokens.expires_in) },
            sub: claims.sub,
            email: claims.email,
        })
    }
}

/// Exchanges a refresh token for a new access token (one-shot).
pub fn refresh(http: &Http, client: &OAuthClient, refresh_token: &str) -> Result<AccessToken, OAuthError> {
    let form = token_form(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", &client.id),
        ("client_secret", &client.secret),
    ]);
    let tokens = token_call(http, form)?;
    Ok(AccessToken { token: tokens.access_token, expires_at: expiry(tokens.expires_in) })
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

    #[test]
    fn wakes_use_only_live_access_and_never_renew_even_on_401() {
        use Interaction::{Background, Foreground};
        let mut account = AccountAccess::default();
        let live = || Ok(AccessToken { token: Zeroizing::new("live".into()), expires_at: expiry(60) });
        let no_unlock = || Err(ApiError::KeyringUnavailable);
        let send = |token: &str| {
            assert_eq!(token, "live");
            Ok(String::new())
        };
        let deferred = Err(ApiError::NeedsForeground);
        assert_eq!(account.request(Background, no_unlock, send), deferred);
        account.request(Foreground, live, send).unwrap();
        account.request(Background, no_unlock, send).unwrap();
        assert_eq!(account.request(Background, no_unlock, |_| Err(ApiError::Auth)), deferred);
        assert_eq!(account.request(Background, no_unlock, send), deferred);
        account.request(Foreground, live, send).unwrap();
        account.clear();
        assert_eq!(account.request(Background, no_unlock, send), deferred);
        account.token = Some(AccessToken { token: Zeroizing::new("expired".into()), expires_at: Instant::now() });
        assert_eq!(account.request(Background, no_unlock, send), deferred);
        assert_eq!(account.request(Foreground, no_unlock, send), Err(ApiError::KeyringUnavailable));
    }

    #[test]
    fn foreground_replaces_a_rejected_bearer_only_once() {
        let mut account = AccountAccess::default();
        let token = |s: &str| Ok(AccessToken { token: Zeroizing::new(s.into()), expires_at: expiry(60) });
        account.request(Interaction::Foreground, || token("old"), |_| Ok(String::new())).unwrap();
        let mut tried = Vec::new();
        let result = account.request(
            Interaction::Foreground,
            || token("new"),
            |value| {
                tried.push(value.to_owned());
                Err(ApiError::Auth)
            },
        );
        assert_eq!(tried, ["old", "new"]);
        assert_eq!(result, Err(ApiError::Auth));
        assert_eq!(
            account.request(Interaction::Background, || token("new"), |_| Ok(String::new())),
            Err(ApiError::NeedsForeground)
        );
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
