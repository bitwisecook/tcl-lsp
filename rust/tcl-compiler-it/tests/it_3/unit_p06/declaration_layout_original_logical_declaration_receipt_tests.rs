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
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_model::input::ResolvedAnalysisInput;

fn original_statement(source: &str, selected: &str) -> (ResolvedAnalysisInput, CommandTokens) {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
            .unwrap()
            .default_context_registry(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let mut lowerer = tcl_compiler::lowering::Lowerer::with_config(
        input.borrowed_context_registry().commands().facts(),
        input.lexer_config(),
    )
    .with_resolved_analysis_input(input.clone());
    lowerer.lower(source);
    let module = lowerer.finish_module(source);
    assert_eq!(module.source_metadata_input.as_ref(), Some(&input));
    assert_eq!(module.lexer_config, input.lexer_config());
    let offset = u32::try_from(source.rfind(selected).unwrap()).unwrap();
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
    (input, found.pop().unwrap())
}

#[test]
fn original_logical_nested_declaration_retains_availability_without_dispatch() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    for (source, selected, _prefix) in [
        (
            "proc subject {} {package require Tcl}",
            "package require Tcl",
            0,
        ),
        (
            "interp alias {} ensure {} package require; proc subject {} {ensure Tcl}",
            "ensure Tcl",
            1,
        ),
    ] {
        let (_input, tokens) = original_statement(source, selected);
        let binding = tokens.source_binding().unwrap();
        assert!(binding.unknown);
        assert!(binding.proved_target().is_none());
        assert!(binding.proved_execution_target().is_none());
        assert!(binding.proved_handler_target().is_none());
    }
}

#[test]
fn original_logical_declaration_receipt_keeps_reached_and_opaque_guards() {
    crate::install_surfaces();
    // naming.compiler.original-positioned-callee-body-availability
    // docs/design/analysis/name-resolution-proofs/original-positioned-callee-body-availability.md
    let (_input, tokens) = original_statement("package require Tcl", "package require Tcl");
    for axis in 0..3 {
        let mut changed = tokens.clone();
        let binding = changed.facts.source_binding.as_mut().unwrap();
        match axis {
            0 => binding.unknown = true,
            1 => binding.may_be_absent = true,
            _ => binding.targets.clear(),
        }
    }
    let (_input, tokens) = original_statement(
        "proc subject {} {$callback; package require Tcl}",
        "package require Tcl",
    );
    let binding = tokens.source_binding().unwrap();
    assert!(binding.proved_execution_target().is_none());
}
