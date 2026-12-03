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

//! Moved from `tcl-compiler/src/registry_invocation/hosted_structure.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p07-parent-use
fn module(source: &str) -> tcl_compiler::command_binding::ir::Module {
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let profile = tcl_dialect::DialectProfile::irules();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(context.commands().facts(), config)
            .with_dialect(Some(profile))
            .with_resolved_analysis_input(input),
        source,
    )
}

#[test]
fn hosted_source_grammar_cannot_supply_bytecode_hook_admission() {
    crate::install_surfaces();
    let source = "when HTTP_REQUEST {if {1} {pool route}}";
    let context =
        tcl_registry::model::ingress::resolve_environment("f5-irules").default_context_registry();
    let profile = tcl_dialect::DialectProfile::irules();
    let config = tcl_lexer::LexerConfig::for_profile(Some(profile));
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let module = tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(context.commands().facts(), config)
            .with_dialect(Some(profile))
            .with_resolved_analysis_input(input)
            .for_bytecode_backend(),
        source,
    );
    let statement = module.top_level.statements.first().unwrap();
    assert!(matches!(
        statement,
        tcl_compiler::command_binding::ir::Statement::Call { .. }
            | tcl_compiler::command_binding::ir::Statement::Barrier { .. }
    ));
    let tokens = module
        .top_level
        .retained_source_tokens_for_statement(statement)
        .unwrap();
    assert!(tokens.original_words_match_argv_text());
    assert_eq!(
        tokens.argv_texts,
        ["when", "HTTP_REQUEST", "if {1} {pool route}"]
    );
    assert!(
        tcl_compiler::registry_invocation::original_native_compiler_words(
            &module.source,
            tokens.words(),
            0,
            module.lexer_config
        )
        .is_some()
    );
    assert!(module.procedures.values().all(|procedure| {
        procedure.body.statements.iter().all(|statement| {
            !matches!(
                statement,
                tcl_compiler::command_binding::ir::Statement::If { .. }
            )
        })
    }));
    assert!(module.body_units.values().all(|unit| {
        unit.body.statements.iter().all(|statement| {
            !matches!(
                statement,
                tcl_compiler::command_binding::ir::Statement::If { .. }
            )
        })
    }));
}

#[test]
fn hosted_source_control_grammar_refuses_shadowed_heads_and_dynamic_bodies() {
    crate::install_surfaces();
    for source in [
        "proc if args {return}; when HTTP_REQUEST {if {1} {pool fake}}",
        "when HTTP_REQUEST {if {1} $body}",
    ] {
        let module = module(source);
        let procedure = module
            .procedures
            .iter()
            .find(|(id, _)| module.irules_event_bodies.contains_key(id))
            .unwrap()
            .1;
        assert!(procedure.body.statements.iter().all(|statement| !matches!(
            statement,
            tcl_compiler::command_binding::ir::Statement::If { .. }
        )));
    }
}
