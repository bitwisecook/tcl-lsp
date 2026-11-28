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
use tcl_codegen::codegen::values::is_qualified;
#[allow(unused_imports)]
use tcl_codegen::codegen::{CodegenCtx, Op};
#[allow(unused_imports)]
use tcl_compiler::command_binding::ExecutedScriptWords;
#[allow(unused_imports)]
use tcl_compiler::expr_ast::{BinOp, ExprNode};
#[allow(unused_imports)]
use tcl_lexer::Span;

use tcl_codegen::codegen::Operand;
use tcl_compiler::cfg::Block;
use tcl_compiler::cfg::Function as CfgFunction;
use tcl_compiler::ir::Statement;
use tcl_registry::CommandRegistry;
use tcl_registry::Traits;

#[test]
fn original_try_handler_argument_emission_keeps_the_child_source_scope() {
    crate::install_surfaces();
    // A `try` handler's commands keep their own literal values: the
    // counted NUL of `"A\u0000B"` is stored through a compiled local.
    use crate::compiled::{has_literal, ops, proc_body};
    let body = proc_body(
        "tcl8.6",
        "",
        "try {set parent READY} on error {message options} {\nset result \"A\\u0000B\"\n}",
    );
    assert!(
        has_literal(&body, b"A\xc0\x80B"),
        "{:?}",
        body.literals.entries()
    );
    assert!(
        ops(&body)
            .iter()
            .any(|op| matches!(op, Op::STORE_SCALAR1 | Op::STORE_SCALAR4))
    );
}

#[test]
fn inline_body_instructions_keep_the_inner_command_source_and_restore_the_parent() {
    crate::install_surfaces();
    // An inline `catch` body's instructions carry the inner command's own
    // source span and line, not the enclosing `catch`.
    let source = "catch {\nset value READY\nerror BODY\n}";
    let top = crate::compiled::vm_top("tcl8.6", source);
    let failures = top
        .instructions
        .iter()
        .filter(|instruction| {
            matches!(instruction.op, Op::RETURN_IMM | Op::INVOKE_STK1)
                && instruction.source_cmd_text.bytes() == b"error BODY"
        })
        .collect::<Vec<_>>();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].source_span, Some(Span::new(24, 34)));
    assert_eq!(failures[0].source_line, 3);
    assert!(top.instructions.iter().any(|instruction| {
        instruction.source_cmd_text.bytes() == b"set value READY"
            && instruction.source_span == Some(Span::new(8, 23))
            && instruction.source_line == 2
    }));
}

#[test]
fn dictionary_iterations_close_the_same_indexed_search_on_both_exits() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for map in [false, true] {
        let mut ctx = CodegenCtx::new(true, &["d"], &registry);
        let emitted = if map {
            ctx.emit_dict_map("k v", "$d", "set result $v")
        } else {
            ctx.emit_dict_for("k v", "$d", "set result $v")
        };
        assert!(emitted);
        let ctx = ctx.into_function_asm(String::new());
        let begin = ctx
            .instructions
            .iter()
            .find(|instruction| instruction.op == Op::BEGIN_CATCH4)
            .unwrap();
        assert!(
            begin
                .catch_target
                .as_ref()
                .is_some_and(|label| ctx.labels.contains_key(label))
        );
        let slot = ctx
            .instructions
            .iter()
            .find(|instruction| instruction.op == Op::DICT_FIRST)
            .unwrap()
            .operands[0]
            .clone();
        assert_eq!(
            ctx.instructions
                .iter()
                .filter(|instruction| {
                    instruction.op == Op::UNSET_SCALAR
                        && instruction.operands == [Operand::Imm(0), slot.clone()]
                })
                .count(),
            2
        );
        assert_eq!(
            ctx.instructions
                .iter()
                .filter(|instruction| instruction.op == Op::END_CATCH)
                .count(),
            2
        );
    }
}

#[test]
fn dictionary_bodies_keep_abrupt_completions_in_their_original_activation() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for body in ["error BODY", "break", "continue", "return BODY"] {
        for map in [false, true] {
            let mut ctx = CodegenCtx::new(true, &["d"], &registry);
            assert!(if map {
                ctx.emit_dict_map("k v", "$d", body)
            } else {
                ctx.emit_dict_for("k v", "$d", body)
            });
            assert!(
                ctx.instructions
                    .iter()
                    .all(|instruction| instruction.op != Op::EVAL_STK)
            );
            assert!(
                ctx.instructions
                    .iter()
                    .any(|instruction| instruction.op == Op::DICT_FIRST)
            );
            assert!(
                ctx.instructions
                    .iter()
                    .any(|instruction| instruction.op == Op::RETURN_STK)
            );
        }
        for with in [false, true] {
            let mut ctx = CodegenCtx::new(true, &["d"], &registry);
            assert!(if with {
                ctx.emit_dict_with("d", body)
            } else {
                ctx.emit_dict_update(&["d".into(), "k".into(), "v".into(), body.into()])
            });
            let ctx = ctx.into_function_asm(String::new());
            assert!(
                ctx.instructions
                    .iter()
                    .all(|instruction| instruction.op != Op::EVAL_STK)
            );
            let protected = ctx
                .instructions
                .iter()
                .find(|i| i.op == Op::BEGIN_CATCH4)
                .unwrap();
            assert!(
                protected
                    .catch_target
                    .as_ref()
                    .is_some_and(|label| ctx.labels.contains_key(label))
            );
            assert_eq!(
                ctx.instructions
                    .iter()
                    .filter(|i| i.op
                        == if with {
                            Op::DICT_RECOMBINE_IMM
                        } else {
                            Op::DICT_UPDATE_END
                        })
                    .count(),
                2
            );
            assert!(ctx.instructions.iter().any(|i| i.op == Op::RETURN_STK));
        }
    }
}

/// The catch-body `expr` re-parse follows the compile's dialect, and its
/// operator set follows the target release: `catch {expr {2 ** 3}}`
/// compiled for 8.4 must not fold to a push of `8` and report success,
/// since the same source evaluated through `exprStk` is rejected as C Tcl
/// 8.4 rejects it.
#[test]
fn catch_body_expr_follows_the_compile_target_release() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();

    let mut old = CodegenCtx::new(true, &[], &registry);
    old.dialect =
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.4").analyser_profile());
    old.emit_catch_body("expr {2 ** 3}");
    let ops: Vec<Op> = old.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::EXPR_STK), "{ops:?}");
    assert!(old.literals.entries().iter().any(|l| l == "2 ** 3"));

    let mut modern = CodegenCtx::new(true, &[], &registry);
    modern.dialect =
        Some(tcl_registry::model::ingress::resolve_environment("tcl8.5").analyser_profile());
    modern.emit_catch_body("expr {2 ** 3}");
    let ops: Vec<Op> = modern.instructions.iter().map(|i| i.op).collect();
    assert!(!ops.contains(&Op::EXPR_STK), "{ops:?}");
    assert!(modern.literals.entries().iter().any(|l| l == "8"));
}

/// A catch body is a fresh script parse. Its `{*}` marker must reach the
/// expansion-aware command emitter instead of becoming a literal `*`
/// argument beside the value to expand.
#[test]
fn catch_body_preserves_argument_expansion() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["args"], &registry);
    ctx.dialect =
        Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile());

    ctx.emit_catch_body("Configure {*}$args");

    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::EXPAND_START), "{ops:?}");
    assert!(ops.contains(&Op::EXPAND_STKTOP), "{ops:?}");
    assert!(ops.contains(&Op::INVOKE_EXPANDED), "{ops:?}");
    assert!(!ops.contains(&Op::INVOKE_STK1), "{ops:?}");
    assert!(
        ctx.literals.entries().iter().all(|literal| literal != "*"),
        "the expansion marker must not enter argv: {:?}",
        ctx.literals.entries()
    );
}

#[test]
fn catch_inline_emits_begin_end_catch() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_inline("set x 1", Some("result"), None);
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::BEGIN_CATCH4));
    assert!(ops.contains(&Op::END_CATCH));
}

#[test]
fn inline_catch_ignores_a_trailing_unseen_call_marker() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    let mut cfg = CfgFunction::new("::p", "entry_0");
    let body = cfg.intern_block("catch_body_1");
    cfg.blocks.insert(
        body,
        Block {
            name: "catch_body_1".into(),
            statements: vec![
                Statement::Call {
                    span: tcl_lexer::Span::new(0, 0),
                    command: "puts".into(),
                    canonical_command: None,
                    args: vec!["body".into()],
                    defs: vec![],
                    reads: vec![],
                    reads_own_defs: false,
                    safe_on_uninit: false,
                    tokens: None,
                    foreach_groups: None,
                },
                Statement::unseen_call_marker(tcl_lexer::Span::new(0, 0)),
            ],
            terminator: None,
        },
    );

    ctx.emit_catch_region_inline(&cfg, "catch_body_1", None, None);

    assert_eq!(
        ctx.cmd_index, 2,
        "only the catch wrapper and body are source commands"
    );
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::END_CATCH),
        "the real final command still supplies the catch result",
    );
}

#[test]
fn catch_inline_incomplete_body_uses_the_shared_parse_failure() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_inline("set x {", Some("result"), None);
    let ctx = ctx.into_function_asm(String::new());

    let ops: Vec<Op> = ctx
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect();
    assert!(ops.contains(&Op::SYNTAX), "{ops:?}");
    assert!(!ops.contains(&Op::EVAL_STK), "{ops:?}");
    let begin = ctx
        .instructions
        .iter()
        .find(|i| i.op == Op::BEGIN_CATCH4)
        .unwrap();
    assert!(
        begin
            .catch_target
            .as_ref()
            .is_some_and(|label| ctx.labels.contains_key(label))
    );
}

#[test]
fn catch_inline_runs_complete_prefix_before_fatal_command_tail() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_inline("incr side; set x \"", Some("result"), None);

    let ops: Vec<Op> = ctx
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect();
    let prefix_invoke = ops
        .iter()
        .position(|op| matches!(op, Op::INVOKE_STK1 | Op::INVOKE_STK4))
        .expect("complete prefix command is emitted");
    let tail_failure = ops
        .iter()
        .position(|op| *op == Op::SYNTAX)
        .expect("malformed tail uses the original script parse failure");
    assert!(prefix_invoke < tail_failure, "{ops:?}");
    assert!(!ops.contains(&Op::EVAL_STK), "{ops:?}");
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "missing \""),
        "the exact reached parser message is retained: {:?}",
        ctx.literals.entries()
    );
    assert!(
        ctx.literals
            .entries()
            .iter()
            .all(|literal| literal != "incr side; set x \""),
        "the complete prefix must not be replayed: {:?}",
        ctx.literals.entries()
    );
}

#[test]
fn nested_try_multicommand_phases_keep_live_ranges_and_boundaries() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.dialect =
        Some(tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile());
    let normal = ctx.fresh_label("normal");

    ctx.emit_try_on_error_inline(
        "try",
        &[
            ("set x ok; error boom-$x".into(), true),
            ("on".into(), false),
            ("error".into(), false),
            ("message".into(), false),
            (
                "set suffix handled; set message $message/$suffix".into(),
                true,
            ),
        ],
        &normal,
    );
    ctx.place_label(&normal);

    let begin_ranges: Vec<_> = ctx
        .instructions
        .iter()
        .filter(|instruction| instruction.op == Op::BEGIN_CATCH4)
        .collect();
    assert_eq!(begin_ranges.len(), 2);
    assert!(
        begin_ranges
            .iter()
            .all(|instruction| instruction.catch_target.is_some()),
        "both try phases need live VM exception targets: {begin_ranges:?}"
    );
    assert!(
        ctx.literals.entries().iter().all(|literal| literal != ";"),
        "phase separators must not become arguments: {:?}",
        ctx.literals.entries()
    );
    assert!(
        ctx.instructions
            .iter()
            .filter(|instruction| instruction.op == Op::POP)
            .count()
            >= 2,
        "each phase must discard its non-final command result"
    );
}

#[test]
fn nested_try_binds_both_typed_handler_variables() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    let normal = ctx.fresh_label("normal");

    ctx.emit_try_on_error_inline(
        "try",
        &[
            ("error boom".into(), true),
            ("on".into(), false),
            ("error".into(), false),
            ("message options".into(), true),
            ("list $message [dict get $options -code]".into(), true),
        ],
        &normal,
    );

    let lvt = ctx.lvt.entries();
    assert!(lvt.iter().any(|name| name == "message"), "{lvt:?}");
    assert!(lvt.iter().any(|name| name == "options"), "{lvt:?}");
    assert!(
        ctx.instructions
            .iter()
            .filter(|instruction| instruction.op == Op::STORE_SCALAR1)
            .count()
            >= 4,
        "result/options temps and both handler bindings must be stored"
    );
}

#[test]
fn nested_try_receiver_name_data_retains_generic_output_protocol() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for variable_list in [
        "{} options",
        "message {}",
        "{$literal} options",
        "{arr(key)} options",
    ] {
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let body = format!("try {{error boom}} on error {{{variable_list}}} {{set handled yes}}");
        assert!(ctx.emit_catch_inline(&body, Some("result"), None));
        let ops: Vec<_> = ctx
            .instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect();
        assert_eq!(
            ops.iter().filter(|&&op| op == Op::BEGIN_CATCH4).count(),
            1,
            "only the outer catch can specialise: {variable_list}: {ops:?}"
        );
        assert!(ops.contains(&Op::INVOKE_STK1), "{variable_list}: {ops:?}");
        assert!(
            ctx.literals
                .entries()
                .iter()
                .any(|literal| literal == variable_list),
            "original receiver list must reach runtime: {:?}",
            ctx.literals.entries()
        );
        assert!(
            !ctx.lvt
                .entries()
                .iter()
                .any(|name| name == "options" || name == "message"),
            "declined handler outputs must not acquire local slots: {:?}",
            ctx.lvt.entries()
        );
    }
}

#[test]
fn nested_try_declines_unbraced_dynamic_phase_words() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);

    ctx.emit_catch_inline(
        "try $body on error {message options} $handler",
        Some("result"),
        None,
    );

    let ops: Vec<Op> = ctx
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect();
    assert_eq!(
        ops.iter().filter(|&&op| op == Op::BEGIN_CATCH4).count(),
        1,
        "only the outer catch may specialise a dynamic try: {ops:?}"
    );
    assert!(
        ops.contains(&Op::INVOKE_STK1),
        "generic try invoke: {ops:?}"
    );
    assert!(
        !ctx.lvt.entries().iter().any(|name| name == "message"),
        "a declined handler must not allocate specialised bindings"
    );
}

#[test]
fn catch_inline_stores_result_var() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_inline("set x 1", Some("res"), None);
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::STORE_SCALAR1));
}

#[test]
fn catch_inline_with_options_declines_without_selection() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    assert!(!ctx.emit_catch_inline("set x 1", Some("res"), Some("opts")));
    assert_eq!(ctx.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert_eq!(ctx.lvt.entries(), [] as [tcl_runtime_api::NameBytes; 0]);
}

#[test]
fn catch_return_simple() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_return(&[("hello".into(), false)]);
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::RETURN_IMM));
}

#[test]
fn catch_return_with_code() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_return(&[
        ("-code".into(), false),
        ("error".into(), false),
        ("oops".into(), false),
    ]);
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::RETURN_IMM));
}

#[test]
fn catch_error_emits_return_imm() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_error("error", "error oops", &[("oops".into(), false)]);
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::RETURN_IMM));
}

// Registry drift: catch-body classifications.

/// The registry's `NEEDS_START_CMD` set must equal the set pinned here,
/// so a stamping change is a conscious decision rather than a silent
/// bytecode change.
#[test]
fn needs_start_cmd_trait_matches_previous_hardcoded_set() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut got = registry.commands_with_trait(Traits::NEEDS_START_CMD);
    got.sort_unstable();
    assert_eq!(got, ["break", "continue", "error", "expr", "return"]);
}

#[test]
fn catch_body_break_emits_break_op() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_body("break");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::BREAK), "expected BREAK, got {ops:?}");
    assert!(
        ops.contains(&Op::START_CMD),
        "break needs a startCommand wrap, got {ops:?}"
    );
}

/// `::error` names the global builtin, which C compiles as it compiles
/// `error` (`TclCompileErrorCmd`).
#[test]
fn catch_body_qualified_error_compiles_as_error() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let qualified = {
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_body("::error boom");
        ctx.instructions.iter().map(|i| i.op).collect::<Vec<Op>>()
    };
    let bare = {
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        ctx.emit_catch_body("error boom");
        ctx.instructions.iter().map(|i| i.op).collect::<Vec<Op>>()
    };
    assert_eq!(qualified, bare);
}

/// `throw` carries `CATCHABLE_THROW` like `error`, but its first
/// argument is the error-code *type*, not the message — it has no
/// `Error` inline hook, so a catch body must keep the generic
/// invoke for it (guarding the throw ≠ error distinction).
#[test]
fn catch_body_throw_stays_generic() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], &registry);
    ctx.emit_catch_body("throw {A B} boom");
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(!ops.contains(&Op::RETURN_IMM), "no inline throw: {ops:?}");
    assert!(ops.contains(&Op::INVOKE_STK1), "generic invoke: {ops:?}");
}
