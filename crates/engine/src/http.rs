//! One pooled HTTP/2 client for every account, on a current-thread tokio runtime
//! owned by the sync thread. Calls block that thread until the response is read.

use std::io::Read;

use http_body_util::{BodyExt, Full};
use hyper::body::Bytes;
use hyper::header::{ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, USER_AGENT};
use hyper::{Method, Request};
use hyper_rustls::HttpsConnector;
use hyper_util::client::legacy::Client;
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::rt::TokioExecutor;
use tokio::runtime::Runtime;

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
    /// The body on 2xx, otherwise the failure the caller acts on.
    pub fn ok(self) -> Result<String, ApiError> {
        if (200..300).contains(&self.status) {
            Ok(self.body)
        } else {
            Err(ApiError::from_status(self.status, &self.body))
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
    pub fn post_form(&self, url: &str, form: String) -> Result<Response, ApiError> {
        self.send(Method::POST, url, None, Some(form))
    }

    fn send(
        &self,
        method: Method,
        url: &str,
        bearer: Option<&str>,
        form: Option<String>,
    ) -> Result<Response, ApiError> {
        let mut req = Request::builder().method(method).uri(url).header(USER_AGENT, UA).header(ACCEPT_ENCODING, "gzip");
        if let Some(token) = bearer {
            req = req.header(AUTHORIZATION, format!("Bearer {token}"));
        }
        let body = match form {
            Some(form) => {
                req = req.header(CONTENT_TYPE, "application/x-www-form-urlencoded");
                Full::new(Bytes::from(form))
            }
            None => Full::new(Bytes::new()),
        };
        let req = req.body(body).map_err(|_| ApiError::Permanent(400))?;
        self.rt.block_on(async {
            let res = self.client.request(req).await.map_err(|_| ApiError::Transient)?;
            let status = res.status().as_u16();
            let gzip = res.headers().get(CONTENT_ENCODING).is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"gzip"));
            let bytes = res.into_body().collect().await.map_err(|_| ApiError::Transient)?.to_bytes();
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
