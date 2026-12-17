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

//! #3109: a call to a qualified import keeps its navigation when the import
//! is renamed or deleted later. On tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
//! 9.1.0 the first `dst::p` runs `::src::p`, the call after the deletion is
//! `invalid command name`, and `::src::p` itself stays live.

use serde_json::Value;

use crate::common::helpers::{hover_text, locations};
use crate::common::{Lsp, unique_uri};

fn definition_line(lsp: &mut Lsp, uri: &str, line: u32, col: u32) -> Option<Value> {
    locations(&lsp.definition(uri, line, col))
        .first()
        .map(|loc| loc.range["start"]["line"].clone())
}

#[test]
fn a_qualified_import_call_before_its_deletion_keeps_navigation_issue_3109() {
    for retire in [
        "rename dst::p {}",
        "rename ::dst::p {}",
        "rename dst::p dst::q",
    ] {
        let src = format!(
            "namespace eval src {{proc p {{}} {{return 1}}; namespace export p}}\n\
             namespace eval dst {{namespace import ::src::p}}\n\
             puts [dst::p]\n\
             {retire}\n\
             puts [::src::p]\n\
             puts [catch {{dst::p}}]\n"
        );
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &src);
        let diags = lsp.await_diagnostics(&uri);
        assert!(
            !diags.iter().any(|d| {
                d.get("code").and_then(Value::as_str) == Some("W123")
                    && d["range"]["start"]["line"].as_u64() != Some(5)
            }),
            "{retire}: no live call is unknown: {diags:?}"
        );
        assert_eq!(
            definition_line(&mut lsp, &uri, 2, 8),
            Some(Value::from(0)),
            "{retire}: the live import call reaches `proc p`"
        );
        assert!(
            hover_text(&lsp.hover(&uri, 2, 8)).contains("proc ::src::p"),
            "{retire}: the live import call hovers as `::src::p`"
        );
        assert!(
            locations(&lsp.references(&uri, 2, 8, true)).len() >= 2,
            "{retire}: the live import call has references"
        );
        assert_eq!(
            definition_line(&mut lsp, &uri, 4, 9),
            Some(Value::from(0)),
            "{retire}: retiring the import leaves `::src::p`"
        );
        assert!(
            locations(&lsp.definition(&uri, 5, 14)).is_empty(),
            "{retire}: the retired import has no definition"
        );
    }
}
