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

//! #3110: a `rename` onto a command that already exists fails, so it leaves
//! its source in place. On tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0
//! each caught `rename` reports `command already exists` and `a` still runs.

use serde_json::Value;

use crate::common::helpers::{hover_text, locations};
use crate::common::{Lsp, unique_uri};

#[test]
fn a_failed_rename_keeps_its_source_in_the_settled_editor_issue_3110() {
    for (rename, prelude) in [("rename a a", ""), ("rename a b", "proc b {} {return 2}\n")] {
        let src = format!("{prelude}proc a {{}} {{return 1}}\ncatch {{{rename}}}\nputs [a]\n");
        let call_line = u32::from(!prelude.is_empty()) + 2;
        let mut lsp = Lsp::tcl();
        let uri = unique_uri("tcl");
        lsp.open_ready(&uri, &src);
        let diags = lsp.await_diagnostics(&uri);
        assert!(
            !diags
                .iter()
                .any(|d| d.get("code").and_then(Value::as_str) == Some("W123")),
            "{rename}: `a` is still a command: {diags:?}"
        );
        let found = locations(&lsp.definition(&uri, call_line, 6));
        assert_eq!(
            found.first().map(|loc| loc.range["start"]["line"].clone()),
            Some(Value::from(call_line - 2)),
            "{rename}: the call reaches `proc a`: {found:?}"
        );
        let hover = hover_text(&lsp.hover(&uri, call_line, 6));
        assert!(
            hover.contains("proc ::a {}"),
            "{rename}: the call hovers as `proc ::a`: {hover}"
        );
        assert!(
            locations(&lsp.references(&uri, call_line, 6, true)).len() >= 2,
            "{rename}: the call has references"
        );
    }
}
