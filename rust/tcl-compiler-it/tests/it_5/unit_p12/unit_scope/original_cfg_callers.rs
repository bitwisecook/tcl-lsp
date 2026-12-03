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

//! The caller inventory of original CFG statements and nested bodies under their retained owners.

use super::*;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;
use tcl_compiler::variable_bindings::FunctionSourceTokens;

fn original_caller_fixture(source: &str, config: tcl_lexer::LexerConfig) -> IrModule {
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let registry = CommandRegistry::build_default();
    let context = std::sync::Arc::new(
        tcl_registry::model::context_for_profile(profile)
            .with_command_store(std::sync::Arc::new(registry)),
    );
    let input = tcl_model::input::ResolvedAnalysisInput::new(profile, profile, context, config);
    assert!(input.has_logical_source_name_context());
    tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(
            input.borrowed_context_registry().commands().facts(),
            config,
        )
        .with_dialect(Some(profile))
        .with_resolved_analysis_input(input.clone()),
        source,
    )
}

#[test]
fn original_cfg_caller_inventory_keeps_consumed_expression_source_and_configuration() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source caller alternatives only; no Native parameter or Normal grant.
    let profile = tcl_registry::model::ingress::resolve_environment("tcl").analyser_profile();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let source =
        "proc helper {mode} {return $mode}\nhelper FIXED\nset result [expr {[helper DIFFERENT]}]";
    let module = original_caller_fixture(source, config);
    assert!(fixture_id_if_present(&module.procedures, "::helper").is_some());
    let cfg = tcl_compiler::cfg_builder::build_cfg(&module, false);
    assert!(
        cfg.top_level.blocks.iter().any(|(&block, data)| {
            data.statements.iter().enumerate().any(|(index, stmt)| {
                matches!(stmt, Statement::AssignExpr { .. })
                    && stmt.tokens().is_none()
                    && cfg.top_level.source_tokens_at(block, index).is_some()
            })
        }),
        "the consumed expression keeps its genuine sidecar"
    );
    let current = evidence_for_dialect(source, profile);
    let caller = current.get("::helper").expect("actual caller alternatives");
    assert_eq!(
        caller.slots[&0].values,
        BTreeSet::from(["FIXED".to_owned(), "DIFFERENT".to_owned()])
    );
    assert_eq!(uniform(&current, "::helper", 0), None);
    assert_eq!(module.lexer_config, config);
    assert!(module.source_entry().native_entry.is_none());
}
