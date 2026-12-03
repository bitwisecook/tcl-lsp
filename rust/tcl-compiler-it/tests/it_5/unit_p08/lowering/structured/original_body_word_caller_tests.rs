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

//! Moved from `rust/tcl-compiler/src/lowering/structured/original_body_word_caller_tests.rs` (item 264a, package P08).

use std::sync::Arc;
use tcl_compiler::command_binding::ir::{CommandTokens, Statement};
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
use tcl_registry::model::ContextRegistry;

fn original_unit(
    source: &str,
    environment: &str,
) -> (
    Arc<ContextRegistry>,
    crate::unit_support::native_entry::RetainedNativeUnit,
) {
    let environment = tcl_registry::model::ingress::resolve_known_environment(environment)
        .expect("actual selected source environment");
    let context = environment.default_context_registry();
    let profile = environment.unit_profile();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::clone(&context),
        config,
    );
    let (owner, native) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    assert_eq!(native.execution_point, environment.point());
    let entry = tcl_compiler::command_binding::SourceAnalysisEntry {
        metadata_context:
            tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::for_source_input(
                Some(&input),
            ),
        native_entry: Some(Arc::new(native)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    );
    (
        context,
        crate::unit_support::native_entry::RetainedNativeUnit::new(unit, owner),
    )
}

#[test]
fn original_structured_body_caller_keeps_parent_ordinal_and_namespace() {
    crate::install_surfaces();
    // naming.source.original-point-operand-projection
    // docs/design/analysis/name-resolution-proofs/original-point-operand-projection.md
    // Actual software lowering and selected source context; no external
    // provider execution or proof that a conditional body entered.
    for source in [
        "if {$condition} {set first café} else {set second two}",
        "if {$condition} {set first \\\n café} else {set second \\\n two}",
    ] {
        for environment in ["tcl8.4", "tcl9.0"] {
            let (_context, unit) = original_unit(source, environment);
            let module = &unit.ir_module;
            let input = module.source_metadata_input.as_ref().unwrap();
            let Statement::If {
                clauses, else_body, ..
            } = &module.top_level.statements[0]
            else {
                panic!("actual original source retains its structured If");
            };
            assert_eq!(clauses.len(), 1);
            let bodies = [&clauses[0].body, else_body.as_ref().unwrap()];
            for body in bodies {
                assert!(body.executed_source.is_some());
                assert!(body.namespace_context.is_some());
                assert_ne!(
                    body.statements,
                    [] as [tcl_compiler::command_binding::ir::Statement; 0]
                );
                assert!(body.statements.iter().all(|statement| !matches!(
                    statement, Statement::Barrier { reason, .. }
                        if reason == "original body namespace context is unavailable"
                )));
                let child = body
                    .retained_source_tokens_for_statement(&body.statements[0])
                    .expect("lowered child keeps its original source tokens");
                assert_eq!(child.argv_texts.first().map(String::as_str), Some("set"));
                assert_eq!(child.words().len(), 3);
                assert_eq!(
                    child
                        .source_binding()
                        .unwrap()
                        .original_lexer_config_for_tokens(child),
                    Some(input.lexer_config()),
                );
            }
        }
    }
}
