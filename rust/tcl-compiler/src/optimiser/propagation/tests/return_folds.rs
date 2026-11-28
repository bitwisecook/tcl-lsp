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

//! Folding the operand of a `return`: the replacement word, constant variables, expressions and the bindings that withdraw the fold.

use super::*;

#[test]
fn return_literal_replacement_keeps_original_head_and_result_word_owner() {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = crate::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let registry = context.commands();
    for (source, expected) in [
        ("::return $result", "::return {Hello World}"),
        ("return [::expr {2 + 3}]", "return {Hello World}"),
    ] {
        let mut lowerer = crate::lowering::Lowerer::with_config(registry, config)
            .with_resolved_analysis_input(input.clone());
        lowerer.lower(source);
        let module = lowerer.finish_module(source);
        let statement = module.top_level.statements.last().unwrap();
        assert!(matches!(
            statement,
            Statement::Return {
                value_word: Some(_),
                ..
            }
        ));
        let tokens = module
            .top_level
            .retained_source_tokens_for_statement(statement)
            .unwrap();
        let mut ctx = PassContext::new(source, InterproceduralAnalysis::default());
        ctx.registry = Some(registry);
        ctx.ir_module = Some(&module);
        let (span, replacement) =
            original_return_value_replacement(&ctx, statement, tokens, "Hello World").unwrap();
        assert_eq!(
            span,
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap())
        );
        assert_eq!(replacement, expected);
        ctx.source = "return foreign";
        assert!(
            original_return_value_replacement(&ctx, statement, tokens, "Hello World").is_none()
        );
    }
}

#[test]
fn return_source_word_constructor_keeps_head_and_rejects_multiple_words() {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = crate::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let registry = context.commands();
    for (source, expected) in [
        ("::return $result", "::return [::expr {$x}]"),
        ("return [::expr {2 + 3}]", "return [::expr {$x}]"),
    ] {
        let mut lowerer = crate::lowering::Lowerer::with_config(registry, config)
            .with_resolved_analysis_input(input.clone());
        lowerer.lower(source);
        let module = lowerer.finish_module(source);
        let statement = module.top_level.statements.last().unwrap();
        assert!(matches!(
            statement,
            Statement::Return {
                value_word: Some(_),
                ..
            }
        ));
        let tokens = module
            .top_level
            .retained_source_tokens_for_statement(statement)
            .unwrap();
        let mut ctx = PassContext::new(source, InterproceduralAnalysis::default());
        ctx.registry = Some(registry);
        ctx.ir_module = Some(&module);
        let (span, replacement) =
            original_return_word_replacement(&ctx, statement, tokens, "[::expr {$x}]").unwrap();
        assert_eq!(
            span,
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap())
        );
        assert_eq!(replacement, expected);
        assert!(
            original_return_word_replacement(&ctx, statement, tokens, "[::expr {$x}]; unwanted")
                .is_none()
        );
        assert!(
            original_return_word_replacement(&ctx, statement, tokens, "{*}[::expr {$x}]").is_none()
        );
        ctx.source = "return foreign";
        assert!(
            original_return_word_replacement(&ctx, statement, tokens, "[::expr {$x}]").is_none()
        );
    }
}
