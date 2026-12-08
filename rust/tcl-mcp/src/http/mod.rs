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

mod auth;
mod config;
#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router, routing::get};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{hmac, rand::SystemRandom};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

use self::auth::{Auth, JwtVerifier, Principal, Rejection, valid_bearer};
pub(super) use self::config::Options;
use self::config::{Access, HttpConfig};

const MCP_PATH: &str = "/mcp";
const METADATA_PATH: &str = "/.well-known/oauth-protected-resource";
const RESOURCE_METADATA_PATH: &str = "/.well-known/oauth-protected-resource/mcp";
const SESSION_HEADER: &str = "mcp-session-id";

struct App {
    access: Access,
    auth: Auth,
    metadata: Value,
    metadata_url: Url,
    session_key: hmac::Key,
}

impl App {
    fn new(access: Access, auth: Auth, resource: Url) -> Result<Self, &'static str> {
        let mut metadata = json!({
            "resource": resource.as_str(),
            "bearer_methods_supported": ["header"]
        });
        if let Some(jwt) = &auth.jwt {
            metadata["authorization_servers"] = json!([jwt.config.issuer]);
            if !jwt.config.scopes.is_empty() {
                metadata["scopes_supported"] = json!(jwt.config.scopes);
            }
        }
        let mut metadata_url = resource;
        metadata_url.set_path(RESOURCE_METADATA_PATH);
        let session_key = hmac::Key::generate(hmac::HMAC_SHA256, &SystemRandom::new())
            .map_err(|_| "could not generate an HTTP session key")?;
        Ok(Self {
            access,
            auth,
            metadata,
            metadata_url,
            session_key,
        })
    }

    fn challenge(&self, rejection: Option<&Rejection>) -> Response {
        let mut challenge = format!("Bearer resource_metadata=\"{}\"", self.metadata_url);
        let status = match rejection {
            None => StatusCode::UNAUTHORIZED,
            Some(Rejection::Invalid) => {
                challenge.push_str(", error=\"invalid_token\"");
                StatusCode::UNAUTHORIZED
            }
            Some(Rejection::Scope) => {
                challenge.push_str(", error=\"insufficient_scope\"");
                if let Some(jwt) = &self.auth.jwt {
                    let _ = write!(challenge, ", scope=\"{}\"", jwt.config.scopes.join(" "));
                }
                StatusCode::FORBIDDEN
            }
        };
        (
            status,
            [
                (header::WWW_AUTHENTICATE, challenge),
                (header::CACHE_CONTROL, "no-store".into()),
            ],
        )
            .into_response()
    }
}

pub(super) async fn serve(config: HttpConfig) -> Result<(), Box<dyn std::error::Error>> {
    let jwt = match config.jwt {
        Some(config) => Some(JwtVerifier::new(config).await?),
        None => None,
    };
    let app = App::new(
        config.access,
        Auth {
            token: config.token,
            jwt,
        },
        config.resource,
    )?;
    let listener = TcpListener::bind(config.listen).await?;
    serve_listener(listener, app, shutdown_signal()).await?;
    Ok(())
}

fn router(app: Arc<App>, cancellation: CancellationToken) -> Router {
    // The route layer validates Host and Origin for MCP and discovery alike.
    let transport = StreamableHttpServerConfig::default()
        .disable_allowed_hosts()
        .with_cancellation_token(cancellation);
    let service = StreamableHttpService::new(
        || Ok(crate::TclMcp::default()),
        Arc::new(LocalSessionManager::default()),
        transport,
    );
    Router::new()
        .route_service(MCP_PATH, service)
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            authenticate,
        ))
        .route(RESOURCE_METADATA_PATH, get(metadata))
        .route(METADATA_PATH, get(metadata))
        .route_layer(middleware::from_fn_with_state(
            Arc::clone(&app),
            validate_access,
        ))
        .with_state(app)
}

async fn serve_listener(
    listener: TcpListener,
    app: App,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let cancellation = CancellationToken::new();
    let refresh_task = app
        .auth
        .jwt
        .as_ref()
        .map(|jwt| jwt.spawn_refresh(cancellation.clone(), auth::JWKS_REFRESH));
    let service = router(Arc::new(app), cancellation.clone());
    let stop = cancellation.clone();
    let result = axum::serve(listener, service)
        .with_graceful_shutdown(async move {
            shutdown.await;
            stop.cancel();
        })
        .await;
    cancellation.cancel();
    if let Some(refresh) = refresh_task {
        let _ = refresh.await;
    }
    result
}

async fn shutdown_signal() {
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

async fn validate_access(State(app): State<Arc<App>>, request: Request, next: Next) -> Response {
    if !app.access.is_allowed(request.uri(), request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

async fn metadata(State(app): State<Arc<App>>) -> Json<Value> {
    Json(app.metadata.clone())
}

fn bearer(headers: &HeaderMap) -> Result<Option<&str>, Rejection> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(Rejection::Invalid);
    }
    let (scheme, token) = value
        .to_str()
        .ok()
        .and_then(|s| s.split_once(' '))
        .ok_or(Rejection::Invalid)?;
    let token = token.trim_start_matches(' ');
    if !scheme.eq_ignore_ascii_case("bearer") || !valid_bearer(token) {
        return Err(Rejection::Invalid);
    }
    Ok(Some(token))
}

async fn authenticate(State(app): State<Arc<App>>, mut request: Request, next: Next) -> Response {
    let principal = match bearer(request.headers())
        .and_then(|token| token.map(|token| app.auth.authenticate(token)).transpose())
    {
        Ok(Some(principal)) => principal,
        Ok(None) => return app.challenge(None),
        Err(error) => return app.challenge(Some(&error)),
    };
    // rmcp exposes request headers to the tool handler. The credential is only
    // needed by this middleware.
    request.headers_mut().remove(header::AUTHORIZATION);
    let mut sessions = request.headers().get_all(SESSION_HEADER).iter();
    if let Some(session) = sessions.next() {
        if sessions.next().is_some() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let Some(session) = session
            .to_str()
            .ok()
            .and_then(|session| verify_session(&app.session_key, &principal, session))
        else {
            return StatusCode::NOT_FOUND.into_response();
        };
        request.headers_mut().insert(SESSION_HEADER, session);
    }
    let mut response = next.run(request).await;
    if let Some(session) = response.headers_mut().remove(SESSION_HEADER) {
        let session = session.to_str().expect("rmcp session ID is ASCII");
        let tag = hmac::sign(&app.session_key, &session_data(&principal, session));
        let bound = format!("{session}.{}", URL_SAFE_NO_PAD.encode(tag.as_ref()));
        response.headers_mut().insert(
            SESSION_HEADER,
            HeaderValue::from_str(&bound).expect("ASCII session ID"),
        );
    }
    // The current transport does not make authenticated MCP replies public-cacheable,
    // including discovery replies from the MCP service itself.
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

fn session_data(principal: &Principal, session: &str) -> Vec<u8> {
    let mut data = session.as_bytes().to_vec();
    data.push(0);
    match principal {
        Principal::Static => data.push(0),
        Principal::Jwt(subject) => {
            data.push(1);
            data.extend(subject.as_bytes());
        }
    }
    data
}

fn verify_session(key: &hmac::Key, principal: &Principal, header: &str) -> Option<HeaderValue> {
    let (session, tag) = header.rsplit_once('.')?;
    let tag = URL_SAFE_NO_PAD.decode(tag).ok()?;
    hmac::verify(key, &session_data(principal, session), &tag).ok()?;
    HeaderValue::from_str(session).ok()
}
