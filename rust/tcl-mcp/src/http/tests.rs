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

use std::sync::RwLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD;
use clap::Parser;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, jwk::Jwk};

use super::auth::{JwtConfig, StaticToken};
use super::*;

const LOCAL_TOKEN: &str = "example-test-token";
const INITIALIZE: &str = r#"{
    "jsonrpc":"2.0","id":1,"method":"initialize",
    "params":{"protocolVersion":"2025-03-26","clientInfo":{"name":"test","version":"1"},"capabilities":{}}
}"#;

fn client() -> ureq::Agent {
    ureq::Agent::config_builder()
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(5)))
        .http_status_as_error(false)
        .build()
        .into()
}

async fn listener() -> (TcpListener, Url) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    (listener, url)
}

fn start(
    listener: TcpListener,
    app: App,
) -> (
    CancellationToken,
    tokio::task::JoinHandle<std::io::Result<()>>,
) {
    let stop = CancellationToken::new();
    let server = tokio::spawn(serve_listener(
        listener,
        app,
        stop.clone().cancelled_owned(),
    ));
    (stop, server)
}

fn app(base: &Url, auth: Auth) -> App {
    App::new(
        Access::new(Vec::new(), &[]).unwrap(),
        auth,
        base.join(MCP_PATH).unwrap(),
    )
    .unwrap()
}

async fn stop(token: CancellationToken, server: tokio::task::JoinHandle<std::io::Result<()>>) {
    token.cancel();
    tokio::time::timeout(Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

fn assert_discovery_and_access(client: &ureq::Agent, mcp_url: &Url, metadata_url: &Url) {
    let mut discovery = client.get(metadata_url.as_str()).call().unwrap();
    assert_eq!(discovery.status(), StatusCode::OK);
    let discovery: Value =
        serde_json::from_str(&discovery.body_mut().read_to_string().unwrap()).unwrap();
    assert_eq!(discovery["resource"], mcp_url.as_str());

    let missing = client.get(mcp_url.as_str()).call().unwrap();
    assert_eq!(missing.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        missing.headers()[header::WWW_AUTHENTICATE],
        format!("Bearer resource_metadata=\"{metadata_url}\"")
    );

    let invalid = client
        .get(mcp_url.as_str())
        .header(header::AUTHORIZATION, "Bearer wrong-token")
        .call()
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::UNAUTHORIZED);
    assert!(
        invalid.headers()[header::WWW_AUTHENTICATE]
            .to_str()
            .unwrap()
            .contains("invalid_token")
    );

    assert_eq!(
        client
            .get(metadata_url.as_str())
            .header(header::HOST, "untrusted.example")
            .call()
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN,
    );
    assert_eq!(
        client
            .get(mcp_url.as_str())
            .header(header::ORIGIN, "https://untrusted.example")
            .call()
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN,
    );
}

#[tokio::test]
async fn streamable_http_static_token_and_live_stream_shutdown_issue_2720() {
    let (listener, base) = listener().await;
    let app = app(
        &base,
        Auth {
            token: Some(StaticToken::new(LOCAL_TOKEN).unwrap()),
            jwt: None,
        },
    );
    let (shutdown, server) = start(listener, app);
    let (stream, session) = tokio::task::spawn_blocking(move || {
        let client = client();
        let mcp_url = base.join(MCP_PATH).unwrap();
        let metadata_url = base.join(RESOURCE_METADATA_PATH).unwrap();

        assert_discovery_and_access(&client, &mcp_url, &metadata_url);

        let auth = format!("Bearer {LOCAL_TOKEN}");
        let origin = base.as_str().trim_end_matches('/');
        let mut response = client
            .post(mcp_url.as_str())
            .header(header::AUTHORIZATION, &auth)
            .header(header::ORIGIN, origin)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .send(INITIALIZE)
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let session = response.headers()[SESSION_HEADER]
            .to_str()
            .unwrap()
            .to_owned();
        let initial = response.body_mut().read_to_string().unwrap();
        assert!(initial.contains("tcl-lsp"), "{initial}");

        let notification = client
            .post(mcp_url.as_str())
            .header(header::AUTHORIZATION, &auth)
            .header(SESSION_HEADER, &session)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .send(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
            .unwrap();
        assert_eq!(notification.status(), StatusCode::ACCEPTED);

        let mut response = client
            .post(mcp_url.as_str())
            .header(header::AUTHORIZATION, &auth)
            .header(SESSION_HEADER, &session)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .send(r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#)
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let tools = response.body_mut().read_to_string().unwrap();
        assert!(tools.contains("\"analyze\""), "{tools}");

        let stream = client
            .get(mcp_url.as_str())
            .header(header::AUTHORIZATION, &auth)
            .header(SESSION_HEADER, &session)
            .header(header::ACCEPT, "text/event-stream")
            .call()
            .unwrap();
        assert_eq!(stream.status(), StatusCode::OK);
        (stream, session)
    })
    .await
    .unwrap();
    assert!(session.contains('.'));
    stop(shutdown, server).await;
    let body = tokio::task::spawn_blocking(move || stream.into_body().read_to_string())
        .await
        .unwrap();
    assert!(
        body.is_ok(),
        "stream should terminate cleanly with the server"
    );
}

fn fixture(material: &str, id: &str) -> (EncodingKey, String) {
    let stripped = material.lines().collect::<String>();
    let key = EncodingKey::from_rsa_der(&STANDARD.decode(stripped).unwrap());
    let mut jwk =
        serde_json::to_value(Jwk::from_encoding_key(&key, Algorithm::RS256).unwrap()).unwrap();
    jwk["kid"] = json!(id);
    (key, json!({"keys": [jwk]}).to_string())
}

fn jwt(key: &EncodingKey, kid: &str, claims: &Value) -> String {
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some(kid.to_owned());
    encode(&header, claims, key).unwrap()
}

async fn request_jwt(endpoint: Url, token: String) -> (StatusCode, String) {
    tokio::task::spawn_blocking(move || {
        let response = client()
            .post(endpoint.as_str())
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .send(INITIALIZE)
            .unwrap();
        let challenge = response
            .headers()
            .get(header::WWW_AUTHENTICATE)
            .map_or_else(String::new, |value| value.to_str().unwrap().to_owned());
        (response.status(), challenge)
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn streamable_http_jwt_claims_and_jwks_rotation_issue_2720() {
    let (issuer_listener, issuer) = listener().await;
    let (first, first_jwks) = fixture(include_str!("testdata/jwt-first.der.b64"), "first");
    let (second, second_jwks) = fixture(include_str!("testdata/jwt-second.der.b64"), "second");

    let keys = Arc::new(RwLock::new(first_jwks));
    let served_keys = Arc::clone(&keys);
    let upstream = Router::new().route(
        "/jwks",
        get(move || {
            let keys = Arc::clone(&served_keys);
            async move { keys.read().unwrap().clone() }
        }),
    );
    let upstream =
        tokio::spawn(async move { axum::serve(issuer_listener, upstream).await.unwrap() });

    let (listener, base) = listener().await;
    let endpoint = base.join(MCP_PATH).unwrap();
    let verifier = JwtVerifier::new(
        JwtConfig::new(
            issuer.to_string(),
            issuer.join("/jwks").unwrap(),
            endpoint.as_str(),
            vec!["mcp:tools".to_string()],
        )
        .unwrap(),
    )
    .await
    .unwrap();
    let refresh_stop = CancellationToken::new();
    let refresh = verifier.spawn_refresh(refresh_stop.clone(), Duration::from_millis(40));
    let (shutdown, server) = start(
        listener,
        app(
            &base,
            Auth {
                token: None,
                jwt: Some(verifier),
            },
        ),
    );

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let claims = json!({
        "sub": "tool-client",
        "iss": issuer.as_str(),
        "aud": endpoint.as_str(),
        "exp": now + 3600,
        "scope": "mcp:tools another.scope",
    });
    let first_token = jwt(&first, "first", &claims);
    assert_eq!(
        request_jwt(endpoint.clone(), first_token.clone()).await.0,
        StatusCode::OK
    );

    for (name, value) in [
        ("iss", json!("https://wrong.example")),
        ("aud", json!("https://wrong.example/mcp")),
        ("exp", json!(now - 1)),
        ("nbf", json!(now + 300)),
        ("scope", json!("mcp:tools-extra")),
    ] {
        let mut bad = claims.clone();
        bad[name] = value;
        let (status, challenge) = request_jwt(endpoint.clone(), jwt(&first, "first", &bad)).await;
        if name == "scope" {
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert!(challenge.contains("insufficient_scope"));
            assert!(challenge.contains("scope=\"mcp:tools\""));
        } else {
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{name}");
            assert!(challenge.contains("invalid_token"), "{name}");
        }
    }
    let wrong_signature = jwt(&second, "first", &claims);
    assert_eq!(
        request_jwt(endpoint.clone(), wrong_signature).await.0,
        StatusCode::UNAUTHORIZED
    );

    let second_token = jwt(&second, "second", &claims);
    assert_eq!(
        request_jwt(endpoint.clone(), second_token.clone()).await.0,
        StatusCode::UNAUTHORIZED
    );
    *keys.write().unwrap() = second_jwks;
    tokio::time::timeout(Duration::from_secs(4), async {
        while request_jwt(endpoint.clone(), second_token.clone()).await.0 != StatusCode::OK {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(
        request_jwt(endpoint, first_token).await.0,
        StatusCode::UNAUTHORIZED
    );

    refresh_stop.cancel();
    refresh.await.unwrap();
    stop(shutdown, server).await;
    upstream.abort();
}

#[test]
fn streamable_http_validates_startup_and_custom_allowlists() {
    assert!(
        Options::try_parse_from(["tcl-mcp"])
            .unwrap()
            .validate()
            .unwrap()
            .is_none()
    );
    let base = ["tcl-mcp", "--http-listen", "127.0.0.1:9000"];
    assert!(Options::try_parse_from(base).unwrap().validate().is_err());
    assert!(
        Options::try_parse_from(["tcl-mcp", "--http-issuer", "https://issuer.example"]).is_err()
    );
    assert!(Options::try_parse_from(["tcl-mcp", "--http-listen", "localhost:9000"]).is_err());
    assert!(
        Options::try_parse_from(["tcl-mcp", "--http-listen", "0.0.0.0:9000"])
            .unwrap()
            .validate()
            .is_err()
    );
    let config = Options::try_parse_from([
        "tcl-mcp",
        "--http-listen",
        "0.0.0.0:9000",
        "--http-resource-url",
        "https://service.example/mcp",
        "--http-allowed-host",
        "service.example",
        "--http-issuer",
        "https://issuer.example",
        "--http-jwks-url",
        "https://issuer.example/jwks",
    ])
    .unwrap()
    .validate()
    .unwrap()
    .unwrap();
    assert_eq!(config.resource.as_str(), "https://service.example/mcp");
    assert_eq!(config.jwt.unwrap().issuer, "https://issuer.example");

    let access = Access::new(
        vec!["service.example:8443".to_owned()],
        &["https://client.example".to_owned()],
    )
    .unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(
        header::HOST,
        HeaderValue::from_static("service.example:8443"),
    );
    headers.insert(
        header::ORIGIN,
        HeaderValue::from_static("https://client.example:443"),
    );
    assert!(access.is_allowed(&MCP_PATH.parse().unwrap(), &headers));
    headers.append(
        header::ORIGIN,
        HeaderValue::from_static("https://other.example"),
    );
    assert!(!access.is_allowed(&MCP_PATH.parse().unwrap(), &headers));
}

#[test]
fn streamable_http_session_ids_are_bound_to_the_authenticated_principal() {
    let key = hmac::Key::new(hmac::HMAC_SHA256, &[0x12; 32]);
    let subject = Principal::Jwt("first-client".to_owned());
    let session = "legacy-session";
    let tag = hmac::sign(&key, &session_data(&subject, session));
    let signed = format!("{session}.{}", URL_SAFE_NO_PAD.encode(tag.as_ref()));
    assert_eq!(verify_session(&key, &subject, &signed).unwrap(), session);
    assert!(verify_session(&key, &Principal::Jwt("other-client".to_owned()), &signed).is_none());
    assert!(verify_session(&key, &Principal::Static, &signed).is_none());
    assert!(verify_session(&key, &subject, session).is_none());
}
