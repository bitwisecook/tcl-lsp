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

//! `X509::signature_algorithm` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "X509::signature_algorithm",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Returns the signature algorithm of an X509 certificate.",
            synopsis: &["X509::signature_algorithm CERTIFICATE"],
            snippet: "Returns the signature algorithm of the specified X509 certificate.",
            source: "https://clouddocs.f5.com/api/irules/X509__signature_algorithm.html",
            examples: "when SERVERSSL_HANDSHAKE {\n    set ssl_cert [SSL::cert 0]\n    log local0. \"SIGNATURE ALGORITHM: [X509::signature_algorithm $ssl_cert]\"\n}",
            return_value: "Returns the signature algorithm of an X509 certificate.",
        }),
        forms: &[FormSpec {
            synopsis: "X509::signature_algorithm CERTIFICATE",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::SslState,
            reads: true,
            connection_side: ConnectionSide::Global,
            ..SideEffect::DEFAULT
        }]),
        ..CommandSpec::DEFAULT
    }
}
