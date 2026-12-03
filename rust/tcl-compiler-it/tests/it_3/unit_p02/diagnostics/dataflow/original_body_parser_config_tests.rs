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

//! Moved from `tcl-compiler/src/analyser/diagnostics/dataflow/original_body_parser_config_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::Analyser;
use tcl_core_types::DiagCode;
use tcl_model::input::ResolvedAnalysisInput;

/// Whether the unused-parameter finding (W214) is withdrawn for `parameter`,
/// i.e. the body references it, when `body` is analysed under `config`.
fn body_references_param(body: &str, param: &str, config: tcl_lexer::LexerConfig) -> bool {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let input = ResolvedAnalysisInput::new(profile, profile, context, config);
    let parameters = tcl_syntax::list::join_list([param]);
    let source = tcl_syntax::list::join_list(["proc", "__w214__", &parameters, body]);
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(&source, "tcl");
    !analysis
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code == DiagCode::W214)
}

#[test]
fn original_body_reference_suppression_follows_the_references_in_the_body() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Unknown literal heads cannot grant a script role to inert argument data.
    let config = tcl_lexer::LexerConfig::for_file_grammar(
        tcl_compiler::environment_ingress::resolve_environment("tcl9.1").grammar(),
    );
    assert!(body_references_param(
        "puts $parameter",
        "parameter",
        config
    ));
    assert!(!body_references_param("puts $another", "parameter", config));
}
