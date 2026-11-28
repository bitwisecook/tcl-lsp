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

#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op, Operand, bytecode_imm};
#[allow(unused_imports)]
use tcl_compiler::expr_ast::{BinOp, ExprNode, render_expr};
#[allow(unused_imports)]
use tcl_compiler::tcl_expr_eval::{Env, FoldPolicy, TclValue, eval_tcl_expr_with_math_bindings};
#[allow(unused_imports)]
use tcl_registry::expr_surface::{MathFunctionCallTarget, RuntimeExprSurface};
#[allow(unused_imports)]
use tcl_source::limits::MAX_EXPR_NODE_DEPTH;

use tcl_registry::CommandRegistry;

use tcl_compiler::expr_ast::UnaryOp;

/// Helper: collect opcodes from a context's instruction stream.
fn opcodes(ctx: &CodegenCtx) -> Vec<Op> {
    ctx.instructions.iter().map(|i| i.op).collect()
}

/// A literal expression node.
fn lit(text: &str) -> ExprNode {
    ExprNode::Literal {
        text: text.into(),
        start: 0,
        end: 0,
    }
}

/// A scalar variable expression node (non-constant — defeats const folding,
/// so operator opcodes are still emitted).
fn var(name: &str) -> ExprNode {
    ExprNode::Var {
        text: format!("${name}"),
        name: name.into(),
        start: 0,
        end: 0,
    }
}

/// `$x <op> $y`, whose variable operands keep the operator's opcode out of
/// the constant folder.
fn binary(op: BinOp) -> ExprNode {
    ExprNode::Binary {
        op,
        left: Box::new(var("x")),
        right: Box::new(var("y")),
    }
}

/// A context compiling *for* `dialect`, as `codegen_module` builds one from
/// the IR module's dialect.
fn ctx_for<'r>(
    registry: &'r CommandRegistry,
    dialect: &'static tcl_dialect::DialectProfile,
) -> CodegenCtx<'r> {
    let mut ctx = CodegenCtx::new(true, &["x", "y"], registry);
    ctx.dialect = Some(dialect);
    ctx
}

// The versioned `expr` operator surface.

/// The refusal shape: the whole expression is pushed as source text and
/// handed to `exprStk`, so the emulating VM's own
/// `RuntimeExprSurface::validate` raises C Tcl's diagnostic. Nothing is
/// specialised and nothing is folded.
fn assert_refused(ctx: &CodegenCtx, rendered: &str) {
    assert_eq!(opcodes(ctx), vec![Op::PUSH1, Op::EXPR_STK], "{rendered}");
    assert_eq!(ctx.literals.entries()[0], rendered);
}

// Literal.

#[test]
fn emit_literal() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Literal {
        text: "42".into(),
        start: 0,
        end: 2,
    };
    // A plain literal pushes its text but is reported as *not* canonical, so
    // a top-level `expr` result regenerates the number's string via
    // `tryCvtToNumeric` (`1e3` → `1000.0`). The push itself is the same.
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
}

#[test]
fn emit_literal_invalid_prefix() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Literal {
        text: "0o289".into(),
        start: 0,
        end: 5,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    // Invalid octal → push + exprStk for runtime error
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1, Op::EXPR_STK]);
}

#[test]
fn emit_literal_valid_hex() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Literal {
        text: "0xFF".into(),
        start: 0,
        end: 4,
    };
    let numeric = ctx.emit_expr(&node);
    // Not reported canonical: a top-level `expr {0xFF}` normalises to `255`
    // through `tryCvtToNumeric`.
    assert!(!numeric);
    // Valid hex → just push
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
}

/// A valid numeral goes into the literal pool as its **source spelling**,
/// never as a folded value — C's `CompileExprTree` `OT_LITERAL` case pushes
/// the spelling and lets the root's `tryCvtToNumeric` convert it. Verified
/// against tclsh 9.0:
///
/// ```text
/// % tcl::unsupported::disassemble script {expr {0xFF}}
///     (0) push1 0    # "0xFF"
///     (2) tryCvtToNumeric
/// ```
///
/// Folding here would agree on the answer and disagree on the bytecode.
/// Surrounding whitespace *is* trimmed (`expr { 42 }` pushes `"42"`).
#[test]
fn a_valid_numeral_is_pushed_as_its_spelling_not_its_value() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for (text, want) in [
        ("0xFF", "0xFF"),
        ("1e3", "1e3"),
        ("42", "42"),
        (" 42 ", "42"),
        ("0755", "0755"),
        ("NaN", "NaN"),
        ("99999999999999999999999", "99999999999999999999999"),
    ] {
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        assert!(!ctx.emit_expr(&lit(text)), "{text}: reported canonical");
        assert_eq!(opcodes(&ctx), vec![Op::PUSH1], "{text}: opcodes");
        assert_eq!(ctx.literals.entries()[0], want, "{text}: literal pool");
    }
}

/// `ExprNode::Literal` is not exclusively an expression operand, so a
/// non-numeral must be pushed verbatim rather than diagnosed.
///
/// `cfg_lower` models an exact-`switch` arm pattern as a `Literal` so the
/// `STR_EQ(subject, pattern)` condition stays foldable into a jump table,
/// and an arm pattern is an arbitrary string. Routing every non-numeral to
/// `exprStk` compiled `switch zz { a {puts a} default {puts def} }` into an
/// `expr` evaluation of the bareword `a`, which errors — caught by
/// `tcl-vm`'s `switch_glob_and_default`. Only text that *starts* like a
/// numeral can be a bad numeral; C's `ParseLexeme` draws the same line.
#[test]
fn a_non_numeral_literal_is_pushed_verbatim_not_diagnosed() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for text in ["a", "zz", "default", "some pattern", "", "x1"] {
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let numeric = ctx.emit_expr(&lit(text));
        assert_eq!(opcodes(&ctx), vec![Op::PUSH1], "{text:?}: opcodes");
        assert!(!numeric, "{text:?}: must not claim numeric");
        assert_eq!(ctx.literals.entries()[0], text, "{text:?}: literal pool");
    }
    // Sign-led words are words too, not numerals.
    for text in ["-foo", "+bar"] {
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.emit_expr(&lit(text));
        assert_eq!(opcodes(&ctx), vec![Op::PUSH1], "{text:?}");
    }
}

/// The *validity* of a numeral is release-dependent, and that is the one
/// thing codegen decides about it: a spelling its target release does not
/// have is a bareword, routed to `exprStk` for the runtime diagnosis.
#[test]
fn numeral_validity_follows_the_target_release() {
    crate::install_surfaces();
    use tcl_dialect::NumberSyntax;
    let registry = CommandRegistry::build_default();
    // (text, syntax, is a numeral here)
    for (text, numbers, valid) in [
        // `0o` arrived in 8.5, `0d` in 9.0, `_` in 9.0.
        ("0o17", NumberSyntax::Tcl84, false),
        ("0o17", NumberSyntax::Tcl85, true),
        ("0d99", NumberSyntax::Tcl85, false),
        ("0d99", NumberSyntax::Tcl90, true),
        ("1_000", NumberSyntax::Tcl85, false),
        ("1_000", NumberSyntax::Tcl90, true),
        // Bad digits for the radix are never a numeral.
        ("0o8", NumberSyntax::Tcl85, false),
        ("0o8", NumberSyntax::Tcl90, false),
        // A leading zero is octal up to 8.6 and decimal from 9.0, but it is
        // a numeral either way — only `tryCvtToNumeric` sees the difference.
        ("0755", NumberSyntax::Tcl85, true),
        ("0755", NumberSyntax::Tcl90, true),
    ] {
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        ctx.numbers = numbers;
        let numeric = ctx.emit_expr(&lit(text));
        let want = if valid {
            vec![Op::PUSH1]
        } else {
            vec![Op::PUSH1, Op::EXPR_STK]
        };
        assert_eq!(opcodes(&ctx), want, "{text} under {numbers:?}");
        assert_eq!(numeric, !valid, "{text} under {numbers:?}: canonical flag");
    }
}

// String.

#[test]
fn emit_string_quoted() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::String {
        text: "\"hello\"".into(),
        start: 0,
        end: 7,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
    // The literal should be "hello" (without quotes)
    assert_eq!(ctx.literals.entries()[0], "hello");
}

#[test]
fn emit_string_braced() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::String {
        text: "{world}".into(),
        start: 0,
        end: 7,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(ctx.literals.entries()[0], "world");
}

#[test]
fn emit_string_backslash_escape() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::String {
        text: "\"a\\nb\"".into(),
        start: 0,
        end: 6,
    };
    ctx.emit_expr(&node);
    assert_eq!(ctx.literals.entries()[0], "a\nb");
}

// Variable.

#[test]
fn emit_var_scalar() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    let node = ExprNode::Var {
        text: "$x".into(),
        name: "x".into(),
        start: 0,
        end: 2,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(opcodes(&ctx), vec![Op::LOAD_SCALAR1]);
}

#[test]
fn emit_var_array() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    let node = ExprNode::Var {
        text: "$arr(key)".into(),
        name: "arr".into(),
        start: 0,
        end: 9,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    // Should end with LOAD_ARRAY1
    assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_ARRAY1);
}

// Binary ops.

#[test]
fn emit_binary_add() {
    crate::install_surfaces();
    // A non-constant operand keeps the ADD opcode (constant folding of an
    // all-literal `1+2` is covered by `emit_binary_const_folds`).
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    let node = ExprNode::Binary {
        op: BinOp::Add,
        left: Box::new(var("x")),
        right: Box::new(lit("2")),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert_eq!(opcodes(&ctx), vec![Op::LOAD_SCALAR1, Op::PUSH1, Op::ADD]);
}

#[test]
fn emit_binary_const_folds() {
    crate::install_surfaces();
    // The selected modern C compiler pools the compound constant result.
    let registry = CommandRegistry::build_default();
    let mut ctx = ctx_for(
        &registry,
        tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
    );
    let node = ExprNode::Binary {
        op: BinOp::Add,
        left: Box::new(lit("1")),
        right: Box::new(lit("2")),
    };
    assert!(ctx.emit_expr(&node));
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
    assert_eq!(ctx.literals.entries()[0], "3");
}

#[test]
fn emit_irules_op_not_folded() {
    crate::install_surfaces();
    // iRules operators have no C-Tcl fold and must keep their opcode even
    // with constant operands.
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Binary {
        op: BinOp::Contains,
        left: Box::new(lit("ab")),
        right: Box::new(lit("a")),
    };
    ctx.emit_expr(&node);
    assert!(opcodes(&ctx).contains(&Op::IRULE_CONTAINS));
}

#[test]
fn emit_binary_streq() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Binary {
        op: BinOp::StrEq,
        left: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        }),
        right: Box::new(ExprNode::Literal {
            text: "2".into(),
            start: 5,
            end: 6,
        }),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1, Op::PUSH1, Op::STR_EQ]);
}

#[test]
fn emit_short_circuit_and() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    // A variable operand keeps the short-circuit codegen (a constant
    // `1 && 0` would fold to a single push).
    let node = ExprNode::Binary {
        op: BinOp::And,
        left: Box::new(var("a")),
        right: Box::new(var("b")),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    // Should contain JUMP_FALSE4 for short-circuit
    assert!(opcodes(&ctx).contains(&Op::JUMP_FALSE4));
    // Should push "1" and "0" for the result
    assert!(opcodes(&ctx).contains(&Op::JUMP4));
}

#[test]
fn emit_short_circuit_or() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Binary {
        op: BinOp::Or,
        left: Box::new(var("a")),
        right: Box::new(var("b")),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::JUMP_TRUE4));
}

#[test]
fn emit_binary_in() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Binary {
        op: BinOp::In,
        left: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        }),
        right: Box::new(ExprNode::Literal {
            text: "{1 2 3}".into(),
            start: 5,
            end: 12,
        }),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::LIST_IN));
}

// Unary ops.

#[test]
fn emit_unary_neg() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Unary {
        op: UnaryOp::Neg,
        operand: Box::new(var("x")),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::UMINUS));
}

#[test]
fn emit_unary_const_folds() {
    crate::install_surfaces();
    // `-5` and `~0` are constant → fold to a push.
    let registry = CommandRegistry::build_default();
    let mut ctx = ctx_for(
        &registry,
        tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
    );
    let node = ExprNode::Unary {
        op: UnaryOp::Neg,
        operand: Box::new(lit("5")),
    };
    assert!(ctx.emit_expr(&node));
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
    assert_eq!(ctx.literals.entries()[0], "-5");
}

#[test]
fn emit_unary_not() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Unary {
        op: UnaryOp::Not,
        operand: Box::new(var("x")),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::NOT));
}

#[test]
fn emit_unary_bitnot() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Unary {
        op: UnaryOp::BitNot,
        operand: Box::new(var("x")),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::BITNOT));
}

// Ternary.

#[test]
fn emit_ternary() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    let node = ExprNode::Ternary {
        condition: Box::new(ExprNode::Var {
            text: "$x".into(),
            name: "x".into(),
            start: 0,
            end: 2,
        }),
        true_branch: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 5,
            end: 6,
        }),
        false_branch: Box::new(ExprNode::Literal {
            text: "0".into(),
            start: 9,
            end: 10,
        }),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric); // ternary might be string
    let ops = opcodes(&ctx);
    // Pattern: load cond, JUMP_FALSE, true branch, JUMP, false branch
    assert!(ops.contains(&Op::LOAD_SCALAR1));
    assert!(ops.contains(&Op::JUMP_FALSE4));
    assert!(ops.contains(&Op::JUMP4));
}

// Raw.

#[test]
fn emit_raw_var_ref() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    let node = ExprNode::Raw {
        text: "${x}".into(),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(opcodes(&ctx), vec![Op::LOAD_SCALAR1]);
}

/// `$={a(1)}` is not a variable reference — it is literal text in every
/// supported release, so a `Raw` operand spelling it takes the generic
/// `exprStk` fallback rather than a braced-scalar marker's
/// `push name; loadStk`.
#[test]
fn emit_raw_dollar_equals_is_not_a_var_ref() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Raw {
        text: "$={a(1)}".into(),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1, Op::EXPR_STK]);
}

#[test]
fn emit_raw_unknown() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Raw {
        text: "some complex thing".into(),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    // Fallback: push + exprStk
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1, Op::EXPR_STK]);
}

// Call (math functions).

#[test]
fn emit_call_sin() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Call {
        function: "sin".into(),
        args: vec![ExprNode::Literal {
            text: "2.0".into(),
            start: 4,
            end: 7,
        }],
        start: 0,
        end: 8,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric); // function call — not guaranteed numeric
    let ops = opcodes(&ctx);
    // push "tcl::mathfunc::sin", push arg, invokeStk1 2
    assert_eq!(ops[0], Op::PUSH1); // function name
    assert_eq!(ops[1], Op::PUSH1); // arg
    assert_eq!(ops[2], Op::INVOKE_STK1);
    assert_eq!(ctx.instructions[2].operands[0], Operand::Imm(2));
    // Literal pool should contain "tcl::mathfunc::sin"
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|e| e == "tcl::mathfunc::sin")
    );
}

#[test]
fn emit_call_max_two_args() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Call {
        function: "max".into(),
        args: vec![
            ExprNode::Literal {
                text: "1".into(),
                start: 4,
                end: 5,
            },
            ExprNode::Literal {
                text: "2".into(),
                start: 7,
                end: 8,
            },
        ],
        start: 0,
        end: 9,
    };
    ctx.emit_expr(&node);
    // invokeStk1 with count 3 (function + 2 args)
    let invoke = ctx.instructions.last().unwrap();
    assert_eq!(invoke.op, Op::INVOKE_STK1);
    assert_eq!(invoke.operands[0], Operand::Imm(3));
}

// Command substitution.

/// A `[…]` operand is a word: the (non-verbatim) push *is* the substitution,
/// so the value it leaves is already the operand. No `exprStk` — that would
/// re-evaluate the command's result a second time as an expression.
#[test]
fn emit_command_pushes_the_word_without_re_evaluating_it() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Command {
        text: "[info exists x]".into(),
        start: 0,
        end: 16,
    };
    let numeric = ctx.emit_expr(&node);
    assert!(!numeric);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
}

// IRules operators.

#[test]
fn emit_irules_contains() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Binary {
        op: BinOp::Contains,
        left: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        }),
        right: Box::new(ExprNode::Literal {
            text: "2".into(),
            start: 12,
            end: 13,
        }),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::IRULE_CONTAINS));
}

#[test]
fn emit_irules_word_not() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    let node = ExprNode::Unary {
        op: UnaryOp::WordNot,
        operand: Box::new(ExprNode::Literal {
            text: "1".into(),
            start: 4,
            end: 5,
        }),
    };
    let numeric = ctx.emit_expr(&node);
    assert!(numeric);
    assert!(opcodes(&ctx).contains(&Op::IRULE_WORD_NOT));
}

// Nested expressions.

#[test]
fn emit_nested_binary() {
    crate::install_surfaces();
    // (1 + 2) * 3
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], &registry);
    // `(x + 2) * 3` — the var defeats whole-expression folding, so the
    // ADD and MULT opcodes are emitted (the constant `(1+2)*3` fold is
    // covered by `emit_nested_const_folds`).
    let node = ExprNode::Binary {
        op: BinOp::Mul,
        left: Box::new(ExprNode::Binary {
            op: BinOp::Add,
            left: Box::new(var("x")),
            right: Box::new(lit("2")),
        }),
        right: Box::new(lit("3")),
    };
    ctx.emit_expr(&node);
    let ops = opcodes(&ctx);
    assert!(ops.contains(&Op::ADD));
    assert!(ops.contains(&Op::MULT));
}

/// `emit_expr` / `emit_expr_binary`
/// recurse once per `ExprNode` operator-tree level, so both need a depth
/// cap. The Pratt parser caps *its* output at 256 levels, but
/// a tree built directly (as every unit test in this module does) is
/// unbounded, and empirically this walker overflowed the native stack
/// (SIGABRT) in the low thousands of levels on a 2 MiB thread
/// (`cargo test`'s per-test default). 3000 is comfortably past that crash
/// range and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that
/// emission returns at all. Uses nested `Ternary` (never constant-
/// foldable) so this exercises `emit_expr`'s *own* recursion in
/// isolation, not the separate whole-subtree const-fold walk.
#[test]
fn deeply_nested_expr_emission_survives() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    let mut node = lit("0");
    for _ in 0..3000 {
        node = ExprNode::Ternary {
            condition: Box::new(var("x")),
            true_branch: Box::new(node),
            false_branch: Box::new(lit("0")),
        };
    }
    // Returns without overflowing the native stack.
    let _ = ctx.emit_expr(&node);
}

/// Companion to `deeply_nested_expr_emission_survives`: a moderately
/// nested tree (well under `MAX_EXPR_NODE_DEPTH`) must emit exactly the
/// same bytecode as before — the cap changes nothing for realistic
/// input. A 100-deep nested `-` chain still emits 100 `UMINUS` ops.
#[test]
fn moderate_depth_expr_emission_unchanged() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], &registry);
    let mut node = var("x");
    for _ in 0..100 {
        node = ExprNode::Unary {
            op: UnaryOp::Neg,
            operand: Box::new(node),
        };
    }
    ctx.emit_expr(&node);
    let uminus = opcodes(&ctx).iter().filter(|&&op| op == Op::UMINUS).count();
    assert_eq!(uminus, 100);
}

#[test]
fn emit_nested_const_folds() {
    crate::install_surfaces();
    // `(1 + 2) * 3` is fully constant → folds to push "9".
    let registry = CommandRegistry::build_default();
    let mut ctx = ctx_for(
        &registry,
        tcl_dialect::DialectProfile::find("tcl9.0").unwrap(),
    );
    let node = ExprNode::Binary {
        op: BinOp::Mul,
        left: Box::new(ExprNode::Binary {
            op: BinOp::Add,
            left: Box::new(lit("1")),
            right: Box::new(lit("2")),
        }),
        right: Box::new(lit("3")),
    };
    ctx.emit_expr(&node);
    assert_eq!(opcodes(&ctx), vec![Op::PUSH1]);
    assert_eq!(ctx.literals.entries()[0], "9");
}

#[test]
fn constant_pooling_requires_the_selected_native_compiler_recipe() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let node = ExprNode::Binary {
        op: BinOp::Add,
        left: Box::new(lit("2")),
        right: Box::new(lit("2")),
    };
    for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let profile = tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile();
        let mut ctx = ctx_for(&registry, profile);
        ctx.emit_expr(&node);
        if ["tcl8.4", "jim"].contains(&dialect) {
            assert!(opcodes(&ctx).contains(&Op::ADD), "{dialect}");
            assert!(ctx.literals.entries().iter().all(|literal| literal != "4"));
        } else {
            assert_eq!(opcodes(&ctx), vec![Op::PUSH1], "{dialect}");
            assert_eq!(ctx.literals.entries()[0], "4", "{dialect}");
        }
    }
    let mut unknown = CodegenCtx::new(false, &[], &registry);
    unknown.emit_expr(&node);
    assert!(opcodes(&unknown).contains(&Op::ADD));
}

/// Operators whose *release* floor the compile target must respect.
///
/// Verified against the C sources: 8.4's `operatorTable`
/// (`tmp/tcl8.4.20/generic/tclCompExpr.c:112-136`) has `eq`/`ne` and
/// neither `**` nor `in`/`ni`; `EXPON` and `INST_LIST_IN` arrive with
/// 8.5's rewritten parser (`tmp/tcl8.5.19/generic/tclCompExpr.c:260,417`,
/// TIP 123/201); `STR_LT` and its three companions arrive in 9.0
/// (`tmp/tcl9.0.4/generic/tclCompExpr.c:273,413`, TIP 461) and are absent
/// from 8.6's table. The registry's own tables say the same
/// (`BinOp::expr_grammar_min_version`,
/// `tcl_dialect::EXPR_WORD_OPERATORS`), which is what the gate reads.
#[test]
fn expr_operators_are_specialised_only_from_their_release_floor() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    // (operator, rendered form, the newest release that lacks it, the
    // oldest that has it, the opcode that release specialises it to).
    let vectors = [
        (BinOp::Pow, "$x ** $y", "tcl8.4", "tcl8.5", Op::EXPON),
        (BinOp::In, "$x in $y", "tcl8.4", "tcl8.5", Op::LIST_IN),
        (BinOp::Ni, "$x ni $y", "tcl8.4", "tcl8.5", Op::LIST_NOT_IN),
        (BinOp::StrLt, "$x lt $y", "tcl8.6", "tcl9.0", Op::STR_LT),
        (BinOp::StrLe, "$x le $y", "tcl8.6", "tcl9.0", Op::STR_LE),
        (BinOp::StrGt, "$x gt $y", "tcl8.6", "tcl9.0", Op::STR_GT),
        (BinOp::StrGe, "$x ge $y", "tcl8.6", "tcl9.0", Op::STR_GE),
    ];
    for (op, rendered, before, since, opcode) in vectors {
        // FN: before the floor the operator is not specialised.
        let mut old = ctx_for(
            &registry,
            tcl_registry::model::ingress::resolve_environment(before).analyser_profile(),
        );
        old.emit_expr(&binary(op));
        assert_refused(&old, rendered);

        // TP: from the floor it compiles to its own opcode.
        let mut modern = ctx_for(
            &registry,
            tcl_registry::model::ingress::resolve_environment(since).analyser_profile(),
        );
        modern.emit_expr(&binary(op));
        assert_eq!(
            opcodes(&modern),
            vec![Op::LOAD_SCALAR1, Op::LOAD_SCALAR1, opcode],
            "{rendered} at {since}"
        );
    }

    // TN: `eq`/`ne` are in 8.4's operator table, so the gate must not
    // sweep them up with the operators that are not.
    for (op, opcode) in [(BinOp::StrEq, Op::STR_EQ), (BinOp::StrNe, Op::STR_NEQ)] {
        let mut ctx = ctx_for(
            &registry,
            tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
        );
        ctx.emit_expr(&binary(op));
        assert_eq!(
            opcodes(&ctx),
            vec![Op::LOAD_SCALAR1, Op::LOAD_SCALAR1, opcode]
        );
    }

    // FP guard: a dialect-less compile keeps the permissive surface, so
    // every Tcl operator still compiles inline.
    let mut plain = CodegenCtx::new(true, &["x", "y"], &registry);
    plain.emit_expr(&binary(BinOp::Pow));
    assert_eq!(
        opcodes(&plain),
        vec![Op::LOAD_SCALAR1, Op::LOAD_SCALAR1, Op::EXPON]
    );
}

/// The constant folder runs before the operand walk, so the gate has to
/// sit in front of it: `expr {2 ** 3}` compiled for 8.4 folded to a push
/// of `8` — a valid answer from an operator the release cannot parse.
#[test]
fn a_pre_floor_operator_is_not_constant_folded_either() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let node = ExprNode::Binary {
        op: BinOp::Pow,
        left: Box::new(lit("2")),
        right: Box::new(lit("3")),
    };

    let mut old = ctx_for(
        &registry,
        tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile(),
    );
    old.emit_expr(&node);
    assert_refused(&old, "2 ** 3");

    let mut modern = ctx_for(
        &registry,
        tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile(),
    );
    modern.emit_expr(&node);
    assert_eq!(opcodes(&modern), vec![Op::PUSH1]);
    assert_eq!(modern.literals.entries()[0], "8");
}

/// The other axis: the iRules word operators are gated by dialect
/// *identity*, not by a version floor, and iRules is a Tcl 8.4 runtime —
/// so a release-only gate would either lose them or admit 8.5 operators
/// alongside them.
#[test]
fn irules_word_operators_need_the_irules_dialect() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let contains = ExprNode::Binary {
        op: BinOp::Contains,
        left: Box::new(var("x")),
        right: Box::new(var("y")),
    };

    // TP: available under the dialect that defines them.
    let mut irules = ctx_for(&registry, tcl_dialect::DialectProfile::irules());
    irules.emit_expr(&contains);
    assert!(opcodes(&irules).contains(&Op::IRULE_CONTAINS));

    // FN: not part of any plain-Tcl release's grammar.
    let mut plain = ctx_for(
        &registry,
        tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
    );
    plain.emit_expr(&contains);
    assert_refused(&plain, "$x contains $y");

    // TN: iRules is an 8.4 runtime, so the 8.5 membership operator is
    // absent there too.
    let mut membership = ctx_for(&registry, tcl_dialect::DialectProfile::irules());
    membership.emit_expr(&binary(BinOp::In));
    assert_refused(&membership, "$x in $y");

    // FP guard: a compile that named no dialect abstains rather than
    // answering from the permissive `tcl` profile, whose `ALL_TCL` mask
    // would reject the iRules bit it never had an opinion about.
    let mut unnamed = CodegenCtx::new(true, &["x", "y"], &registry);
    unnamed.emit_expr(&contains);
    assert!(opcodes(&unnamed).contains(&Op::IRULE_CONTAINS));
}
