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

use super::*;
use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::semantic_tokens::{full_with_cu_and_analysis, legend_token_modifiers};

fn is_variable(source: &str, analysis: &AnalysisResult, needle: &str, declaration: bool) -> bool {
    let offset = u32::try_from(source.rfind(needle).unwrap()).unwrap();
    let pos = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    let kind = u32::try_from(
        legend_token_types()
            .iter()
            .position(|item| *item == "variable")
            .unwrap(),
    )
    .unwrap();
    let modifier = 1
        << legend_token_modifiers()
            .iter()
            .position(|item| *item == "declaration")
            .unwrap();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let tokens = full_with_cu_and_analysis(
        source,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        registry.commands().facts(),
        None,
        Some(analysis),
    );
    let (mut line, mut col) = (0, 0);
    for token in tokens.data.chunks(5) {
        if token[0] > 0 {
            line += token[0];
            col = token[1];
        } else {
            col += token[1];
        }
        if line == pos.line
            && col == pos.character.get()
            && token[3] == kind
            && (token[4] & modifier != 0) == declaration
        {
            return true;
        }
    }
    false
}

#[test]
fn original_roles_keep_opaque_declarations_distinct_after_ui_is_cleared() {
    super::super::install_surfaces();
    let source = r"proc p\uD800 {v} {upvar 1 $v local; set local 1}
proc p\uD801 {v} {upvar 1 $v local; set local}
p\uD800 written
p\uD801 read
";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    analysis.all_procs.clear();
    analysis.superseded_procs.clear();
    assert!(is_variable(source, &analysis, "written", true));
    assert!(is_variable(source, &analysis, "read", false));
    assert!(!is_variable(
        &format!("{source} "),
        &analysis,
        "written",
        true
    ));
}

#[test]
fn original_role_lookup_requires_current_full_source_and_own_head_input() {
    super::super::install_surfaces();
    let source = "proc p {value} {upvar 1 $value local; set local 1}; p ordinary";
    let mut analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(is_variable(source, &analysis, "ordinary", true));
    assert!(!is_variable(
        &format!("{source} "),
        &analysis,
        "ordinary",
        true
    ));
    let offset = u32::try_from(source.rfind("p ordinary").unwrap()).unwrap();
    let invocation = analysis
        .command_invocations
        .iter_mut()
        .find(|invocation| invocation.range.start() == offset)
        .unwrap();
    let input = invocation.original_name_input.take();
    assert!(!is_variable(source, &analysis, "ordinary", true));
    analysis
        .command_invocations
        .iter_mut()
        .find(|invocation| invocation.range.start() == offset)
        .unwrap()
        .original_name_input = input;
    analysis.body_lexer_config = None;
    assert!(!is_variable(source, &analysis, "ordinary", true));
}

#[test]
fn original_role_lookup_respects_namespace_shadow_and_ordinary_arguments() {
    super::super::install_surfaces();
    let source = "proc touch {v} {upvar 1 $v local; set local 1}\nnamespace eval N {proc touch {v} {return $v}; touch ordinary}\ntouch declared\nputs touch\n";
    let analysis = Analyser::new().analyse(source, "tcl8.6");
    assert!(!is_variable(source, &analysis, "ordinary", true));
    assert!(is_variable(source, &analysis, "declared", true));
    assert!(!is_variable(source, &analysis, "puts touch", true));
}
