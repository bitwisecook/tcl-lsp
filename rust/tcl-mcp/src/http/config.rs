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

use std::net::SocketAddr;
use std::path::PathBuf;

use axum::http::{
    HeaderMap, Uri, header,
    uri::{Authority, Scheme},
};
use clap::Parser;
use url::Url;

use super::auth::{JwtConfig, StaticToken};

const LOOPBACK_HOSTS: &[&str] = &["localhost", "127.0.0.1", "[::1]"];

#[derive(Parser)]
#[command(about = "Serve Tcl analysis tools over MCP")]
pub(crate) struct Options {
    /// Print the notices and licence terms of the third-party code in this program.
    #[arg(long, visible_alias = "licenses", exclusive = true)]
    pub(crate) licences: bool,

    /// Listen for authenticated HTTP requests on this IP and port.
    #[arg(id = "http_listen", long = "http-listen")]
    listen: Option<SocketAddr>,

    /// Public URL of /mcp. Required for non-loopback listeners.
    #[arg(
        id = "http_resource_url",
        long = "http-resource-url",
        requires = "http_listen"
    )]
    resource_url: Option<String>,

    /// Allowed HTTP Host (name or name:port). Repeat to allow multiple hosts.
    #[arg(
        id = "http_allowed_host",
        long = "http-allowed-host",
        requires = "http_listen"
    )]
    allowed_host: Vec<String>,

    /// Allowed browser Origin (`scheme://host[:port]`). Repeat to allow multiple origins.
    #[arg(
        id = "http_allowed_origin",
        long = "http-allowed-origin",
        requires = "http_listen"
    )]
    allowed_origin: Vec<String>,

    /// File containing a static bearer token (one line).
    #[arg(
        id = "http_token_file",
        long = "http-token-file",
        requires = "http_listen",
        conflicts_with = "http_token_env"
    )]
    token_file: Option<PathBuf>,

    /// Name of the environment variable containing the static bearer token.
    #[arg(
        id = "http_token_env",
        long = "http-token-env",
        requires = "http_listen"
    )]
    token_env: Option<String>,

    /// OAuth issuer URL. Enables JWT verification with --http-jwks-url.
    #[arg(id = "http_issuer", long = "http-issuer", requires_all = ["http_listen", "http_jwks_url"])]
    issuer: Option<String>,

    /// URL of the issuer's JSON Web Key Set.
    #[arg(id = "http_jwks_url", long = "http-jwks-url", requires = "http_issuer")]
    jwks_url: Option<String>,

    /// Expected JWT audience (defaults to the public resource URL).
    #[arg(id = "http_audience", long = "http-audience", requires = "http_issuer")]
    audience: Option<String>,

    /// Scope required in every JWT. Repeat to require multiple scopes.
    #[arg(id = "http_scope", long = "http-scope", requires = "http_issuer")]
    scope: Vec<String>,
}

pub(crate) struct HttpConfig {
    pub(super) listen: SocketAddr,
    pub(super) resource: Url,
    pub(super) access: Access,
    pub(super) token: Option<StaticToken>,
    pub(super) jwt: Option<JwtConfig>,
}

pub(super) struct Access {
    hosts: Vec<Authority>,
    origins: Option<Vec<url::Origin>>,
}

impl Options {
    pub(crate) fn validate(self) -> Result<Option<HttpConfig>, &'static str> {
        let Some(listen) = self.listen else {
            return Ok(None);
        };
        if listen.port() == 0 {
            return Err("--http-listen must specify a nonzero port");
        }
        let resource = match self.resource_url {
            Some(value) => endpoint_url(&value, "--http-resource-url")?,
            None if listen.ip().is_loopback() => {
                endpoint_url(&format!("http://{listen}/mcp"), "--http-resource-url")?
            }
            None => return Err("non-loopback HTTP listeners require --http-resource-url"),
        };
        if resource.path() != "/mcp" {
            return Err("--http-resource-url must end in /mcp");
        }
        if !listen.ip().is_loopback() && resource.scheme() != Scheme::HTTPS.as_str() {
            return Err("non-loopback HTTP listeners require an HTTPS resource URL");
        }
        let access = Access::new(self.allowed_host, &self.allowed_origin)?;
        let resource_authority = resource[url::Position::BeforeHost..url::Position::AfterPort]
            .parse()
            .map_err(|_| "invalid --http-resource-url authority")?;
        if !access.host_allowed(&resource_authority) {
            return Err("the public resource authority must be on the Host allowlist");
        }
        let token = StaticToken::load(self.token_file.as_deref(), self.token_env.as_deref())?;
        let jwt = match (self.issuer, self.jwks_url) {
            (Some(issuer), Some(jwks)) => Some(JwtConfig::new(
                issuer,
                endpoint_url(&jwks, "--http-jwks-url")?,
                self.audience.as_deref().unwrap_or(resource.as_str()),
                self.scope,
            )?),
            (None, None) => None,
            _ => return Err("JWT authentication requires both --http-issuer and --http-jwks-url"),
        };
        if token.is_none() && jwt.is_none() {
            return Err("HTTP requires JWT authentication or a static token source");
        }
        Ok(Some(HttpConfig {
            listen,
            resource,
            access,
            token,
            jwt,
        }))
    }
}

pub(super) fn endpoint_url(raw: &str, option: &'static str) -> Result<Url, &'static str> {
    let url = Url::parse(raw).map_err(|_| option)?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.host_str().is_none()
    {
        return Err(option);
    }
    if url.scheme() == Scheme::HTTPS.as_str()
        || (url.scheme() == Scheme::HTTP.as_str() && loopback_host(url.host_str().unwrap_or("")))
    {
        return Ok(url);
    }
    Err(option)
}

pub(super) fn loopback_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

impl Access {
    pub(super) fn new(hosts: Vec<String>, origins: &[String]) -> Result<Self, &'static str> {
        let hosts = if hosts.is_empty() {
            LOOPBACK_HOSTS.iter().map(ToString::to_string).collect()
        } else {
            hosts
        };
        let hosts = hosts
            .iter()
            .map(|host| authority(host).ok_or("invalid --http-allowed-host"))
            .collect::<Result<Vec<_>, _>>()?;
        let origins = if origins.is_empty() {
            None
        } else {
            Some(
                origins
                    .iter()
                    .map(|origin| parse_origin(origin).ok_or("invalid --http-allowed-origin"))
                    .collect::<Result<Vec<_>, _>>()?,
            )
        };
        Ok(Self { hosts, origins })
    }

    pub(super) fn host_allowed(&self, requested: &Authority) -> bool {
        self.hosts.iter().any(|allowed| {
            allowed.host().eq_ignore_ascii_case(requested.host())
                && (allowed.port().is_none() || allowed.port_u16() == requested.port_u16())
        })
    }

    pub(super) fn is_allowed(&self, uri: &Uri, headers: &HeaderMap) -> bool {
        let mut hosts = headers.get_all(header::HOST).iter();
        let host = match hosts.next() {
            Some(value) => value.to_str().ok().and_then(authority),
            None => uri.authority().and_then(|value| authority(value.as_str())),
        };
        if hosts.next().is_some()
            || !host.as_ref().is_some_and(|host| {
                self.host_allowed(host) && uri.authority().is_none_or(|other| host == other)
            })
        {
            return false;
        }
        let mut origins = headers.get_all(header::ORIGIN).iter();
        let Some(origin) = origins.next() else {
            return true;
        };
        if origins.next().is_some() {
            return false;
        }
        origin.to_str().ok().and_then(parse_origin).is_some_and(|origin| {
            self.origins.as_ref().map_or_else(
                || matches!(&origin, url::Origin::Tuple(_, host, _) if loopback_host(&host.to_string())),
                |allowed| allowed.contains(&origin),
            )
        })
    }
}

fn authority(raw: &str) -> Option<Authority> {
    let value = raw.parse::<Authority>().ok()?;
    let host = value.host();
    // URI authority permits userinfo, which must never participate in Host matching.
    if host.is_empty()
        || raw.contains(['@', '*', '%'])
        || (raw.len() != host.len() && value.port_u16().is_none())
    {
        return None;
    }
    Some(value)
}

fn parse_origin(value: &str) -> Option<url::Origin> {
    let (scheme, host) = value.split_once("://")?;
    if ![Scheme::HTTP.as_str(), Scheme::HTTPS.as_str()].contains(&scheme)
        || host.contains(['/', '\\', '?', '#'])
    {
        return None;
    }
    authority(host)?;
    Some(Url::parse(value).ok()?.origin())
}
