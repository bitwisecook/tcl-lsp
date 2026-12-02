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

//! `SSL::release` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "SSL::release",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        data_collection: Some(SSL_RELEASE),
        hover: Some(HoverSnippet {
            summary: "Releases the collected plaintext data.",
            synopsis: &["SSL::release (LENGTH)?"],
            snippet: "Releases the collected plaintext data to the next layer/filter up.",
            source: "https://clouddocs.f5.com/api/irules/SSL__release.html",
            examples: "when SERVERSSL_DATA {\n    # Do something with the decrypted data\n    set payload [SSL::payload]\n\n    # Release the payload\n    SSL::release\n}",
            return_value: "SSL::release [<length>] Releases the collected plaintext data to the next layer/filter up.",
        }),
        event_requires: Some(EventRequires {
            client_side: false,
            server_side: false,
            transport: Some("tcp"),
            profiles: &["CLIENTSSL", "SERVERSSL"],
            also_in: &[],
            flow: false,
        }),
        forms: &[FormSpec {
            synopsis: "SSL::release (LENGTH)?",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::SslState,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        // A negative length releases everything (BIG-IP 21.1.0.1, `evidence/tcl/bigip-ssl-payload-release-negative.md`).
        arg_domains: &[(0, IntegerDomain::Range(0, i64::MAX))],
        ..CommandSpec::DEFAULT
    }
}
