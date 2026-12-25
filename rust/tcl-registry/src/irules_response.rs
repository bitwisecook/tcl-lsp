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

//! Local response forms observed in the BIG-IP 21.1 HTTP request trace.

use crate::side_effects::SideEffectTarget;
use crate::{CommandSpec, Traits};

/// A command form whose response-state behaviour was observed on the appliance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestResponseEffect {
    /// Successful local response commits the current transaction.
    Commit,
    /// Read the current transaction's commitment flag.
    Observe,
    /// Read the request path. This fails after a local response.
    ReadPath,
    /// Read the request URI or a single header. This fails after a local response.
    ReadRequest,
}

/// Classify the command forms covered by the BIG-IP 21.1 S1 trace.
///
/// Argument positions are already resolved and only statically known words
/// are supplied. A conditional or dynamic argument does not prove a form.
#[must_use]
pub fn request_response_effect(
    spec: &CommandSpec,
    args: &[Option<&str>],
) -> Option<RequestResponseEffect> {
    match (spec.name, args) {
        ("HTTP::respond", [Some("200"), Some("content"), Some(_)]) => {
            Some(RequestResponseEffect::Commit)
        }
        ("HTTP::redirect", [Some(location)])
            if location
                .strip_prefix("http://")
                .or_else(|| location.strip_prefix("https://"))
                .is_some_and(|target| {
                    !target.is_empty() && !target.contains(char::is_whitespace)
                }) =>
        {
            Some(RequestResponseEffect::Commit)
        }
        ("HTTP::path", []) => Some(RequestResponseEffect::ReadPath),
        ("HTTP::uri", []) => Some(RequestResponseEffect::ReadRequest),
        ("HTTP::header", _) => {
            single_header_read_name(spec, args).map(|_| RequestResponseEffect::ReadRequest)
        }
        (_, [])
            if spec.side_effects.lower_bound().iter().any(|effect| {
                effect.target == SideEffectTarget::ResponseCommit && effect.reads && !effect.writes
            }) =>
        {
            Some(RequestResponseEffect::Observe)
        }
        _ => None,
    }
}

/// The literal header name in a measured single-value HTTP header read.
/// Shorthand is unambiguous when its word cannot select a subcommand.
#[must_use]
pub fn single_header_read_name<'a>(
    spec: &CommandSpec,
    args: &[Option<&'a str>],
) -> Option<&'a str> {
    if spec.name != "HTTP::header" {
        return None;
    }
    match args {
        [Some(operation), Some(header)]
            if header_name(header)
                && spec
                    .subcommand(operation)
                    .is_some_and(|sub| sub.traits.contains(Traits::READS_HTTP_HEADER_VALUE)) =>
        {
            Some(header)
        }
        [Some(header)]
            if header_name(header)
                && !spec.subcommands.iter().any(|sub| {
                    sub.name
                        .get(..header.len())
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(header))
                }) =>
        {
            Some(header)
        }
        _ => None,
    }
}

/// Whether the call returns the `Host` value the client sent, which can hold a
/// port.
#[must_use]
pub fn reads_request_host(spec: &CommandSpec, args: &[Option<&str>]) -> bool {
    (spec.name == "HTTP::host" && args.is_empty())
        || single_header_read_name(spec, args).is_some_and(|name| name.eq_ignore_ascii_case("host"))
}

fn header_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}
