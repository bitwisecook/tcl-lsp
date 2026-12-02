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

//! `X509::pem2der` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "X509::pem2der",
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        hover: Some(HoverSnippet {
            summary: "Returns an X509 certificate in DER format.",
            synopsis: &["X509::pem2der <cert-in-pem>"],
            snippet: "Returns the specified X509 certificate, in its entirety, in DER format.",
            source: "https://clouddocs.f5.com/api/irules/X509__pem2der.html",
            examples: "when HTTP_REQUEST {\n    if { [SSL::cert count] > 0 } {\n        SSL::c3d cert [X509::pem2der [X509::whole [SSL::cert 0]]]\n    }\n}",
            return_value: "Returns an X509 certificate in DER format.",
        }),
        forms: &[FormSpec {
            synopsis: "X509::pem2der <cert-in-pem>",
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
