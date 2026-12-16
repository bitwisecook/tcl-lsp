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

//! `Destination` value type — F5 `[folder/]address[%route-domain][:port]`
//! triples.
//!
//! The parser is hand-written, not regex-driven: it splits the input on
//! the structural anchors (`/`, `[`, `]`, `%`, the last `.` or `:` for the
//! port separator) and delegates each piece to its dedicated value type's
//! parser. Every documented spelling is handled.

use super::address::{Address, IPAddress, parse_address};
use super::error::ValueError;
use super::folder::Folder;
use super::partition::Partition;
use super::port::{Port, py_repr};
use super::route_domain::RouteDomain;
use std::fmt;

/// An F5 destination triple: optional folder, address, optional
/// route-domain, port.
///
/// Every field except `address` and `port` is optional; the canonical
/// form drops them when absent. When present they serialise as
/// `<folder>/<address>%<rd>:<port>` (with the appropriate IPv6 bracketing
/// / dot-port separator).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    /// The host address (IP or FQDN).
    pub address: Address,
    /// The destination port.
    pub port: Port,
    /// Optional folder prefix.
    pub folder: Option<Folder>,
    /// Optional route-domain.
    pub route_domain: Option<RouteDomain>,
    /// Whether the input wrapped an IPv6 address in `[...]`.
    pub ipv6_brackets: bool,
    /// `"."` vs `":"` separator for IPv6 destinations.
    pub port_separator: String,
}

impl Destination {
    /// The partition portion of the folder, if any.
    #[must_use]
    pub fn partition(&self) -> Option<&Partition> {
        self.folder.as_ref().map(|f| &f.partition)
    }

    /// Parse `text` as an F5 destination.
    ///
    /// # Errors
    /// Returns [`ValueError`] for unparseable input.
    pub fn parse(text: &str) -> Result<Self, ValueError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ValueError("Destination: empty input".to_owned()));
        }

        let (folder, rest) = split_folder_prefix(text)?;

        // IPv6 in brackets: ``[ADDR]`` followed by ``:port`` or ``.port``.
        if let Some(after_open) = rest.strip_prefix('[') {
            return Self::parse_bracketed_ipv6(text, after_open, folder);
        }

        // No brackets — split address from port.
        let (addr_part, route_domain) = split_route_domain(rest)?;
        if count_char(&addr_part, ':') >= 2 {
            // IPv6 without brackets: port separator is the last ``.``.
            return Self::parse_unbracketed_ipv6(&addr_part, folder, route_domain);
        }

        // IPv4 / FQDN — port separator is the LAST ``:``.
        Self::parse_ipv4_or_fqdn(&addr_part, folder, route_domain)
    }

    /// Parse the bracketed IPv6 spelling ``[ADDR]`` optionally followed by a
    /// ``:port`` / ``.port`` suffix. `after_open` is the text after the `[`.
    fn parse_bracketed_ipv6(
        text: &str,
        after_open: &str,
        folder: Option<Folder>,
    ) -> Result<Self, ValueError> {
        let close = after_open.find(']').ok_or_else(|| {
            ValueError(format!("Destination: unmatched '[' in {}", py_repr(text)))
        })?;
        let addr_text = &after_open[..close];
        let port_part = &after_open[close + 1..];
        let (addr_clean, route_domain) = split_route_domain(addr_text)?;
        let ip = IPAddress::try_parse(&addr_clean)
            .filter(IPAddress::is_ipv6)
            .ok_or_else(|| {
                ValueError(format!(
                    "Destination: bracketed value isn't a valid IP ({})",
                    py_repr(addr_text)
                ))
            })?;
        if port_part.is_empty() {
            return Ok(Self {
                address: Address::Ip(ip),
                port: Port::new(0, ""),
                folder,
                route_domain,
                ipv6_brackets: true,
                port_separator: ":".to_owned(),
            });
        }
        let first = port_part.chars().next().unwrap();
        if first != ':' && first != '.' {
            return Err(ValueError(format!(
                "Destination: missing port separator after ']' in {}",
                py_repr(text)
            )));
        }
        let port_separator = first.to_string();
        let port = Port::parse(&port_part[first.len_utf8()..])?;
        Ok(Self {
            address: Address::Ip(ip),
            port,
            folder,
            route_domain,
            ipv6_brackets: true,
            port_separator,
        })
    }

    /// Parse an unbracketed IPv6 destination, where the port separator (if any)
    /// is the last ``.``.
    fn parse_unbracketed_ipv6(
        addr_part: &str,
        folder: Option<Folder>,
        route_domain: Option<RouteDomain>,
    ) -> Result<Self, ValueError> {
        let (ip, port) = if let Some(ip) = IPAddress::try_parse(addr_part) {
            (ip, Port::new(0, ""))
        } else {
            let invalid = || {
                ValueError(format!(
                    "Destination: invalid IPv6 ({})",
                    py_repr(addr_part)
                ))
            };
            let (address, port) = addr_part.rsplit_once('.').ok_or_else(invalid)?;
            (
                IPAddress::try_parse(address).ok_or_else(invalid)?,
                Port::parse(port)?,
            )
        };
        Ok(Self {
            address: Address::Ip(ip),
            port,
            folder,
            route_domain,
            ipv6_brackets: false,
            port_separator: ".".to_owned(),
        })
    }

    /// Parse an IPv4 / FQDN destination, where the port separator (if any) is
    /// the last ``:``.
    fn parse_ipv4_or_fqdn(
        addr_part: &str,
        folder: Option<Folder>,
        route_domain: Option<RouteDomain>,
    ) -> Result<Self, ValueError> {
        match addr_part.rfind(':') {
            None => {
                let address_value = parse_address(addr_part)?;
                Ok(Self {
                    address: address_value,
                    port: Port::new(0, ""),
                    folder,
                    route_domain,
                    ipv6_brackets: false,
                    port_separator: ":".to_owned(),
                })
            }
            Some(sep) => {
                let addr_text = &addr_part[..sep];
                let port_text = &addr_part[sep + 1..];
                let address_value = parse_address(addr_text)?;
                Ok(Self {
                    address: address_value,
                    port: Port::parse(port_text)?,
                    folder,
                    route_domain,
                    ipv6_brackets: false,
                    port_separator: ":".to_owned(),
                })
            }
        }
    }

    /// Like [`Destination::parse`] but returns `None` instead of erroring.
    #[must_use]
    pub fn try_parse(text: &str) -> Option<Self> {
        Self::parse(text).ok()
    }
}

impl fmt::Display for Destination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut addr_text = self.address.to_string();
        let is_ipv6 = matches!(&self.address, Address::Ip(ip) if ip.is_ipv6());
        if is_ipv6 && self.ipv6_brackets {
            addr_text = format!("[{addr_text}]");
        }
        if let Some(rd) = &self.route_domain
            && !rd.is_default()
        {
            if self.ipv6_brackets {
                // Insert ``%rd`` before the closing bracket.
                let trimmed = &addr_text[..addr_text.len() - 1];
                addr_text = format!("{trimmed}{rd}]");
            } else {
                addr_text = format!("{addr_text}{rd}");
            }
        }
        let mut out = addr_text;
        if !(self.port.is_any() && self.port.spelling.is_empty()) {
            out = format!("{out}{}{}", self.port_separator, self.port);
        }
        if let Some(folder) = &self.folder {
            out = format!("{folder}/{out}");
        }
        f.write_str(&out)
    }
}

/// A managed host endpoint with explicit route-domain and port presence.
#[derive(Clone, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Endpoint {
    /// IP or DNS host.
    pub address: Address,
    /// Explicit object folder, including its partition.
    pub folder: Option<Folder>,
    /// Explicit route-domain suffix, including zero.
    pub route_domain: Option<RouteDomain>,
    /// An explicit zero is the BIG-IP wildcard, while None means omitted.
    pub port: Option<u16>,
}

impl Endpoint {
    /// Parse a BIG-IP host endpoint, preserving explicit zero values.
    ///
    /// # Errors
    /// Rejects malformed host, folder, route-domain or port syntax.
    pub fn parse(text: &str) -> Result<Self, ValueError> {
        if let Some((folder, _)) = text
            .trim()
            .strip_prefix('/')
            .and_then(|path| path.rsplit_once('/'))
            && folder
                .split('/')
                .any(|segment| matches!(segment, "" | "." | ".."))
        {
            return Err(ValueError(
                "Endpoint: invalid partition or folder path".into(),
            ));
        }
        let value = Destination::parse(text)?;
        let port = (!value.port.spelling.is_empty()).then_some(value.port.port);
        Ok(Self {
            address: value.address,
            folder: value.folder,
            route_domain: value.route_domain,
            port,
        })
    }
}

impl TryFrom<String> for Endpoint {
    type Error = ValueError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Endpoint> for String {
    fn from(value: Endpoint) -> Self {
        value.to_string()
    }
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(folder) = &self.folder {
            write!(f, "{folder}/")?;
        }
        let brackets =
            self.port.is_some() && matches!(&self.address, Address::Ip(ip) if ip.is_ipv6());
        if brackets {
            f.write_str("[")?;
        }
        write!(f, "{}", self.address)?;
        if let Some(domain) = &self.route_domain {
            write!(f, "{domain}")?;
        }
        if brackets {
            f.write_str("]")?;
        }
        if let Some(port) = self.port {
            write!(f, ":{port}")?;
        }
        Ok(())
    }
}

fn split_folder_prefix(text: &str) -> Result<(Option<Folder>, &str), ValueError> {
    if !text.starts_with('/') {
        return Ok((None, text));
    }
    let Some((folder, host)) = text.rsplit_once('/') else {
        return Err(ValueError("Destination: missing host".into()));
    };
    let folder = Folder::parse(folder)?;
    Ok((Some(folder), host))
}

fn split_route_domain(text: &str) -> Result<(String, Option<RouteDomain>), ValueError> {
    let Some((addr, tail)) = text.split_once('%') else {
        return Ok((text.to_owned(), None));
    };
    let split = tail.bytes().take_while(u8::is_ascii_digit).count();
    let (digits, remainder) = tail.split_at(split);
    let domain = RouteDomain::parse(digits)?;
    let separator = if addr.contains(':') { '.' } else { ':' };
    if parse_address(addr).is_err() || !(remainder.is_empty() || remainder.starts_with(separator)) {
        return Err(ValueError(format!(
            "Destination: invalid route-domain placement ({})",
            py_repr(text)
        )));
    }
    Ok((format!("{addr}{remainder}"), Some(domain)))
}

fn count_char(s: &str, c: char) -> usize {
    s.chars().filter(|&ch| ch == c).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_endpoint_round_trips_explicit_defaults_and_folder() {
        for (input, canonical, route_domain, port) in [
            ("192.0.2.1", "192.0.2.1", None, None),
            ("192.0.2.1%0:any", "192.0.2.1%0:0", Some(0), Some(0)),
            (
                "/Tenant/2026/App/192.0.2.1%7:443",
                "/Tenant/2026/App/192.0.2.1%7:443",
                Some(7),
                Some(443),
            ),
            ("2001:db8::1%0", "2001:db8::1%0", Some(0), None),
            (
                "2001:db8::1%7.8443",
                "[2001:db8::1%7]:8443",
                Some(7),
                Some(8443),
            ),
            (
                "[::ffff:192.0.2.1]:0",
                "[::ffff:192.0.2.1]:0",
                None,
                Some(0),
            ),
            ("::ffff:192.0.2.1", "::ffff:192.0.2.1", None, None),
        ] {
            let endpoint = Endpoint::parse(input).unwrap();
            assert_eq!(endpoint.route_domain.as_ref().map(|rd| rd.id), route_domain);
            assert_eq!(endpoint.port, port);
            assert_eq!(endpoint.to_string(), canonical);
            let encoded = serde_json::to_value(&endpoint).unwrap();
            assert_eq!(encoded, canonical);
            assert_eq!(
                serde_json::from_value::<Endpoint>(encoded).unwrap(),
                endpoint
            );
        }
    }

    #[test]
    fn managed_endpoint_refuses_bad_scope_and_ambiguous_ports() {
        for input in [
            "/Common/../192.0.2.1",
            "/Common//192.0.2.1",
            "192.0.2.1%4294967296",
            "192.0%3.2.1",
            "2001:db8::1%3:80",
            "[2001:db8::1]:65536",
            "[192.0.2.1%2]:80",
            "192.0.2.1:",
        ] {
            assert!(Endpoint::parse(input).is_err(), "{input}");
        }
    }

    fn roundtrip(s: &str) -> String {
        Destination::parse(s).unwrap().to_string()
    }

    #[test]
    fn ipv4_with_port() {
        assert_eq!(roundtrip("10.0.0.1:80"), "10.0.0.1:80");
    }

    #[test]
    fn bare_ipv6_dot_port() {
        assert_eq!(roundtrip("2001:db8::1.80"), "2001:db8::1.80");
    }

    #[test]
    fn bracketed_ipv6_dot_port() {
        assert_eq!(roundtrip("[2001:db8::1].80"), "[2001:db8::1].80");
    }

    #[test]
    fn bracketed_ipv6_colon_port() {
        assert_eq!(roundtrip("[2001:db8::1]:80"), "[2001:db8::1]:80");
    }

    #[test]
    fn partition_prefixed() {
        assert_eq!(roundtrip("/Common/10.0.0.1:80"), "/Common/10.0.0.1:80");
    }

    #[test]
    fn partition_bracketed_ipv6() {
        assert_eq!(
            roundtrip("/Common/[2001:db8::1].80"),
            "/Common/[2001:db8::1].80"
        );
    }

    #[test]
    fn folder_nested() {
        assert_eq!(
            roundtrip("/Common/Application_X/10.0.0.1:80"),
            "/Common/Application_X/10.0.0.1:80"
        );
    }

    #[test]
    fn ipv4_route_domain() {
        let d = Destination::parse("10.0.0.1%5:80").unwrap();
        assert_eq!(d.route_domain.as_ref().unwrap().id, 5);
        assert_eq!(d.to_string(), "10.0.0.1%5:80");
    }

    #[test]
    fn ipv6_route_domain() {
        assert_eq!(roundtrip("2001:db8::1%5.80"), "2001:db8::1%5.80");
    }

    #[test]
    fn wildcards() {
        assert_eq!(roundtrip("0.0.0.0:any"), "0.0.0.0:any");
        assert_eq!(roundtrip("::.0"), "::.0");
        // ``*.*`` is an aspirational spelling that is documented but not
        // accepted here: the real parser treats it as an FQDN with an
        // invalid label and rejects it.
        assert!(Destination::try_parse("*.*").is_none());
    }

    #[test]
    fn fqdn_members() {
        assert_eq!(roundtrip("host.example.com:443"), "host.example.com:443");
        assert_eq!(
            roundtrip("/Common/host.example.com:443"),
            "/Common/host.example.com:443"
        );
        assert_eq!(
            roundtrip("/Common/iApps/Tenant.app/host.example.com:443"),
            "/Common/iApps/Tenant.app/host.example.com:443"
        );
    }

    #[test]
    fn errors() {
        assert_eq!(
            Destination::parse("").unwrap_err().0,
            "Destination: empty input"
        );
        assert!(Destination::try_parse("[2001:db8::1").is_none());
    }

    /// Differential fixtures: each `(input, expected)` pair is
    /// `str(Destination.parse(input))`. `None`
    /// expectations are inputs that are rejected.
    #[test]
    fn round_trips() {
        let cases: &[(&str, Option<&str>)] = &[
            ("/Common/[2001:db8::1].80", Some("/Common/[2001:db8::1].80")),
            ("10.0.0.1:80", Some("10.0.0.1:80")),
            ("2001:db8::1.80", Some("2001:db8::1.80")),
            ("[2001:db8::1]:80", Some("[2001:db8::1]:80")),
            ("/Common/10.0.0.1:80", Some("/Common/10.0.0.1:80")),
            (
                "/Common/Application_X/10.0.0.1:80",
                Some("/Common/Application_X/10.0.0.1:80"),
            ),
            ("10.0.0.1%5:80", Some("10.0.0.1%5:80")),
            ("2001:db8::1%5.80", Some("2001:db8::1%5.80")),
            ("0.0.0.0:any", Some("0.0.0.0:any")),
            ("::.0", Some("::.0")),
            ("host.example.com:443", Some("host.example.com:443")),
            (
                "/Common/iApps/Tenant.app/host.example.com:443",
                Some("/Common/iApps/Tenant.app/host.example.com:443"),
            ),
            ("[2001:db8::1%7].443", Some("[2001:db8::1%7].443")),
            ("/Common/[::1]:0", Some("/Common/[::1]:0")),
            ("10.0.0.1", Some("10.0.0.1")),
            ("2001:db8::1", Some("2001:db8::1")),
            ("[2001:db8::]", Some("[2001:db8::]")),
            ("::", Some("::")),
            ("/Common/1.2.3.4", Some("/Common/1.2.3.4")),
            (
                "/Common/Application_X/Sub_Y/10.0.0.1:443",
                Some("/Common/Application_X/Sub_Y/10.0.0.1:443"),
            ),
            ("/Common/0.0.0.0:any", Some("/Common/0.0.0.0:any")),
            (
                "/Common/[2001:db8::1%9]:443",
                Some("/Common/[2001:db8::1%9]:443"),
            ),
            // Route-domain 0 is the default and is dropped on render.
            ("10.0.0.1%0:80", Some("10.0.0.1:80")),
            ("10.0.0.1:0", Some("10.0.0.1:0")),
            ("[::]:0", Some("[::]:0")),
            (
                "/Partition_2/host.example.com",
                Some("/Partition_2/host.example.com"),
            ),
            ("/Common/2001:db8::5.443", Some("/Common/2001:db8::5.443")),
            ("255.255.255.255:65535", Some("255.255.255.255:65535")),
            // ``/Common/just_a_folder`` — the trailing segment is treated as
            // an FQDN host and rejected (no dot).
            ("/Common/just_a_folder", None),
            // Non-numeric route-domain inside brackets — rejected.
            ("/Common/[fe80::1]%3.80", None),
        ];
        for (input, expected) in cases {
            match (Destination::try_parse(input), expected) {
                (Some(d), Some(exp)) => assert_eq!(&d.to_string(), exp, "input {input:?}"),
                (None, None) => {}
                (got, exp) => panic!("mismatch for {input:?}: got {got:?}, expected {exp:?}"),
            }
        }
    }
}
