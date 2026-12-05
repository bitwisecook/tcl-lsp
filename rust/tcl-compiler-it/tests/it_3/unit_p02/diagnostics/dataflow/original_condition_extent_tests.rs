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

//! Moved from `tcl-compiler/src/analyser/diagnostics/dataflow/original_condition_extent_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::Analyser;
use tcl_model::input::ResolvedAnalysisInput;

#[test]
fn original_condition_matcher_retains_multibyte_inclusive_extent_and_refuses_overflow() {
    crate::install_surfaces();
    // naming.diagnostics.original-matcher-output-retention
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-matcher-output-retention.md
    // Original conditional matcher schema, without execution or output values.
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
    // The multibyte prefix keeps the extent check; the aliased matcher is an
    // ASCII literal that cannot match (tclsh8.4.20-9.1.0 `regexp x y out`
    // -> 0), since only the ASCII literal subset is admitted. Its output is
    // left unset, so the read is reported on exactly its own word.
    let source = "set prefix λ\ninterp alias {} matcher {} regexp x y\nproc f {} {if {![matcher out]} {puts $out}}";
    let result = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, "tcl8.6");
    let unset: Vec<&str> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W210)
        .map(|diagnostic| &source[diagnostic.span.as_range()])
        .collect();
    assert_eq!(unset, ["$out"], "{:?}", result.diagnostics);
}
