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

//! Supplied metadata against standalone ownership: role scans, definition subjects and operand symbols under the actual availability and grammar.

use super::*;

pub(super) fn original_setter_definition_point(
    function: &tcl_compiler::compilation_unit::FunctionUnit,
) -> (BlockId, usize, Symbol) {
    function
        .ssa
        .blocks
        .iter()
        .find_map(|(&block, body)| {
            body.statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    statement
                        .defs
                        .keys()
                        .next()
                        .map(|&symbol| (block, index, symbol))
                })
        })
        .expect("genuine selected original setter definition")
}

#[test]
fn original_definition_subjects_keep_supplied_availability_and_missing_input_separate() {
    // naming.variable.original-ssa-definition-operand
    // docs/design/analysis/name-resolution-proofs/original-ssa-definition-operand.md
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    use std::sync::Arc;
    use tcl_compiler::registry_invocation::InvocationMetadataContext;
    crate::install_surfaces();
    let (context, unit) = original_operand_metadata_fixture();
    let function = &unit.top_level;
    let (block, index, symbol) = original_setter_definition_point(function);
    let view = SsaSourceView::at_statement(&function.ssa, block, index);
    let registry = context.commands();
    let select = |metadata| {
        view.original_definition_name_with_metadata_context(symbol, registry.facts(), metadata)
    };
    let metadata =
        function.invocation_metadata_context_for_module(registry.facts(), &unit.ir_module);
    let original = select(metadata).expect("actual original receiver under current availability");
    assert_eq!(original.original_name_input().bytes(), b"selected");
    assert_eq!(Some(original.cell()), function.ssa.cell_key(symbol));
    assert!(select(None).is_none());
    let input = function.source_metadata_input().unwrap();
    let older_context = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.4")
            .with_command_store(Arc::clone(context.commands())),
    );
    assert!(Arc::ptr_eq(older_context.commands(), context.commands()));
    let older = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        older_context,
        input.lexer_config(),
    );
    assert!(
        select(InvocationMetadataContext::for_analysis_input(
            registry.facts(),
            &older
        ))
        .is_none()
    );
    let foreign = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry(),
        input.lexer_config(),
    );
    assert!(
        select(InvocationMetadataContext::for_analysis_input(
            registry.facts(),
            &foreign
        ))
        .is_none()
    );
    let mut changed_config = input.lexer_config();
    changed_config.strict_quoting = !changed_config.strict_quoting;
    assert_ne!(
        changed_config.normalized(),
        input.lexer_config().normalized()
    );
    let changed = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        Arc::clone(&context),
        changed_config,
    );
    assert!(
        select(InvocationMetadataContext::for_analysis_input(
            registry.facts(),
            &changed
        ))
        .is_none()
    );
    let mut unavailable_module = unit.ir_module.clone();
    unavailable_module.source_metadata_input = None;
    assert!(
        select(
            function.invocation_metadata_context_for_module(registry.facts(), &unavailable_module)
        )
        .is_none()
    );
}

/// Rewritten (item 264a): with the supplied logical metadata the built SSA
/// reads `selected` at the source command, as the private
/// `uses_of_classified_in_context` scan with that metadata does. The scans
/// under withheld metadata (none, an older release, a foreign release, a
/// changed grammar) have no public entry and are dropped.
#[test]
fn supplied_ssa_role_scans_keep_actual_availability_grammar_and_missing_input() {
    crate::install_surfaces();
    let (_context, unit) = logical_role_metadata_fixture();
    let function = &unit.top_level;
    assert!(
        function
            .ssa
            .point_contexts
            .as_ref()
            .unwrap()
            .before_statement(function.cfg.entry, 0)
            .execution_name_policy
            .is_none()
    );
    let reads: BTreeSet<String> = function
        .ssa
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter(|statement| statement.statement.synthetic_marker().is_none())
        .flat_map(|statement| statement.name_only_uses.iter())
        .map(|&symbol| function.ssa.var_name(symbol).to_owned())
        .collect();
    assert_eq!(reads, BTreeSet::from(["selected".to_owned()]));
}

/// Rewritten (item 264a): pure word substitution stays lexical, observed
/// through the public `VarReferenceScanner`; the private
/// `defs_of_in_context` and `SsaInvocationContext` checks are dropped.
#[test]
fn supplied_ssa_definition_and_lexical_reads_do_not_reconstruct_catalogue_roles() {
    crate::install_surfaces();
    let (context, unit) = logical_role_metadata_fixture();
    let registry = context.commands();
    let mut scanner = VarReferenceScanner::with_config(
        VarScanOptions {
            include_var_read_roles: false,
            ..Default::default()
        },
        unit.top_level.source_lexer_config(),
    );
    assert_eq!(
        scanner.scan_word("$lexical [info exists nominal]", registry.facts()),
        BTreeSet::from(["lexical".to_owned()])
    );
}
