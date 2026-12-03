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

//! Moved from `tcl-compiler/src/value_transfer/original_diagnostic_values.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_compiler::value_transfer::*;
use tcl_compiler::variable_bindings::FunctionSourceTokens;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_values::lattice::LatticeValue;

fn input(context: Arc<tcl_registry::model::ContextRegistry>) -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    ResolvedAnalysisInput::new(
        profile,
        profile,
        context,
        LexerConfig::for_file_grammar(profile.grammar),
    )
}

fn unit(source: &str, input: &ResolvedAnalysisInput) -> CompilationUnit {
    CompilationUnit::build_with_analysis_input(
        source,
        UnitBuildOptions {
            registry: input.borrowed_context_registry().commands().facts(),
            defer_top_level: false,
            config: input.lexer_config(),
            dialect: Some(input.unit_profile()),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        input,
    )
}

fn read(unit: &CompilationUnit) -> (StatementId, usize) {
    let function = unit
        .function("::f")
        .expect("the original Logical procedure");
    function
        .cfg
        .blocks
        .iter()
        .find_map(|(&block, data)| {
            data.statements
                .iter()
                .enumerate()
                .find_map(|(index, statement)| {
                    if !matches!(statement, Statement::Call { .. }) {
                        return None;
                    }
                    let tokens = function.cfg.source_tokens_at(block, index)?;
                    (tokens
                        .argv_texts
                        .last()
                        .is_some_and(|word| word.contains('$')))
                    .then(|| (StatementId { block, index }, tokens.argv.len() - 1))
                })
        })
        .expect("the original variable-reading call")
}

#[test]
fn original_logical_diagnostic_contents_keep_executable_values_independent() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // Source contents do not establish a Native read, result or replacement.
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let input = input(Arc::clone(&context));
    let source = "proc f {} {set p literal.txt; open $p}";
    let unit = unit(source, &input);
    let function = unit.function("::f").unwrap();
    let (statement, word) = read(&unit);
    let values = OriginalDiagnosticValues::for_module_function(
        &unit.ir_module,
        function,
        context.commands().facts(),
    )
    .expect("actual Logical diagnostic projection");
    let symbol = function.ssa.var_symbol("p").unwrap();
    let version = function.ssa.blocks[&statement.block].statements[statement.index].uses[&symbol];
    assert_eq!(
        function.sccp.values.get(&(symbol, version)),
        Some(&LatticeValue::Overdefined)
    );
    assert!(
        tcl_compiler::value_transfer::proven_word_value(
            function,
            statement,
            word,
            function.source_lexer_config()
        )
        .is_none()
    );
    assert_eq!(
        values.word_contents(statement, word).as_deref(),
        Some("literal.txt")
    );
    let tokens = function
        .cfg
        .source_tokens_at(statement.block, statement.index)
        .unwrap();
    assert_eq!(
        values.word_at(function.abs_span(tokens.argv[word])),
        Some((statement, word))
    );
    assert_eq!(
        function.sccp.values.get(&(symbol, version)),
        Some(&LatticeValue::Overdefined)
    );
}

#[test]
fn original_logical_diagnostic_contents_preserve_aliases_literal_names_and_read_versions() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let input = input(Arc::clone(&context));
    for (source, expected) in [
        (
            "interp alias {} store {} set; proc f {} {store p literal.txt; open $p}",
            "literal.txt",
        ),
        (
            "interp alias {} store {} set p; proc f {} {store literal.txt; open $p}",
            "literal.txt",
        ),
        (
            "proc f {} {set {$p} literal.txt; open ${$p}}",
            "literal.txt",
        ),
        (
            "proc f {} {set scalar(open literal.txt; open ${scalar(open}}",
            "literal.txt",
        ),
        (
            "proc f {} {set café literal.txt; open pre${café}post}",
            "preliteral.txtpost",
        ),
        (
            "proc f {} {set p FIRST; open $p; set p SECOND; open $p}",
            "FIRST",
        ),
    ] {
        let unit = unit(source, &input);
        let function = unit.function("::f").unwrap();
        let (statement, word) = read(&unit);
        let values = OriginalDiagnosticValues::for_module_function(
            &unit.ir_module,
            function,
            context.commands().facts(),
        )
        .unwrap();
        assert_eq!(
            values.word_contents(statement, word).as_deref(),
            Some(expected),
            "{source}"
        );
    }
    for source in [
        "proc f {p} {open $p}",
        "proc f {} {set p literal.txt; set p $unknown; open $p}",
        "proc set args {return CUSTOM}; proc f {} {set p literal.txt; open $p}",
        "proc f {} {set p FIRST; opaque [set p SECOND] $p}",
    ] {
        let unit = unit(source, &input);
        let function = unit.function("::f").unwrap();
        let (statement, word) = read(&unit);
        let values = OriginalDiagnosticValues::for_module_function(
            &unit.ir_module,
            function,
            context.commands().facts(),
        )
        .unwrap();
        assert!(values.word_contents(statement, word).is_none(), "{source}");
    }
}
