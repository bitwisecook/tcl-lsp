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

use tcl_codegen::codegen::{CodegenCtx, Op, Operand};

use tcl_registry::CommandRegistry;

#[allow(clippy::unnecessary_wraps)] // test callback follows ConstFoldFn
fn owned_list_fold(args: &[&str]) -> Option<String> {
    Some(format!("owned:{}", args.join(",")))
}

/// Emit `value` through the public value emitter and report whether it was
/// folded: a fold is the pushed constant (with, in a procedure, its replay
/// boundary, and for a dict its verification), never an invoke or an inline
/// command bytecode.
fn folds(ctx: &mut CodegenCtx, value: &str) -> bool {
    let before = ctx.instructions.len();
    ctx.emit_value(value, true);
    let emitted = &ctx.instructions[before..];
    emitted
        .iter()
        .any(|instruction| matches!(instruction.op, Op::PUSH1 | Op::PUSH4))
        && emitted.iter().all(|instruction| {
            matches!(
                instruction.op,
                Op::PUSH1 | Op::PUSH4 | Op::START_CMD | Op::NOP | Op::DUP | Op::VERIFY_DICT
            )
        })
}

#[test]
fn compiled_word_emission_keeps_jim_expression_deferred_and_finished_data_exact() {
    crate::install_surfaces();
    for (dialect, literal) in [("tcl8.6", true), ("tcl9.0", true), ("jim", false)] {
        let context = tcl_registry::model::ingress::static_context_for(dialect);
        let mut ctx = CodegenCtx::new(false, &[], context.commands().facts());
        ctx.emit_expr(&tcl_compiler::expr_ast::ExprNode::CompiledWord {
            text: "$(1+2)".to_owned(),
            braced: false,
        });
        assert_eq!(
            ctx.instructions.last().unwrap().push_verbatim,
            literal,
            "{dialect}"
        );
        ctx.push_lit_exact("${literal}[data]$(1+2)");
        assert!(ctx.instructions.last().unwrap().push_verbatim);
        assert!(
            ctx.literals
                .entries()
                .iter()
                .any(|entry| entry.bytes() == b"${literal}[data]$(1+2)")
        );
    }
}

/// The owned registry decides the fold: the route a command declares,
/// whatever callback sits beside it, and with the route declined, the
/// callback.
#[test]
fn original_c84_direct_source_preserves_words_without_compiler_pool_actions() {
    use tcl_runtime_api::{CompileService, ScriptCompileTargetBytes};
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.4").unwrap();
    let entry: crate::test_support::CapturedNativeEntry =
        crate::test_support::captured_native_entry(profile);
    let service = tcl_compile::compile_service::BytecodeCompileService::for_profile(profile);
    let source =
        tcl_runtime_api::SourceImage::native(b"list [info level] [info exists local]".as_slice());
    let module = service
        .compile_plain_script_bytes_with_entry(
            ScriptCompileTargetBytes {
                source: &source,
                namespace: &tcl_runtime_api::ByteNamespacePath::root(),
            },
            profile,
            &entry,
        )
        .unwrap();
    let function = &module.top_level;
    assert!(function.plain_command_dispatch);
    assert!(function.validate_native_compilation_entry().is_ok());
    assert!(
        function
            .literals
            .native_actions()
            .iter()
            .all(|action| { matches!(action, tcl_bytecode::NativeLiteralAction::Register(_)) })
    );
    for head in [b"list".as_slice(), b"info"] {
        assert!(
            function
                .literals
                .entries()
                .iter()
                .any(|literal| literal.bytes() == head)
        );
    }
    assert_eq!(
        function
            .instructions
            .iter()
            .filter(|instruction| { matches!(instruction.op, Op::INVOKE_STK1 | Op::INVOKE_STK4) })
            .count(),
        3
    );
}

#[test]
fn native_decoded_literals_are_exact_bytes_and_never_replayed_as_source() {
    crate::install_surfaces();
    let environment = tcl_registry::model::ingress::resolve_environment("jim");
    let context = environment.default_context_registry();
    let mut ctx = CodegenCtx::new(false, &[], context.commands().facts());
    ctx.escapes = environment.analyser_profile().grammar.escapes;
    ctx.push_decoded_literal(r"\xff");
    ctx.push_decoded_literal(r"\u00ff");
    assert_eq!(ctx.literals.entries()[0].bytes(), &[0xff]);
    assert_eq!(ctx.literals.entries()[1].unicode(), Ok("ÿ"));
    assert!(
        ctx.instructions
            .iter()
            .all(|instruction| instruction.push_verbatim)
    );
}

#[test]
fn value_fold_uses_the_owned_registry_callback_and_binding() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    let mut list = registry.get("list").expect("list spec").clone();
    list.const_fold = Some(owned_list_fold);
    registry.insert(list.clone());

    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    assert!(folds(&mut ctx, "[list a b]"));
    assert!(ctx.literals.entries().iter().any(|lit| lit == "a b"));

    list.semantics = tcl_registry::value_transfer::SemanticsDeclaration::Declined;
    registry.insert(list);
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    assert!(folds(&mut ctx, "[list a b]"));
    assert!(ctx.literals.entries().iter().any(|lit| lit == "owned:a,b"));
    assert_eq!(
        ctx.command_binding_requirements,
        [tcl_runtime_api::CommandBindingIdentity::new("list", "list")]
            .into_iter()
            .collect()
    );
}

/// A command whose owned registry declines its route and drops its
/// callback has nothing to fold through.
#[test]
fn value_fold_obeys_owned_registry_removal_for_every_old_fast_path() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    let declined = tcl_registry::value_transfer::SemanticsDeclaration::Declined;

    let mut list = registry.get("list").expect("list spec").clone();
    list.const_fold = None;
    list.semantics = declined;
    registry.insert(list);

    let mut format = registry.get("format").expect("format spec").clone();
    format.const_fold_versioned = None;
    format.semantics = declined;
    registry.insert(format);

    let mut dict = registry.get("dict").expect("dict spec").clone();
    let mut subcommands = dict.subcommands.to_vec();
    subcommands
        .iter_mut()
        .find(|sub| sub.name == "create")
        .expect("dict create spec")
        .const_fold = None;
    dict.subcommands = Box::leak(subcommands.into_boxed_slice());
    registry.insert(dict);

    for value in [
        "[list a b]",
        "[format {%s} value]",
        "[dict create key value]",
    ] {
        let mut ctx = CodegenCtx::new(false, &[], registry.facts());
        assert!(
            !folds(&mut ctx, value),
            "owned registry disabled the fold for {value}"
        );
    }
}

#[test]
fn nested_value_fold_retains_every_resolved_command_binding() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    assert!(folds(&mut ctx, "[llength [list a b]]"));
    for name in ["list", "llength"] {
        assert!(
            ctx.command_binding_requirements
                .contains(&tcl_runtime_api::CommandBindingIdentity::new(name, name)),
            "missing {name} dependency: {:?}",
            ctx.command_binding_requirements
        );
    }
}

#[test]
fn consumed_value_fold_retains_an_executable_replay_boundary() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    assert!(folds(&mut ctx, "[list a b]"));
    let ctx = ctx.into_function_asm(String::new());

    let start = &ctx.instructions[0];
    assert_eq!(start.op, Op::START_CMD);
    assert_eq!(start.source_cmd_text, "list a b");
    assert_eq!(
        start.source_command_boundary,
        tcl_codegen::codegen::SourceCommandBoundary::InlineReplay,
        "an inline replay point is not a new outer source-command owner",
    );
    let end = match start.operands.first() {
        Some(Operand::Label(label)) => label,
        other => panic!("fold boundary has no continuation: {other:?}"),
    };
    assert_eq!(ctx.labels.get(end), Some(&ctx.instructions.len()));
    assert!(
        ctx.instructions
            .iter()
            .find(|instruction| matches!(instruction.op, Op::PUSH1 | Op::PUSH4))
            .expect("folded literal push")
            .literal_rep
            != tcl_bytecode::LiteralRep::Word,
        "a folded command result is already a final Tcl value",
    );
}

#[test]
fn folded_dict_payload_is_verbatim_before_verification() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    assert!(folds(&mut ctx, "[dict create {[missing]} {${value}}]"));

    let push = ctx
        .instructions
        .iter()
        .find(|instruction| matches!(instruction.op, Op::PUSH1 | Op::PUSH4))
        .expect("dict payload push");
    assert_eq!(push.literal_rep, tcl_bytecode::LiteralRep::Verbatim);
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::VERIFY_DICT)
    );
}

// The `$={name}` spelling is not a marker.

/// A whole word spelt `$={name}` is the *user's* literal text — `=` is not
/// a name character, so `Tcl_ParseVarName` never starts a substitution
/// there and both tclsh oracles print `$={y}` for `puts $={y}`. Treating
/// it as a "braced scalar" marker would compile it to
/// `push "y"; loadStk`, silently reading a variable.
#[test]
fn dollar_equals_word_is_a_literal_not_a_variable_load() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["y"], registry.facts());
    ctx.emit_value("$={y}", true);
    assert_eq!(
        ctx.instructions.iter().map(|i| i.op).collect::<Vec<_>>(),
        vec![Op::PUSH1],
        "`$={{y}}` must be pushed whole, not decoded as a variable load"
    );
    assert!(ctx.literals.entries().iter().any(|l| l == "$={y}"));
    // The real braced form still loads.
    let mut ctx = CodegenCtx::new(true, &["y"], registry.facts());
    ctx.emit_value("${y}", true);
    assert_eq!(
        ctx.instructions.iter().map(|i| i.op).collect::<Vec<_>>(),
        vec![Op::LOAD_SCALAR1],
    );
}

// CodegenCtx value emission.

#[test]
fn push_lit_dedup() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit("hello");
    ctx.push_lit("hello"); // dedup
    assert_eq!(ctx.literals.len(), 1);
    assert_eq!(ctx.instructions.len(), 2);
    // Both should reference index 0
    assert_eq!(
        ctx.instructions[0].operands[0],
        tcl_codegen::codegen::Operand::Imm(0)
    );
    assert_eq!(
        ctx.instructions[1].operands[0],
        tcl_codegen::codegen::Operand::Imm(0)
    );
}

#[test]
fn push_lit_no_dedup_creates_fresh_slot() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.push_lit_no_dedup("x");
    ctx.push_lit_no_dedup("x");
    assert_eq!(ctx.literals.len(), 2); // two distinct slots
}

#[test]
fn original_variable_operands_keep_literal_keys_and_evaluate_bare_indices() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for is_proc in [false, true] {
        let mut literal = CodegenCtx::new(is_proc, &[], registry.facts());
        literal.emit_value("${arr($i)}", true);
        let mut dynamic = CodegenCtx::new(is_proc, &[], registry.facts());
        dynamic.emit_value("$arr($i)", true);
        assert_eq!(
            literal
                .instructions
                .iter()
                .map(|instruction| instruction.op)
                .collect::<Vec<_>>(),
            vec![Op::PUSH1, Op::LOAD_STK]
        );
        assert_eq!(
            dynamic.instructions.last().unwrap().op,
            if is_proc {
                Op::LOAD_ARRAY1
            } else {
                Op::LOAD_ARRAY_STK
            }
        );
        assert!(
            literal
                .literals
                .entries()
                .iter()
                .any(|value| value == "arr($i)")
        );
        assert!(!literal.literals.entries().iter().any(|value| value == "$i"));
        assert!(!dynamic.literals.entries().iter().any(|value| value == "$i"));
        assert!(
            dynamic
                .instructions
                .iter()
                .any(|instruction| matches!(instruction.op, Op::LOAD_SCALAR1 | Op::LOAD_STK))
        );
    }
}

#[test]
fn load_var_scalar_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.load_var("x");
    assert_eq!(ctx.instructions.len(), 1);
    assert_eq!(ctx.instructions[0].op, Op::LOAD_SCALAR1);
    assert_eq!(
        ctx.instructions[0].operands[0],
        tcl_codegen::codegen::Operand::Imm(0)
    );
}

#[test]
fn load_var_scalar_toplevel() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.load_var("x");
    assert_eq!(ctx.instructions.len(), 2); // push name + loadStk
    assert_eq!(ctx.instructions[0].op, Op::PUSH1); // push "x"
    assert_eq!(ctx.instructions[1].op, Op::LOAD_STK);
}

#[test]
fn load_var_array_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.load_var("arr(key)");
    // Should intern "arr", push_lit "key", then LOAD_ARRAY1
    assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_ARRAY1);
}

#[test]
fn load_var_array_toplevel() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.load_var("arr(key)");
    // push "arr", push "key", LOAD_ARRAY_STK
    assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_ARRAY_STK);
}

#[test]
fn load_var_qualified_in_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    ctx.load_var("::global_var");
    // Qualified vars always use stack-based ops
    assert_eq!(ctx.instructions.last().unwrap().op, Op::LOAD_STK);
}

#[test]
fn store_var_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.store_var("x");
    assert_eq!(ctx.instructions[0].op, Op::STORE_SCALAR1);
}

#[test]
fn store_var_toplevel() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.store_var("x");
    assert_eq!(ctx.instructions[0].op, Op::STORE_STK);
}

#[test]
fn unlocated_increment_amount_is_an_evaluated_value() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.emit_incr("x", true, Some("${amount}"), false);
    assert_eq!(ctx.instructions.last().unwrap().op, Op::INCR_SCALAR1);
    assert!(ctx.instructions.iter().all(|instruction| !matches!(
        instruction.op,
        Op::LOAD_SCALAR1 | Op::LOAD_SCALAR4 | Op::LOAD_STK
    )));
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|literal| literal == "${amount}")
    );
}

#[test]
fn emit_incr_default_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.emit_incr("x", true, None, false);
    assert_eq!(ctx.instructions[0].op, Op::INCR_SCALAR1_IMM);
    // operands: slot 0, imm 1
    assert_eq!(
        ctx.instructions[0].operands[1],
        tcl_codegen::codegen::Operand::Imm(1)
    );
}

#[test]
fn emit_incr_literal_amount_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.emit_incr("x", true, Some("5"), false);
    assert_eq!(ctx.instructions[0].op, Op::INCR_SCALAR1_IMM);
    assert_eq!(
        ctx.instructions[0].operands[1],
        tcl_codegen::codegen::Operand::Imm(5)
    );
}

#[test]
fn emit_incr_large_amount_proc() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &["x"], registry.facts());
    ctx.emit_incr("x", true, Some("999"), false);
    // Large amount → push_lit + INCR_SCALAR1
    assert_eq!(ctx.instructions[0].op, Op::PUSH1); // push "999"
    assert_eq!(ctx.instructions[1].op, Op::INCR_SCALAR1);
}

#[test]
fn emit_incr_default_toplevel() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit_incr("x", true, None, false);
    // push "x" then INCR_STK_IMM
    assert_eq!(ctx.instructions[0].op, Op::PUSH1);
    assert_eq!(ctx.instructions[1].op, Op::INCR_STK_IMM);
}

#[test]
fn emit_incr_large_amount_toplevel() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    ctx.emit_incr("x", true, Some("999"), false);
    assert_eq!(
        ctx.instructions
            .iter()
            .map(|instruction| instruction.op)
            .collect::<Vec<_>>(),
        vec![Op::PUSH1, Op::PUSH1, Op::INCR_STK]
    );
    assert_eq!(ctx.literals.entries()[0].bytes(), b"x");
    assert_eq!(ctx.literals.entries()[1].bytes(), b"999");
}

#[test]
fn begin_end_command() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    // First command — no startCommand emitted
    ctx.begin_command(1);
    assert!(ctx.start_cmd_end_label.is_none());
    assert_eq!(ctx.cmd_index, 1);
    ctx.end_command();

    // Second command — startCommand emitted
    ctx.begin_command(1);
    assert!(ctx.start_cmd_end_label.is_some());
    assert_eq!(ctx.cmd_index, 2);
    assert_eq!(ctx.instructions[0].op, Op::START_CMD);
    ctx.end_command();
}

#[test]
fn resolved_targets_prepare_slot_and_stack_operands() {
    // A script's variable and a procedure's qualified or array target are
    // named on the stack; a procedure's plain local is a compiled slot.
    use crate::compiled::{has_literal, ops, proc_body};
    crate::install_surfaces();
    let top = crate::compiled::vm_top("tcl8.6", "set x 1");
    assert!(ops(&top).contains(&Op::STORE_STK), "{:?}", ops(&top));
    let local = proc_body("tcl8.6", "", "set x 1");
    assert!(
        ops(&local).contains(&Op::STORE_SCALAR1),
        "{:?}",
        ops(&local)
    );
    let qualified = proc_body("tcl8.6", "", "set ::x 1");
    assert!(
        ops(&qualified).contains(&Op::STORE_STK),
        "{:?}",
        ops(&qualified)
    );
    assert!(has_literal(&qualified, b"::x"));
    let element = proc_body("tcl8.6", "", "set a(1) 2");
    assert!(
        ops(&element).contains(&Op::STORE_ARRAY1),
        "{:?}",
        ops(&element)
    );
    assert!(has_literal(&element, b"1"));
}

#[test]
fn full_depth_text_indices_use_the_same_iterative_operand_emitter() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let source = include_str!("../../../tcl-compiler/tests/data/native_deep_array_source.tcl");
    let operand = source.strip_prefix("set a(x) x; list ").unwrap();
    let mut context = CodegenCtx::new(true, &[], registry.facts());
    context.emit_value(operand, true);
    assert_eq!(
        context
            .instructions
            .iter()
            .filter(|instruction| instruction.op == Op::LOAD_ARRAY1)
            .count(),
        2000,
    );
    assert_eq!(context.lvt.len(), 1);
    assert!(
        context
            .literals
            .entries()
            .iter()
            .any(|entry| entry.bytes() == b"x")
    );
}

/// `[list …]` of literal words is the list object C's `TclCompileListCmd`
/// pushes (and `[list]` its empty string), while another fold whose
/// literal a release would compile apart from its list result is left to
/// the command: on 8.6 `end-2147483649` is such a word.
#[test]
fn a_folded_list_pushes_a_list_and_a_word_read_apart_stays_unfolded() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let pushed = |value: &str| {
        let mut ctx = CodegenCtx::new(false, &[], registry.facts());
        assert!(folds(&mut ctx, value), "{value}");
        ctx.instructions
            .iter()
            .find(|i| matches!(i.op, Op::PUSH1 | Op::PUSH4))
            .map(|i| i.literal_rep == tcl_bytecode::LiteralRep::List)
    };
    assert_eq!(pushed("[list a {b c}]"), Some(true));
    assert_eq!(pushed("[list]"), Some(false));
    assert_eq!(pushed("[llength [list a b]]"), Some(false));

    let profile = |name: &str| {
        Some(tcl_registry::model::ingress::resolve_environment(name).analyser_profile())
    };
    let lrange = "[lrange {string range abc 0 end-2147483649} 0 end]";
    let mut v86 = CodegenCtx::new(false, &[], registry.facts());
    v86.dialect = profile("tcl8.6");
    assert!(!folds(&mut v86, lrange));
    assert!(folds(&mut v86, "[list string range abc 0 end-2147483649]"));
    let mut v90 = CodegenCtx::new(false, &[], registry.facts());
    v90.dialect = profile("tcl9.0");
    assert!(folds(&mut v90, lrange));
}
