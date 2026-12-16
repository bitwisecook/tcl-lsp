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

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::{Value, json};

use base64::Engine as _;
use ureq::http::header::{AUTHORIZATION, HOST, HeaderValue};
use ureq::http::uri::Authority;
use ureq::http::{Method, Request, Response, Uri};
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{ConnectionDetails, Connector, DefaultConnector};

use crate::response::ApplianceError;

/// Raw origin-relative HTTP requests, with status, headers and body preserved.
pub trait Transport {
    /// Send one request without retrying it.
    ///
    /// # Errors
    /// Returns request-construction or transport failures.
    fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, Error>;

    /// Re-authenticate after an explicitly rejected session token.
    ///
    /// # Errors
    /// Returns authentication or transport failures. Basic and caller-owned
    /// tokens return false.
    fn refresh_rejected_token(&self) -> Result<bool, Error> {
        Ok(false)
    }

    /// Re-pin an endpoint's paging link to the current management origin.
    ///
    /// # Errors
    /// Returns an error if the link names another origin.
    fn page_path(&self, link: &str) -> Result<String, Error> {
        page_path(link, None)
    }

    /// An isolated response script may identify itself for lifecycle fixtures.
    /// Network transports leave this unset.
    fn fixture_identity(&self) -> Option<&str> {
        None
    }

    /// An isolated response script may exercise guarded transaction paths.
    fn fixture_if_match(&self) -> bool {
        false
    }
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
    #[error(transparent)]
    Authentication(Box<ApplianceError>),
    #[error("live iControl REST mutation is disabled")]
    MutationDisabled,
    #[error("REST response body could not be read: {0}")]
    Body(String),
}

impl Error {
    #[must_use]
    pub fn delivery(&self) -> Delivery {
        match self {
            Self::Connect(_) | Self::Request(_) | Self::MutationDisabled => Delivery::NotSent,
            Self::Exchange(_) | Self::Body(_) => Delivery::MaybeDelivered,
            Self::Authentication(_) => Delivery::Answered,
        }
    }
}

/// Authentication supplied by the caller's credential store.
#[derive(Clone, Copy)]
pub enum Authentication<'a> {
    Anonymous,
    Basic {
        user: &'a str,
        password: &'a str,
    },
    Token(&'a str),
    ManagedToken {
        user: &'a str,
        password: &'a str,
        provider: &'a str,
    },
}

pub struct Options {
    pub verify_tls: bool,
    pub timeout: Option<Duration>,
    pub connect_timeout: Duration,
    pub response_limit: u64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            verify_tls: true,
            timeout: Some(Duration::from_secs(30)),
            connect_timeout: Duration::from_secs(5),
            response_limit: 16 * 1024 * 1024,
        }
    }
}

/// Reusable HTTPS client bound to a single management origin.
pub struct Client {
    authority: Authority,
    agent: ureq::Agent,
    session: Mutex<Session>,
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
            Authentication::Anonymous => Session::Fixed(None),
            Authentication::Basic { user, password } => {
                let encoded =
                    base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
                Session::Fixed(Some((
                    AUTHORIZATION,
                    sensitive(&format!("Basic {encoded}"))?,
                )))
            }
            Authentication::Token(token) => Session::Fixed(Some((TOKEN_HEADER, sensitive(token)?))),
            Authentication::ManagedToken {
                user,
                password,
                provider,
            } => Session::Managed(ManagedSession {
                login: json!({"username": user, "password": password, "loginProviderName": provider}),
                token: None,
            }),
        };
        let tls = ureq::tls::TlsConfig::builder()
            .disable_verification(!options.verify_tls)
            .build();
        let config = ureq::config::Config::builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_global(options.timeout)
            .timeout_connect(Some(options.connect_timeout))
            .timeout_resolve(Some(options.connect_timeout))
            .build();
        Ok(Self {
            authority,
            agent: ureq::Agent::with_parts(
                config,
                ConnectionSetup::default(),
                DefaultResolver::default(),
            ),
            session: Mutex::new(authentication),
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
    /// Revoke the current managed token. Call before dropping the client.
    ///
    /// # Errors
    /// Returns an error when the revocation could not be verified.
    pub fn close(&mut self) -> Result<(), Error> {
        let session = self.session.get_mut().map_err(|_| poisoned_session())?;
        let token = match session {
            Session::Managed(session) => session.token.clone(),
            _ => None,
        };
        if let Some(token) = token
            && Instant::now() < token.expires_at
        {
            self.revoke(&token)?;
        }
        *self.session.get_mut().map_err(|_| poisoned_session())? = Session::Closed;
        Ok(())
    }

    fn authenticate(&self, session: &mut ManagedSession) -> Result<HeaderValue, Error> {
        if let Some(token) = &session.token
            && Instant::now() < token.refresh_at
        {
            return Ok(token.header.clone());
        }
        if let Some(token) = &session.token {
            if Instant::now() < token.expires_at {
                self.revoke(token)?;
            }
            session.token = None;
        }
        let request = Request::post(LOGIN)
            .header("content-type", "application/json")
            .body(session.login.to_string().into_bytes())
            .map_err(|error| Error::Request(error.to_string()))?;
        let started = Instant::now();
        let response = self.exchange(request, None)?;
        let value = serde_json::from_slice::<Value>(response.body()).ok();
        let token = value
            .as_ref()
            .and_then(|body| body.get("token"))
            .and_then(|token| serde_json::from_value::<LoginToken>(token.clone()).ok());
        let Some(token) = token.filter(|token| {
            response.status().is_success()
                && token.kind == "shared:authz:tokens:authtokenitemstate"
                && token.timeout > 0
        }) else {
            return Err(Error::Authentication(Box::new(
                ApplianceError::from_response(Method::POST, LOGIN, &response, value.as_ref()),
            )));
        };
        let header = sensitive(&token.token)?;
        let lifetime = Duration::from_secs(token.timeout.min(1200));
        session.token = Some(ManagedToken {
            header: header.clone(),
            refresh_at: started + lifetime.mul_f64(0.9),
            expires_at: started + lifetime,
        });
        Ok(header)
    }

    fn revoke(&self, token: &ManagedToken) -> Result<(), Error> {
        let value = token
            .header
            .to_str()
            .map_err(|_| Error::Request("invalid token".into()))?;
        let path = crate::api::object_path(TOKENS, value);
        let request = Request::delete(path)
            .body(Vec::new())
            .map_err(|_| Error::Request("invalid token path".into()))?;
        let response = self.exchange(request, Some((&TOKEN_HEADER, &token.header)))?;
        let detail = serde_json::from_slice::<Value>(response.body()).ok();
        if response.status().is_success()
            && detail.as_ref().is_some_and(|body| {
                body.get("kind").and_then(Value::as_str)
                    == Some("shared:authz:tokens:authtokenitemstate")
                    && body.get("token").and_then(Value::as_str) == Some(value)
                    && body.get("apiError").is_none()
            })
        {
            return Ok(());
        }
        let mut error =
            ApplianceError::from_response(Method::DELETE, TOKENS, &response, detail.as_ref());
        error.message = error.message.replace(value, "<token>");
        Err(Error::Authentication(Box::new(error)))
    }

    fn exchange(
        &self,
        mut request: Request<Vec<u8>>,
        authentication: Option<(&ureq::http::HeaderName, &HeaderValue)>,
    ) -> Result<Response<Vec<u8>>, Error> {
        *request.uri_mut() = self.origin_uri(request.uri())?;
        request.headers_mut().remove(HOST);
        request.headers_mut().remove(AUTHORIZATION);
        request.headers_mut().remove(TOKEN_HEADER);
        if let Some((name, value)) = authentication {
            request.headers_mut().insert(name.clone(), value.clone());
        }
        let limit = if request.headers().contains_key("content-range") {
            self.response_limit.min(1024 * 1024)
        } else {
            self.response_limit
        };
        let response = self
            .agent
            .run(request)
            .map_err(|error| exchange_error(&error))?;
        let (parts, mut body) = response.into_parts();
        let bytes = body
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|error| Error::Body(error.to_string()))?;
        Ok(Response::from_parts(parts, bytes))
    }
}

const LOGIN: &str = "/mgmt/shared/authn/login";
const TOKENS: &str = "/mgmt/shared/authz/tokens";
const TOKEN_HEADER: ureq::http::HeaderName = ureq::http::HeaderName::from_static("x-f5-auth-token");

enum Session {
    Fixed(Option<(ureq::http::HeaderName, HeaderValue)>),
    Managed(ManagedSession),
    Closed,
}

struct ManagedSession {
    login: Value,
    token: Option<ManagedToken>,
}

#[derive(Clone)]
struct ManagedToken {
    header: HeaderValue,
    refresh_at: Instant,
    expires_at: Instant,
}

#[derive(Deserialize)]
struct LoginToken {
    token: String,
    timeout: u64,
    kind: String,
}

fn sensitive(value: &str) -> Result<HeaderValue, Error> {
    let mut value = HeaderValue::from_str(value)
        .map_err(|_| Error::Request("invalid authentication header".into()))?;
    value.set_sensitive(true);
    Ok(value)
}

fn poisoned_session() -> Error {
    Error::Request("REST authentication state is unavailable".into())
}

impl Transport for Client {
    fn page_path(&self, link: &str) -> Result<String, Error> {
        page_path(link, Some(&self.authority))
    }

    fn refresh_rejected_token(&self) -> Result<bool, Error> {
        let mut session = self.session.lock().map_err(|_| poisoned_session())?;
        let Session::Managed(session) = &mut *session else {
            return Ok(false);
        };
        session.token = None;
        self.authenticate(session)?;
        Ok(true)
    }

    fn send(&self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>, Error> {
        self.origin_uri(request.uri())?;
        if !matches!(
            *request.method(),
            Method::GET | Method::HEAD | Method::OPTIONS
        ) {
            return Err(Error::MutationDisabled);
        }
        let mut session = self.session.lock().map_err(|_| poisoned_session())?;
        match &mut *session {
            Session::Fixed(authentication) => self.exchange(
                request,
                authentication.as_ref().map(|(name, value)| (name, value)),
            ),
            Session::Managed(session) => {
                let token = self.authenticate(session)?;
                self.exchange(request, Some((&TOKEN_HEADER, &token)))
            }
            Session::Closed => Err(Error::Request("REST client is closed".into())),
        }
    }
}

fn page_path(link: &str, management: Option<&Authority>) -> Result<String, Error> {
    let bad_link = || Error::Request("paging link did not name the management origin".into());
    let uri: Uri = link.parse().map_err(|_| bad_link())?;
    if let Some(authority) = uri.authority() {
        let local = authority.as_str() == "localhost";
        if uri.scheme_str() != Some("https") || !(local || management == Some(authority)) {
            return Err(bad_link());
        }
    } else if uri.scheme().is_some() {
        return Err(bad_link());
    }
    uri.path_and_query()
        .map(ureq::http::uri::PathAndQuery::as_str)
        .filter(|path| path.starts_with('/') && !path.starts_with("//"))
        .map(str::to_owned)
        .ok_or_else(bad_link)
}

#[derive(Debug, Default)]
struct ConnectionSetup(DefaultConnector);

impl Connector for ConnectionSetup {
    type Out = <DefaultConnector as Connector>::Out;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<()>,
    ) -> Result<Option<Self::Out>, ureq::Error> {
        self.0
            .connect(details, chained)
            .map_err(|error| ureq::Error::Io(std::io::Error::other(BeforeSend(error))))
    }
}

#[derive(Debug, thiserror::Error)]
#[error(transparent)]
struct BeforeSend(ureq::Error);

fn exchange_error(error: &ureq::Error) -> Error {
    match error {
        ureq::Error::HostNotFound
        | ureq::Error::Timeout(ureq::Timeout::Connect | ureq::Timeout::Resolve) => {
            Error::Connect(error.to_string())
        }
        ureq::Error::Io(io)
            if io
                .get_ref()
                .is_some_and(<dyn std::error::Error + Send + Sync>::is::<BeforeSend>) =>
        {
            Error::Connect(error.to_string())
        }
        _ => Error::Exchange(error.to_string()),
    }
}
