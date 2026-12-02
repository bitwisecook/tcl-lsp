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

//! `HTTP::collect` iRules command.
use tcl_dialect::model::SpecSurface;
use tcl_registry::prelude::*;
pub const fn spec() -> CommandSpec {
    CommandSpec {
        name: "HTTP::collect",
        traits: Traits::DIAGRAM_ACTION,
        surface: Some(SpecSurface::IRULES),
        arity: Arity::at_least(0),
        data_collection: Some(HTTP_COLLECT),
        hover: Some(HoverSnippet {
            summary: "Collects an amount of HTTP body data that you specify.",
            synopsis: &["HTTP::collect (CONTENT_LENGTH)?"],
            snippet: "Collects an amount of HTTP body data, optionally specified with\nthe <length> argument. When the system collects the specified\namount of data, it calls the Tcl event HTTP_REQUEST_DATA or\nHTTP_RESPONSE_DATA. The collected data can be accessed via the\nHTTP::payload command.\n\nNote that this command cannot be called after any Tcl command that\nsends an HTTP response (e.g. redirect, HTTP::redirect, and\nHTTP::respond). A run-time error will result.\n\nCare must be taken when using HTTP::collect to not stall the\nconnection.\n\n**Caution**: `HTTP::collect` cannot be called twice on the same\nconnection. A second call will fail or cause a TCL error. Use a\nstate variable (e.g. `set http_state collect`) to guard against\ndouble-collect across multiple iRules.",
            source: "https://clouddocs.f5.com/api/irules/HTTP__collect.html",
            examples: "when HTTP_REQUEST_DATA {\n  # do stuff with the payload\n  set payload [HTTP::payload]\n}",
            return_value: "",
        }),
        event_requires: Some(EventRequires {
            client_side: false,
            server_side: false,
            transport: Some("tcp"),
            profiles: &["FASTHTTP", "HTTP"],
            // `LB_SELECTED` implies no HTTP profile, yet the rule
            // compiler accepts `HTTP::collect` there
            // (`docs/design/f5/bigip-irule-parser-measurements.md` §8).
            also_in: &[
                "AUTH_ERROR",
                "AUTH_FAILURE",
                "AUTH_RESULT",
                "AUTH_SUCCESS",
                "AUTH_WANTCREDENTIAL",
                "LB_SELECTED",
            ],
            flow: false,
        }),
        forms: &[FormSpec {
            synopsis: "HTTP::collect (CONTENT_LENGTH)?",
            ..FormSpec::DEFAULT
        }],
        side_effects: tcl_registry::knowledge::Knowledge::Partial(&[SideEffect {
            target: SideEffectTarget::HttpBody,
            writes: true,
            connection_side: ConnectionSide::Both,
            ..SideEffect::DEFAULT
        }]),
        // A negative length loads with a warning (BIG-IP 21.1.0.1, `evidence/tcl/bigip-http-collect-and-payload-negative.md`).
        arg_domains: &[(0, IntegerDomain::Range(0, i64::MAX))],
        ..CommandSpec::DEFAULT
    }
}
