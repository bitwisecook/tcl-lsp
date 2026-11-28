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

//! Moved from `tcl-compiler/src/analyser/source_integrity.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap;
use std::collections::HashSet;
use std::hash::BuildHasher;
use tcl_compiler::analyser::confusables_table::bidi_control_name;
use tcl_compiler::analyser::source_integrity::*;
use tcl_compiler::analyser::types::Diagnostic;
use tcl_core_types::DiagCode;
use tcl_core_types::Severity;
use tcl_lexer::LineIndex;
use tcl_lexer::Span;

#[test]
fn nested_switch_arm_noqa_suppresses_the_following_source_diagnostic() {
    crate::install_surfaces();
    let source = "set result [switch $kind {\n    alpha {\n        # noqa: W305\n        puts \"\u{202e}\"\n    }\n}]\n";
    assert_eq!(bidi_control_diagnostics(source).len(), 1);
    assert_eq!(
        filtered_bidi_control_diagnostics(
            source,
            &HashSet::new(),
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
        )
        .len(),
        0,
        "the case-list arm's noqa must reach the next physical line"
    );
}

#[test]
fn alias_declared_proc_body_noqa_suppresses_the_following_source_diagnostic() {
    crate::install_surfaces();
    let source = "interp alias {} define {} proc\ndefine f {} {\n    # noqa: W305\n    puts \"\u{202e}\"\n}\n";
    assert_eq!(
        filtered_bidi_control_diagnostics(
            source,
            &HashSet::new(),
            tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile()
        )
        .len(),
        0
    );
}
