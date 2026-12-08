// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Origin-bound HTTP transport for iControl REST.

use std::time::Duration;

use base64::Engine as _;
use ureq::http::header::{AUTHORIZATION, HOST, HeaderValue};
use ureq::http::uri::Authority;
use ureq::http::{Request, Response, Uri};

/// Raw origin-relative HTTP requests, with status, headers and body preserved.
pub trait Transport {
    /// Send one request without retrying it.
    ///
    /// # Errors
    /// Returns request-construction or transport failures.
    fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, Error>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Delivery {
    NotSent,
    MaybeDelivered,
    Answered,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid REST request: {0}")]
    Request(String),
    #[error("REST connection could not be established: {0}")]
    Connect(String),
    #[error("REST exchange failed: {0}")]
    Exchange(String),
    #[error("REST response body could not be read: {0}")]
    Body(String),
}

impl Error {
    #[must_use]
    pub fn delivery(&self) -> Delivery {
        match self {
            Self::Connect(_) | Self::Request(_) => Delivery::NotSent,
            Self::Exchange(_) | Self::Body(_) => Delivery::MaybeDelivered,
        }
    }
}

/// Authentication supplied by the caller's credential store.
#[derive(Clone, Copy)]
pub enum Authentication<'a> {
    Anonymous,
    Basic { user: &'a str, password: &'a str },
    Token(&'a str),
}

pub struct Options {
    pub verify_tls: bool,
    pub timeout: Option<Duration>,
    pub response_limit: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            verify_tls: true,
            timeout: Some(Duration::from_secs(30)),
            response_limit: 16 * 1024 * 1024,
        }
    }
}

/// Reusable HTTPS client bound to a single management origin.
pub struct Client {
    authority: Authority,
    agent: ureq::Agent,
    authentication: Option<(ureq::http::HeaderName, HeaderValue)>,
    response_limit: u64,
}

impl Client {
    /// Build a client for an HTTPS management authority such as `bigip:443`.
    ///
    /// # Errors
    /// Returns an error for a malformed authority or authentication header.
    pub fn new(
        authority: &str,
        authentication: Authentication<'_>,
        options: &Options,
    ) -> Result<Self, Error> {
        if authority.contains('@') {
            return Err(Error::Request(
                "credentials are not part of the authority".into(),
            ));
        }
        let authority: Authority =
            authority
                .parse()
                .map_err(|_: ureq::http::uri::InvalidUri| {
                    Error::Request("invalid management authority".into())
                })?;
        let authentication = match authentication {
            Authentication::Anonymous => None,
            Authentication::Basic { user, password } => {
                let encoded =
                    base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
                Some((AUTHORIZATION, format!("Basic {encoded}")))
            }
            Authentication::Token(token) => Some((
                "x-f5-auth-token".parse().expect("static header name"),
                token.to_owned(),
            )),
        }
        .map(|(name, value)| {
            let mut value = HeaderValue::from_str(&value)
                .map_err(|_| Error::Request("invalid authentication header".into()))?;
            value.set_sensitive(true);
            Ok((name, value))
        })
        .transpose()?;
        let tls = ureq::tls::TlsConfig::builder()
            .disable_verification(!options.verify_tls)
            .build();
        let config = ureq::config::Config::builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_global(options.timeout)
            .build();
        Ok(Self {
            authority,
            agent: ureq::Agent::new_with_config(config),
            authentication,
            response_limit: options.response_limit,
        })
    }

    fn origin_uri(&self, relative: &Uri) -> Result<Uri, Error> {
        let target = relative
            .path_and_query()
            .filter(|target| target.as_str().starts_with('/') && !target.as_str().starts_with("//"))
            .filter(|_| relative.authority().is_none() && relative.scheme().is_none())
            .ok_or_else(|| Error::Request("an origin-relative request path is required".into()))?;
        Uri::builder()
            .scheme("https")
            .authority(self.authority.clone())
            .path_and_query(target.clone())
            .build()
            .map_err(|error| Error::Request(error.to_string()))
    }
}

impl Transport for Client {
    fn send(&self, mut request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, Error> {
        *request.uri_mut() = self.origin_uri(request.uri())?;
        request.headers_mut().remove(HOST);
        if let Some((name, value)) = &self.authentication {
            request.headers_mut().insert(name.clone(), value.clone());
        }
        let response = self
            .agent
            .run(request)
            .map_err(|error| exchange_error(&error))?;
        let (parts, mut body) = response.into_parts();
        let bytes = body
            .with_config()
            .limit(self.response_limit)
            .read_to_vec()
            .map_err(|error| Error::Body(error.to_string()))?;
        Ok(Response::from_parts(parts, bytes))
    }
}

fn exchange_error(error: &ureq::Error) -> Error {
    use std::io::ErrorKind;
    match error {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => {
            Error::Connect(error.to_string())
        }
        ureq::Error::Io(io)
            if matches!(
                io.kind(),
                ErrorKind::ConnectionRefused | ErrorKind::AddrNotAvailable
            ) =>
        {
            Error::Connect(error.to_string())
        }
        _ => Error::Exchange(error.to_string()),
    }
}
