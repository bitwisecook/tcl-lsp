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
use tcl_compiler::command_binding::compiler_inventory::SourceRuntimeReachability;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::*;
use tcl_model::input::ResolvedAnalysisInput;
//
//
//
//

#[test]
fn original_native_and_explicit_standalone_dispatch_keep_their_reached_purpose() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    // Live VM capture checks the software owner; no external provider row is inferred.
    let environment = tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
        .expect("known Native fixture provider");
    let profile = environment.analyser_profile();
    let context = environment.default_context_registry();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let (owner, entry) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let dialect = tcl_native_model::InvocationDialect::of_point(entry.execution_point.unwrap());
    let source = "list VALUE";
    let native = SourceCommandBindings::analyse_with_options(
        source,
        config,
        context.commands().facts(),
        SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(dialect),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    )
    .invocation_at_source("", 0);
    assert_eq!(
        native.runtime_reachability(),
        SourceRuntimeReachability::Reached
    );
    assert!(native.logical_source_name_advice_input().is_none());
    assert!(native.original_recorded_head_name_input().is_some());
    assert!(native.proved_execution_target().is_some());
    assert!(native.proved_handler_target().is_some());
    let standalone = SourceCommandBindings::analyse(source, config, context.commands().facts())
        .invocation_at_source("", 0);
    assert_eq!(
        standalone.runtime_reachability(),
        SourceRuntimeReachability::Reached
    );
    assert!(standalone.logical_source_name_advice_input().is_none());
    assert!(standalone.proved_execution_target().is_some());
    drop(owner);
}

fn logical_input() -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
            .expect("known fixture provider")
            .default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    )
}

fn logical_original_statement(
    input: &ResolvedAnalysisInput,
    source: &str,
    offset: u32,
) -> tcl_compiler::command_binding::ir::CommandTokens {
    let mut lowerer = tcl_compiler::lowering::Lowerer::with_config(
        input.borrowed_context_registry().commands().facts(),
        input.lexer_config(),
    )
    .with_resolved_analysis_input(input.clone());
    lowerer.lower(source);
    let module = lowerer.finish_module(source);
    assert_eq!(module.source_metadata_input.as_ref(), Some(input));
    assert_eq!(module.lexer_config, input.lexer_config());
    let mut found = Vec::new();
    let mut collect = |statement: &tcl_compiler::command_binding::ir::Statement| {
        if statement.span().start() == offset {
            found.push(
                statement
                    .tokens()
                    .expect("original statement vector")
                    .clone(),
            );
        }
    };
    tcl_compiler::command_binding::ir::for_each_statement(&module.top_level, &mut collect);
    for procedure in module.procedures.values() {
        tcl_compiler::command_binding::ir::for_each_statement(&procedure.body, &mut collect);
    }
    assert_eq!(found.len(), 1);
    found.pop().unwrap()
}

#[test]
fn original_logical_root_and_nested_dispatch_keep_conditional_targets_and_original_owners() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = logical_input();
    let context = input.context_registry();
    for (source, selected, _captured, nested) in [
        ("package require Tcl", "package require Tcl", false, false),
        (
            "interp alias {} ensure {} package require; ensure Tcl",
            "ensure Tcl",
            true,
            false,
        ),
        (
            "proc subject {} {package require Tcl}",
            "package require Tcl",
            false,
            true,
        ),
        (
            "interp alias {} ensure {} package require; proc subject {} {ensure Tcl}",
            "ensure Tcl",
            true,
            true,
        ),
    ] {
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            input.lexer_config(),
            context.commands().facts(),
            SourceAnalysisOptions::for_logical_source(&input).unwrap(),
        );
        let offset = u32::try_from(source.rfind(selected).unwrap()).unwrap();
        let original = bindings.invocation_at_source("caller label", offset);
        // A declaration-only body uses the actual Lowerer's stamped source
        // vector. Its conditional source target does not denote dispatch.
        let tokens = nested.then(|| logical_original_statement(&input, source, offset));
        let binding = tokens.as_ref().map_or(&original, |tokens| {
            tokens
                .source_binding()
                .expect("original declaration binding")
        });
        assert!(binding.execution_is_unknown());
        assert!(binding.proved_execution_target().is_none());
        assert!(binding.proved_handler_target().is_none());
        assert!(binding.native_handler_envelope.is_none());
        assert!(binding.variable_context.execution_name_policy.is_none());
        assert!(binding.original_recorded_head_name_input().is_none());
        let site = binding.invocation_site().expect("original point");
        assert_eq!(site.offset, offset);
        assert_eq!(
            site.source.source_image(),
            &tcl_lexer::SourceImage::document(source)
        );
    }
}

#[test]
fn original_logical_dispatch_condition_requires_exact_retained_input_and_availability() {
    crate::install_surfaces();
    // naming.source.logical-original-operation-transfer
    // docs/design/analysis/name-resolution-proofs/logical-original-operation-transfer.md
    let input = logical_input();
    let context = input.context_registry();
    let source = "package require Tcl";
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        context.commands().facts(),
        SourceAnalysisOptions::for_logical_source(&input).unwrap(),
    );
    assert_eq!(
        bindings.invocation_at_source("", 0).runtime_reachability(),
        SourceRuntimeReachability::Conditional
    );
    let unknown = SourceCommandBindings::analyse_with_options(
        source,
        input.lexer_config(),
        context.commands().facts(),
        SourceAnalysisOptions {
            unknown_entry: true,
            ..Default::default()
        },
    )
    .invocation_at_source("", 0);
    assert!(unknown.logical_source_name_advice_input().is_none());
    assert_ne!(
        unknown.runtime_reachability(),
        SourceRuntimeReachability::Conditional
    );
    assert!(unknown.proved_handler_target().is_none());
}
