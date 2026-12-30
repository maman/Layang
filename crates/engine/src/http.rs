// SPDX-FileCopyrightText: 2026 Achmad Mahardi
//
// SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only

//! One pooled HTTP/2 client for every account, on a current-thread tokio runtime
//! owned by the sync thread. Calls block that thread until the response is read.

use std::io::Read;
use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::header::{ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, HeaderValue, USER_AGENT};
use hyper::{Method, Request};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use tokio::runtime::Runtime;
use zeroize::Zeroizing;

use crate::sync::ApiError;

/// Google serves gzip only to clients whose User-Agent says they accept it.
const UA: &str = concat!("Layang/", env!("CARGO_PKG_VERSION"), " (gzip)");

/// A response body with its status, already decompressed.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    /// The body on 2xx, otherwise the failure the caller acts on. Gmail answers some empty
    /// listings, such as `messages.list` on an empty Trash, with 204 and no body; that reads as `{}`.
    pub fn ok(self) -> Result<String, ApiError> {
        match self.status {
            204 => Ok("{}".to_owned()),
            200..300 => Ok(self.body),
            _ => Err(ApiError::from_status(self.status, &self.body)),
        }
    }
}

pub struct Http {
    rt: Runtime,
    client: Client<HttpsConnector<HttpConnector>, Full<Bytes>>,
}

impl std::fmt::Debug for Http {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Http")
    }
}

impl Http {
    /// Builds the runtime and client, with the system's CA roots.
    pub fn new() -> std::io::Result<Http> {
        let rt = tokio::runtime::Builder::new_current_thread().enable_io().enable_time().build()?;
        let https = hyper_rustls::HttpsConnectorBuilder::new()
            .with_provider_and_native_roots(rustls::crypto::aws_lc_rs::default_provider())?
            .https_only()
            .enable_http1()
            .enable_http2()
            .build();
        let client = Client::builder(TokioExecutor::new()).build(https);
        Ok(Http { rt, client })
    }

    /// GET with a bearer token.
    pub fn get(&self, url: &str, bearer: &str) -> Result<Response, ApiError> {
        self.send(Method::GET, url, Some(bearer), None)
    }

    /// POST of an `application/x-www-form-urlencoded` body.
    pub(crate) fn post_form(&self, url: &str, form: Zeroizing<String>) -> Result<Response, ApiError> {
        self.send(Method::POST, url, None, Some(("application/x-www-form-urlencoded", Bytes::from_owner(form))))
    }

    /// POST of a JSON body with a bearer token.
    pub fn post_json(&self, url: &str, bearer: &str, json: String) -> Result<Response, ApiError> {
        let body = Bytes::from_owner(Zeroizing::new(json));
        self.send(Method::POST, url, Some(bearer), Some(("application/json", body)))
    }

    pub fn delete_json(&self, url: &str, bearer: &str, json: String) -> Result<Response, ApiError> {
        self.send(Method::DELETE, url, Some(bearer), Some(("application/json", json.into())))
    }

    pub fn put_json(&self, url: &str, bearer: &str, json: String) -> Result<Response, ApiError> {
        self.send(Method::PUT, url, Some(bearer), Some(("application/json", json.into())))
    }

    pub fn patch_json(&self, url: &str, bearer: &str, json: String) -> Result<Response, ApiError> {
        self.send(Method::PATCH, url, Some(bearer), Some(("application/json", json.into())))
    }

    fn send(
        &self,
        method: Method,
        url: &str,
        bearer: Option<&str>,
        body: Option<(&str, Bytes)>,
    ) -> Result<Response, ApiError> {
        let mut req = Request::builder().method(method).uri(url).header(USER_AGENT, UA).header(ACCEPT_ENCODING, "gzip");
        if let Some(token) = bearer {
            let bytes = Bytes::from_owner(Zeroizing::new(format!("Bearer {token}")));
            let mut value = HeaderValue::from_maybe_shared(bytes).map_err(|_| ApiError::Auth)?;
            value.set_sensitive(true);
            req = req.header(AUTHORIZATION, value);
        }
        let body = match body {
            Some((content_type, body)) => {
                req = req.header(CONTENT_TYPE, content_type);
                Full::new(body)
            }
            None => Full::new(Bytes::new()),
        };
        let req = req.body(body).map_err(|_| ApiError::Permanent(400))?;
        self.rt.block_on(async {
            // A pooled connection can go silent across suspend, including mid-response.
            let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
            let res = tokio::time::timeout_at(deadline, self.client.request(req))
                .await
                .map_err(|_| ApiError::Transient)?
                .map_err(|_| ApiError::Transient)?;
            let status = res.status().as_u16();
            let gzip = res.headers().get(CONTENT_ENCODING).is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"gzip"));
            let bytes = tokio::time::timeout_at(deadline, res.into_body().collect())
                .await
                .map_err(|_| ApiError::Transient)?
                .map_err(|_| ApiError::Transient)?
                .to_bytes();
            let mut body = String::new();
            if gzip {
                flate2::read::GzDecoder::new(&bytes[..]).read_to_string(&mut body).map_err(|_| ApiError::Transient)?;
            } else {
                body = String::from_utf8(bytes.to_vec()).map_err(|_| ApiError::Transient)?;
            }
            Ok(Response { status, body })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_204_listing_reads_as_an_empty_object_and_errors_keep_their_meaning() {
        assert_eq!(Response { status: 204, body: String::new() }.ok(), Ok("{}".to_owned()));
        assert_eq!(Response { status: 200, body: "{\"a\":1}".into() }.ok(), Ok("{\"a\":1}".to_owned()));
        assert_eq!(Response { status: 404, body: String::new() }.ok(), Err(ApiError::NotFound));
    }
}
