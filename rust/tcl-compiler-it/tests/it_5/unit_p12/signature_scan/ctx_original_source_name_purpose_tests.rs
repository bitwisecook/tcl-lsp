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
use tcl_lexer::LexerConfig;
use tcl_names::namespace::SignatureNamespaceScope;

#[test]
fn original_standalone_scan_keeps_static_unicode_namespace_metadata_without_name_keys() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Public standalone scanning owns source metadata only. No interpreter,
    // input generation, Native naming key or command lookup is supplied.
    let registry = tcl_registry::CommandRegistry::build_default();
    assert!(registry.profile().is_none());
    let config = LexerConfig::for_file_grammar(tcl_dialect::LexerGrammar::default());
    let source = r"namespace eval n\u03bb {proc p {} {}; namespace eval : {proc q {} {}}}";
    let result = tcl_compiler::signature_scan::extract_signatures_with_config(
        source,
        config,
        registry.facts(),
    );
    let procedure = &result.procs["::nλ::p"];
    assert!(procedure.source_name.is_none());
    assert_eq!(
        procedure.body_namespace,
        SignatureNamespaceScope::Symbolic("::nλ".to_owned())
    );
    assert!(result.procs.contains_key("::nλ:::::q"));
    assert!(
        result
            .command_invocations
            .iter()
            .all(|call| call.original_name_input.is_none())
    );
}
