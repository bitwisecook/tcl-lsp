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

//! Moved from `rust/tcl-compiler/src/lowering/tests/dialect_grammar.rs` (item 264a, package P08).

//! Lexical rules that come from the dialect or release: brace continuation, list words, array-index masks and expression sugar.

use super::*;

/// Regression (JimTcl/iRules dialect drift): every re-lex of a *body*
/// this lowering performs takes its grammar from the document's own
/// [`tcl_lexer::LexerConfig`], not the Tcl 9.x default.
///
/// `body_has_dynamic_barrier` re-segments a braced body to find a nested
/// dynamic `eval`/`uplevel`.  Under `f5-irules` the lexer treats `}{` as a
/// word separator, so `foo {a}{eval $x}` is **three** words and its third
/// is a braced script containing a dynamic `eval`; under the default
/// grammar the two braces weld into one compound word whose text is
/// `aeval $x`, whose head `aeval` is nobody's barrier.  Before the config
/// was threaded, the iRules document was re-segmented under Tcl rules and
/// the barrier was missed — the outer `eval` relaxed to inline IR that
/// runs a still-dynamic inner `eval`.
#[test]
fn body_relex_follows_the_document_dialect_not_the_default() {
    crate::install_surfaces();
    let irules = tcl_dialect::DialectProfile::irules();
    let irules_config = tcl_lexer::LexerConfig::from_grammar(irules.grammar);
    let registry = tcl_registry::model::ingress::static_context_for_profile(irules).commands();

    // End to end: the same fact decides whether the outer `eval` relaxes
    // to an inline `Block` or stays a runtime `Barrier`.
    let source = "eval {foo {a}{eval $x}}";
    let irules_module = lower_to_ir_with_config(source, registry.facts(), irules_config);
    assert_eq!(irules_module.top_level.statements.len(), 1);
    assert_runtime_opaque_call(&irules_module.top_level.statements[0], registry, "eval");

    // Under the default grammar the weld makes `{a}{eval $x}` a *single*
    // word, and that word is not valid Tcl — C answers `extra characters
    // after close-brace` for this very body, on 8.6 and 9.0 alike. So the
    // relaxation is declined here too, by the parse gate rather than the
    // barrier gate (#1829): inlining would lower the malformed text with
    // the lenient lowering and give it a meaning C never gives it.
    let tcl_module =
        lower_to_ir_with_config(source, registry.facts(), tcl_lexer::LexerConfig::default());
    assert!(
        matches!(
            tcl_module.top_level.statements.as_slice(),
            [Statement::Barrier { .. }]
        ),
        "a body that does not parse keeps the runtime barrier: {:?}",
        tcl_module.top_level.statements
    );

    // Positive control: the relaxation is still alive. A body with no
    // nested barrier that *does* parse must still reach the inline Block,
    // so neither assertion above can pass merely because relaxation
    // stopped happening at all.
    let relaxable = lower_to_ir_with_config(
        "eval {foo a b}",
        registry.facts(),
        tcl_lexer::LexerConfig::default(),
    );
    assert!(
        matches!(
            relaxable.top_level.statements.as_slice(),
            [Statement::Block { .. }]
        ),
        "a parsing, barrier-free body still relaxes to a Block: {:?}",
        relaxable.top_level.statements
    );
}

/// `JimTcl`'s `$(…)` lowers as the expression it is, end to end from the
/// lexer: `set x $($a*2)` becomes the `AssignExpr` a `[expr {$a*2}]`
/// value produces, with the body anchored two bytes past the `$(` so
/// expression diagnostics land on the right source; `return $($a+1)`
/// carries its expression the same way.
#[test]
fn jim_expr_sugar_lowers_as_an_anchored_expression() {
    crate::install_surfaces();
    let jim = tcl_registry::model::resolve_environment("jim").unit_profile();
    let registry = tcl_registry::model::ingress::static_context_for_profile(jim).commands();
    let config = tcl_lexer::LexerConfig::from_grammar(jim.grammar);
    let module =
        lower_to_ir_with_config("set x $($a*2)\nreturn $($a+1)\n", registry.facts(), config);
    let statements = module.top_level.statements.as_slice();
    match statements {
        [
            Statement::AssignExpr {
                name,
                expr,
                expr_base,
                command_binding,
                ..
            },
            Statement::Return {
                expr: return_expr, ..
            },
        ] => {
            assert_eq!(name, "x");
            let rendered = format!("{expr:?}");
            assert!(rendered.contains('a'), "operand missing from {rendered}");
            // `set x ` is six bytes, `$(` two more: the body starts at 8.
            assert_eq!(*expr_base, Some(8), "the sugar body's absolute anchor");
            assert!(
                command_binding.is_none(),
                "Jim expression syntax must not manufacture an expr command binding"
            );
            assert!(return_expr.is_some(), "return $(…) carries its expression");
        }
        other => panic!("expected AssignExpr + Return; got {other:?}"),
    }
}
