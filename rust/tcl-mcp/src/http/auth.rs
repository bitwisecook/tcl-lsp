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

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use jsonwebtoken::{
    Algorithm, DecodingKey, Validation, decode, decode_header,
    jwk::{Jwk, KeyOperations},
};
use serde::Deserialize;
use serde_json::Value;
use subtle::ConstantTimeEq;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::config::{endpoint_url, loopback_host};

const MAX_TOKEN_BYTES: usize = 16 * 1024;
const MAX_JWKS_BYTES: usize = 256 * 1024;
pub(super) const JWKS_REFRESH: Duration = Duration::from_secs(30);

pub(super) struct StaticToken(ring::digest::Digest);

impl StaticToken {
    pub(super) fn load(
        file: Option<&Path>,
        env: Option<&str>,
    ) -> Result<Option<Self>, &'static str> {
        let value = match (file, env) {
            (Some(path), None) => {
                let mut value = String::new();
                std::fs::File::open(path)
                    .and_then(|file| {
                        file.take((MAX_TOKEN_BYTES + 3) as u64)
                            .read_to_string(&mut value)
                    })
                    .map_err(|_| "could not read --http-token-file")?;
                value
                    .strip_suffix("\r\n")
                    .or_else(|| value.strip_suffix('\n'))
                    .unwrap_or(&value)
                    .to_owned()
            }
            (None, Some(name)) => {
                if name.is_empty() || name.contains(['=', '\0']) {
                    return Err("invalid --http-token-env variable name");
                }
                std::env::var(name).map_err(|_| "could not read --http-token-env")?
            }
            (None, None) => return Ok(None),
            _ => return Err("configure only one static token source"),
        };
        Self::new(&value).map(Some)
    }

    pub(super) fn new(value: &str) -> Result<Self, &'static str> {
        if !valid_bearer(value) {
            return Err("static token must contain a nonempty bearer credential");
        }
        Ok(Self(ring::digest::digest(
            &ring::digest::SHA256,
            value.as_bytes(),
        )))
    }

    fn matches(&self, bearer: &str) -> bool {
        let actual = ring::digest::digest(&ring::digest::SHA256, bearer.as_bytes());
        bool::from(self.0.as_ref().ct_eq(actual.as_ref()))
    }
}

pub(super) fn valid_bearer(token: &str) -> bool {
    let data = token.trim_end_matches('=');
    !data.is_empty()
        && token.len() <= MAX_TOKEN_BYTES
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~+/".contains(&b))
}

pub(super) struct JwtConfig {
    pub issuer: String,
    jwks_url: Url,
    validation: Validation,
    pub scopes: Vec<String>,
}

impl JwtConfig {
    pub(super) fn new(
        issuer: String,
        jwks_url: Url,
        audience: &str,
        scopes: Vec<String>,
    ) -> Result<Self, &'static str> {
        endpoint_url(&issuer, "invalid --http-issuer URL")?;
        if audience.is_empty()
            || audience
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err("invalid --http-audience");
        }
        if scopes.iter().any(|scope| {
            scope.is_empty()
                || !scope
                    .bytes()
                    .all(|b| matches!(b, b'!' | b'#'..=b'[' | b']'..=b'~'))
        }) {
            return Err("--http-scope requires a valid OAuth scope token");
        }
        let mut validation = Validation::new(Algorithm::RS256);
        validation.set_issuer(&[&issuer]);
        validation.set_audience(&[audience]);
        validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
        validation.validate_nbf = true;
        validation.leeway = 0;
        Ok(Self {
            issuer,
            jwks_url,
            validation,
            scopes,
        })
    }
}

pub(super) struct Auth {
    pub token: Option<StaticToken>,
    pub jwt: Option<JwtVerifier>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Principal {
    Static,
    Jwt(String),
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rejection {
    Invalid,
    Scope,
}

impl Auth {
    pub(super) fn authenticate(&self, token: &str) -> Result<Principal, Rejection> {
        if self
            .token
            .as_ref()
            .is_some_and(|configured| configured.matches(token))
        {
            return Ok(Principal::Static);
        }
        self.jwt
            .as_ref()
            .ok_or(Rejection::Invalid)?
            .authenticate(token)
    }
}

pub(super) struct JwtVerifier {
    pub config: JwtConfig,
    keys: Arc<RwLock<KeySet>>,
}

type KeySet = HashMap<String, DecodingKey>;

#[derive(Deserialize)]
struct Claims {
    sub: String,
    #[serde(default)]
    scope: String,
}

impl JwtVerifier {
    pub(super) async fn new(config: JwtConfig) -> Result<Self, &'static str> {
        let keys = refresh(config.jwks_url.clone())
            .await
            .ok_or("could not load a usable issuer JWKS")?;
        Ok(Self {
            config,
            keys: Arc::new(RwLock::new(keys)),
        })
    }

    pub(super) fn spawn_refresh(
        &self,
        shutdown: CancellationToken,
        interval: Duration,
    ) -> tokio::task::JoinHandle<()> {
        let url = self.config.jwks_url.clone();
        let keys = Arc::clone(&self.keys);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    () = shutdown.cancelled() => return,
                    () = tokio::time::sleep(interval) => {}
                }
                let next = tokio::select! {
                    () = shutdown.cancelled() => return,
                    next = refresh(url.clone()) => next,
                };
                // A failed refresh cannot prolong trust in potentially revoked keys.
                *keys.write().expect("JWKS lock") = next.unwrap_or_default();
            }
        })
    }

    fn authenticate(&self, token: &str) -> Result<Principal, Rejection> {
        let header = decode_header(token).map_err(|_| Rejection::Invalid)?;
        if header.alg != Algorithm::RS256 {
            return Err(Rejection::Invalid);
        }
        let kid = header.kid.ok_or(Rejection::Invalid)?;
        let key = self
            .keys
            .read()
            .expect("JWKS lock")
            .get(&kid)
            .cloned()
            .ok_or(Rejection::Invalid)?;
        let claims = decode::<Claims>(token, &key, &self.config.validation)
            .map_err(|_| Rejection::Invalid)?
            .claims;
        if claims.sub.is_empty() {
            return Err(Rejection::Invalid);
        }
        if self
            .config
            .scopes
            .iter()
            .any(|required| !claims.scope.split(' ').any(|scope| scope == required))
        {
            return Err(Rejection::Scope);
        }
        Ok(Principal::Jwt(claims.sub))
    }
}

async fn refresh(url: Url) -> Option<KeySet> {
    tokio::task::spawn_blocking(move || fetch_keys(&url))
        .await
        .ok()
        .flatten()
}

fn fetch_keys(url: &Url) -> Option<KeySet> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(5)))
        .max_redirects(0);
    if url.host_str().is_some_and(loopback_host) {
        config = config.proxy(None);
    }
    let agent: ureq::Agent = config.build().into();
    let response = agent.get(url.as_str()).call().ok()?;
    if !response.status().is_success() {
        return None;
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take((MAX_JWKS_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_JWKS_BYTES {
        return None;
    }
    parse_keys(&bytes)
}

fn parse_keys(bytes: &[u8]) -> Option<KeySet> {
    let jwks: Value = serde_json::from_slice(bytes).ok()?;
    let mut keys = KeySet::new();
    for key in jwks.get("keys")?.as_array()? {
        if key.get("kty").and_then(Value::as_str) != Some("RSA")
            || key
                .get("alg")
                .is_some_and(|value| value.as_str() != Some("RS256"))
            || key
                .get("use")
                .is_some_and(|value| value.as_str() != Some("sig"))
            || key.get("key_ops").is_some_and(|value| {
                !value.as_array().is_some_and(|ops| {
                    ops.iter().any(|op| {
                        matches!(KeyOperations::deserialize(op), Ok(KeyOperations::Verify))
                    })
                })
            })
        {
            continue;
        }
        let Some(kid) = key
            .get("kid")
            .and_then(Value::as_str)
            .filter(|kid| !kid.is_empty())
        else {
            continue;
        };
        let jwk: Jwk = serde_json::from_value(key.clone()).ok()?;
        if keys
            .insert(kid.to_owned(), DecodingKey::from_jwk(&jwk).ok()?)
            .is_some()
        {
            return None;
        }
    }
    (!keys.is_empty()).then_some(keys)
}
