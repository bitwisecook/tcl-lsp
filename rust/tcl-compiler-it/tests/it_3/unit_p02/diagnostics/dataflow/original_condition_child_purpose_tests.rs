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

//! Moved from `tcl-compiler/src/analyser/diagnostics/dataflow/original_condition_child_purpose_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_model::input::ResolvedAnalysisInput;

#[test]
fn original_condition_child_keeps_alias_and_actual_expression_base() {
    crate::install_surfaces();
    // naming.diagnostics.original-matcher-output-retention
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-matcher-output-retention.md
    // Selected conditional matcher/output schema only, no executed matcher or output cell contents.
    // The negated aliased matcher leaves its output name unset on the
    // no-match branch, so reading it there is reported as a read-before-set,
    // under the supplied BOM-skipping grammar.
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let config = tcl_lexer::LexerConfig {
        leading_bom: tcl_lexer::LeadingBom::Skip,
        braced_var: tcl_lexer::BracedVarStyle::FirstClose,
        strict_quoting: true,
        ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
    };
    let input = ResolvedAnalysisInput::new(profile, profile, context, config);
    let unset_reads = |source: &str| {
        Analyser::new()
            .with_resolved_input(input.clone())
            .analyse(source, "tcl8.6")
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.code == DiagCode::W210)
            .count()
    };
    let alias = "interp alias {} matcher {} regexp x y\n";
    assert_eq!(
        unset_reads(&format!(
            "{alias}proc f {{}} {{if {{![matcher v]}} {{puts $v}}}}"
        )),
        1
    );
    // On the match branch the output is set.
    assert_eq!(
        unset_reads(&format!(
            "{alias}proc f {{}} {{if {{[matcher v]}} {{puts $v}}}}"
        )),
        0
    );
}
