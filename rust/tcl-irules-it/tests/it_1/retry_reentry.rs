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

use tcl_irules::retry_reentry::{RetrySite, retry_site};

fn site(source: &str) -> Option<(&'static str, &str)> {
    crate::support::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    retry_site(source, registry).map(|site| match site {
        RetrySite::Unbounded(span) => ("unbounded", &source[span.as_range()]),
        RetrySite::RequestReset(span) => ("reset", &source[span.as_range()]),
    })
}

fn rule(request: &str, response: &str) -> String {
    format!("when HTTP_REQUEST {{\n{request}\n}}\nwhen HTTP_RESPONSE {{\n{response}\n}}\n")
}

#[test]
fn a_saved_request_replayed_without_a_limit_is_found() {
    for response in ["HTTP::retry $saved", "HTTP::retry $saved\nreturn"] {
        let source = rule("set saved [HTTP::request]", response);
        assert_eq!(
            site(&source),
            Some(("unbounded", "HTTP::retry")),
            "{response}"
        );
    }
}

#[test]
fn a_limit_that_the_request_event_resets_is_found() {
    let limited = "if {$tries == 0} {\nincr tries\nHTTP::retry $saved\n}";
    for request in [
        "set tries 0\nset saved [HTTP::request]",
        "set saved [HTTP::request]\nset tries 0",
    ] {
        let source = rule(request, limited);
        assert_eq!(site(&source), Some(("reset", "tries")), "{request}");
    }
}

#[test]
fn other_commands_in_the_same_shape_are_not_retries() {
    for (request, response) in [
        ("set saved [HTTP::uri]", "HTTP::retry $saved"),
        ("set saved [HTTP::request]", "HTTP::respond $saved"),
        ("append saved [HTTP::request]", "HTTP::retry $saved"),
        ("set saved [HTTP::request]", "HTTP::retry $other"),
        ("set saved [HTTP::request]", "HTTP::retry $saved\nincr n"),
    ] {
        let source = rule(request, response);
        assert_eq!(site(&source), None, "{request} / {response}");
    }
}
