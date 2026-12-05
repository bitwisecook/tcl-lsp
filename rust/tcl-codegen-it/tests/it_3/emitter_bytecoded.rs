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

use tcl_dialect::model::{Family, SurfaceQuery};

use tcl_bytecode::bytecode_imm;
use tcl_codegen::codegen::emitter::bytecoded::dispatch_codegen_hook;
use tcl_codegen::codegen::emitter::bytecoded::*;
use tcl_codegen::codegen::{CodegenCtx, FunctionAsm, Op, Operand};
use tcl_registry::hooks::CodegenHookId;

/// `source` (defining `::p`) compiled whole by the tcl8.6 compile service,
/// so the statement emitter sees each word's original bracing.
fn compiled_proc(source: &str, _registry: &CommandRegistry) -> FunctionAsm {
    use tcl_runtime_api::CompileService;
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").expect("catalogue profile");
    let mut module = tcl_compile::compile_service::BytecodeCompileService::for_profile(profile)
        .compile(source)
        .expect("compiles");
    let id = crate::body_identity::fixture_id(&module.procedures, "::p");
    module.procedures.remove(&id).expect("compiled ::p")
}

fn compiled_top(source: &str, registry: &CommandRegistry) -> FunctionAsm {
    let ir = tcl_lowering::lowering::lower_to_ir(source, registry.facts());
    let cfg = tcl_lowering::cfg_builder::build_cfg_codegen(&ir, true);
    tcl_codegen::codegen::codegen_module(&cfg, &ir, registry.facts())
        .expect("original source")
        .top_level
}

fn has_op(function: &FunctionAsm, op: Op) -> bool {
    function
        .instructions
        .iter()
        .any(|instruction| instruction.op == op)
}

fn has_literal(function: &FunctionAsm, bytes: &[u8]) -> bool {
    function
        .literals
        .entries()
        .iter()
        .any(|literal| literal.bytes() == bytes)
}

// The per-hook emitters, reached through the public hook dispatch.
fn concat_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Concat, ctx, args, &mut false)
}
fn variable_locals(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Variable, ctx, args, &mut false)
}
fn global_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Global, ctx, args, &mut false)
}
fn unset_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Unset, ctx, args, &mut false)
}
fn append_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Append, ctx, args, &mut false)
}
fn upvar_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Upvar, ctx, args, &mut false)
}
fn dict(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    dispatch_codegen_hook(CodegenHookId::Dict, ctx, args, &mut false)
}
fn namespace_cmd(ctx: &mut CodegenCtx, args: &[String], used_generic_invoke: &mut bool) -> bool {
    dispatch_codegen_hook(CodegenHookId::Namespace, ctx, args, used_generic_invoke)
}
use tcl_registry::CommandRegistry;

#[test]
fn concat_preserves_non_ascii_boundary_space() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    assert!(concat_cmd(&mut ctx, &["  a  ".into(), "\u{a0}b  ".into()]));
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|entry| entry.bytes() == "a \u{a0}b".as_bytes())
    );
}

#[test]
fn variable_declines_a_compiled_local_for_a_tail_ending_in_a_parenthesis() {
    crate::install_surfaces();
    // tclsh8.6, 9.0 and 9.1, `tcl::unsupported::disassemble proc v`:
    //   proc v {} {variable a(1)}     -> invokeStk1 (no local)
    //   proc v {} {variable b) 2}     -> invokeStk1 (no local)
    //   proc v {} {variable a(1)x 5}  -> variable %v0  # var "a(1)x"
    //   proc v {} {variable ::n::c}   -> variable %v0  # var "c"
    let registry = CommandRegistry::build_default();
    for (name, local) in [
        ("a(1)", None),
        ("b)", None),
        ("a(1)x", Some("a(1)x")),
        ("::n::c", Some("c")),
    ] {
        let mut ctx = CodegenCtx::new(true, &[], registry.facts());
        assert!(!variable_locals(&mut ctx, &[name.into()]));
        match local {
            Some(local) => assert!(ctx.lvt.find(local).is_some(), "{name}"),
            None => assert!(ctx.lvt.is_empty(), "{name}"),
        }
    }
}

#[test]
fn standalone_local_name_models_preserve_literal_sigils_and_empty_data() {
    crate::install_surfaces();
    // A braced name is the literal variable name, sigils and all: tclsh 8.6
    // compiles `global {$literal}` to `nsupvar` and `unset {$literal}` to
    // `unsetScalar` on a local named `$literal`.
    let registry = CommandRegistry::build_default();
    for name in ["$literal", "${literal}", "[literal]", ""] {
        let global = compiled_proc(&format!("proc p {{}} {{global {{{name}}}}}"), &registry);
        assert!(global.lvt.find(name).is_some(), "{name}");
        assert!(has_op(&global, Op::NSUPVAR), "{name}");

        let unset = compiled_proc(&format!("proc p {{}} {{unset {{{name}}}}}"), &registry);
        assert!(unset.lvt.find(name).is_some(), "{name}");
        assert!(has_op(&unset, Op::UNSET_SCALAR), "{name}");
    }
    let append = compiled_proc("proc p {} {append {array($index)} value}", &registry);
    assert!(append.lvt.find("array").is_some());
    assert!(append.lvt.find("index").is_none());
    assert!(has_op(&append, Op::APPEND_ARRAY1));
    assert!(has_literal(&append, b"$index"));

    let upvar = compiled_proc("proc p {} {upvar 0 {$remote} {$local}}", &registry);
    assert!(upvar.lvt.find("$local").is_some());
    assert!(upvar.lvt.find("remote").is_none());
    assert!(has_literal(&upvar, b"$remote"));
}

#[test]
fn standalone_computed_name_models_do_not_claim_literal_local_slots() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for name in ["prefix$computed", "array($index)"] {
        let mut append = CodegenCtx::new(true, &[], registry.facts());
        assert!(append_cmd(&mut append, &[name.into(), "value".into()]));
        assert!(append.lvt.find(name).is_none());
        assert!(append.lvt.find("array").is_none());
        assert!(
            append
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::APPEND_STK)
        );

        let mut unset = CodegenCtx::new(true, &[], registry.facts());
        assert!(unset_cmd(&mut unset, &[name.into()]));
        assert!(unset.lvt.find(name).is_none());
        assert!(unset.lvt.find("array").is_none());
        assert!(
            unset
                .instructions
                .iter()
                .any(|instruction| instruction.op == Op::UNSET_STK)
        );
    }
    let mut global = CodegenCtx::new(true, &[], registry.facts());
    assert!(!global_cmd(
        &mut global,
        &["first".into(), "prefix$computed".into()]
    ));
    assert_eq!(global.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert!(global.lvt.is_empty());
    let mut upvar = CodegenCtx::new(true, &[], registry.facts());
    assert!(!upvar_cmd(
        &mut upvar,
        &["0".into(), "remote".into(), "prefix$computed".into()]
    ));
    assert_eq!(upvar.instructions, [] as [tcl_bytecode::Instruction; 0]);
    assert!(upvar.lvt.is_empty());
}

#[test]
fn private_ensemble_rewrites_require_a_native_implementation() {
    crate::install_surfaces();
    for (environment, namespace_rewrite, dict_rewrite) in [
        ("tcl8.4", false, false),
        ("tcl8.5", false, true),
        ("tcl8.6", true, true),
        ("tcl9.0", true, true),
        ("tcl9.1", true, true),
        ("jim", false, false),
    ] {
        let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
        let registry = CommandRegistry::build_default().project_for_profile(profile);
        let mut ctx = CodegenCtx::new(false, &[], registry.facts());
        assert_eq!(
            namespace_cmd(
                &mut ctx,
                &["eval".into(), "::N".into(), "set x 1".into()],
                &mut false
            ),
            namespace_rewrite,
            "{environment}"
        );
        let mut ctx = CodegenCtx::new(false, &[], registry.facts());
        assert_eq!(
            dict(
                &mut ctx,
                &["set".into(), "d".into(), "k".into(), "v".into()]
            ),
            dict_rewrite,
            "{environment}"
        );
    }
}

#[test]
fn lassign_rejects_wrong_arity() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut used = false;
    // 0 args
    assert!(!try_bytecoded(&mut ctx, "lassign", &[], &mut used));
    // only list, no vars
    let args = vec!["${lst}".to_string()];
    assert!(!try_bytecoded(&mut ctx, "lassign", &args, &mut used));
}

#[test]
fn lassign_emits_expected_sequence() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["${lst}".to_string(), "a".to_string(), "b".to_string()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lassign", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // load + for each var (push, over, listIndexImm, storeStk, pop)
    // + listRangeImm + pop
    assert!(ops.contains(&Op::LIST_INDEX_IMM));
    assert!(ops.contains(&Op::LIST_RANGE_IMM));
    assert!(ops.contains(&Op::OVER));
    // Last two ops should be listRangeImm + pop.
    assert_eq!(ops[ops.len() - 2], Op::LIST_RANGE_IMM);
    assert_eq!(ops[ops.len() - 1], Op::POP);
}

#[test]
fn llength_single_arg() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["${lst}".to_string()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "llength", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::LIST_LENGTH));
}

#[test]
fn llength_wrong_arity_rejects() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "llength", &[], &mut used));
    let args = vec!["a".into(), "b".into()];
    assert!(!try_bytecoded(&mut ctx, "llength", &args, &mut used));
}

#[test]
fn array_names_emits_fq_invoke() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["names".into(), "${arr}".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "array", &args, &mut used));
    assert!(used);
    // Should push the FQ name as a literal.
    assert!(
        ctx.literals
            .entries()
            .iter()
            .any(|e| e == "::tcl::array::names")
    );
}

#[test]
fn array_in_proc_context_rejects() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["names".into(), "${arr}".into()];
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "array", &args, &mut used));
}

// Lrange / linsert / lset.

#[test]
fn lrange_constant_indices() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["${lst}".to_string(), "0".into(), "end".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lrange", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::LIST_RANGE_IMM));
}

#[test]
fn lrange_non_constant_indices_rejects() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["${lst}".to_string(), "$i".into(), "end".into()];
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "lrange", &args, &mut used));
}

#[test]
fn linsert_emits_lreplace4_with_op2() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["${lst}".to_string(), "2".into(), "hello".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "linsert", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::LREPLACE4));
}

#[test]
fn lset_proc_single_index_uses_lset_list() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["lst".to_string(), "1".into(), "new".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lset", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::LSET_LIST));
    assert!(ops.contains(&Op::LOAD_SCALAR1));
    assert!(ops.contains(&Op::STORE_SCALAR1));
}

#[test]
fn lset_proc_multi_index_uses_lset_flat() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["lst".to_string(), "0".into(), "2".into(), "new".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lset", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::LSET_FLAT));
}

#[test]
fn lset_toplevel_uses_stk_form() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["lst".to_string(), "1".into(), "new".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lset", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::OVER));
    assert!(ops.contains(&Op::LOAD_STK));
    assert!(ops.contains(&Op::STORE_STK));
    assert!(ops.contains(&Op::LSET_LIST));
}

#[test]
fn lset_rejects_too_few_args() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["lst".to_string()];
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "lset", &args, &mut used));
}

#[test]
fn lset_without_indices_replaces_value_after_loading_the_original_cell() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(
        &mut ctx,
        "lset",
        &["lst".into(), "new".into()],
        &mut used
    ));
    assert!(ctx.instructions.iter().any(|instruction| {
        instruction.op == Op::LSET_FLAT && instruction.operands == [Operand::Imm(2)]
    }));
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::LOAD_SCALAR1)
    );
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::STORE_SCALAR1)
    );
}

#[test]
fn lset_array_reuses_the_captured_key_for_post_argv_load_and_store() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(
        &mut ctx,
        "lset",
        &["a(k)".into(), "0".into(), "new".into()],
        &mut used
    ));
    let ops = ctx
        .instructions
        .iter()
        .map(|instruction| instruction.op)
        .collect::<Vec<_>>();
    assert_eq!(
        ops,
        [
            Op::PUSH1,
            Op::PUSH1,
            Op::PUSH1,
            Op::OVER,
            Op::LOAD_ARRAY1,
            Op::LSET_LIST,
            Op::STORE_ARRAY1,
            Op::POP
        ]
    );
    assert_eq!(ctx.literals.entries()[0], "k");
}

// Dict subcommands.

#[test]
fn dict_set_proc_uses_dict_set_opcode() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["set".into(), "d".into(), "k".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::DICT_SET));
}

#[test]
fn dict_incr_with_default_amount() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["incr".into(), "d".into(), "k".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::DICT_INCR_IMM));
}

#[test]
fn dict_incr_with_explicit_amount() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["incr".into(), "d".into(), "k".into(), "5".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
}

#[test]
fn dict_incr_rejects_non_integer_amount() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["incr".into(), "d".into(), "k".into(), "$amt".into()];
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "dict", &args, &mut used));
}

#[test]
fn dict_unset_uses_dict_unset_opcode() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["unset".into(), "d".into(), "k".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::DICT_UNSET));
}

#[test]
fn dict_append_uses_dict_append_opcode() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["append".into(), "d".into(), "k".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::DICT_APPEND));
}

#[test]
fn dict_lappend_uses_dict_lappend_opcode() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["lappend".into(), "d".into(), "k".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::DICT_LAPPEND));
}

#[test]
fn dict_in_non_proc_context_uses_ensemble() {
    crate::install_surfaces();
    // Top-level `dict set` compiles to the ensemble-rewrite invokeReplace
    // form (tclsh's top-level codegen), not the proc-local DICT_* opcodes.
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["set".into(), "d".into(), "k".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::INVOKE_REPLACE));
    assert!(!ops.contains(&Op::DICT_SET));
}

#[test]
fn dict_with_qualified_name_uses_ensemble() {
    crate::install_surfaces();
    // A qualified target var can't use the proc-local DICT_* slot form, so it
    // takes the same ensemble-rewrite invokeReplace path.
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["set".into(), "::global::d".into(), "k".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::INVOKE_REPLACE));
    assert!(!ops.contains(&Op::DICT_SET));
}

#[test]
fn dict_ensemble_preserves_braced_keys_and_values() {
    crate::install_surfaces();
    // Braced key and value words are literals, not substitutions.
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let top = compiled_top("dict set d {$key} {[error literal]}", &registry);
    assert!(has_literal(&top, b"$key"));
    assert!(has_literal(&top, b"[error literal]"));
    assert!(!has_op(&top, Op::LOAD_STK));
    assert!(
        !has_literal(&top, b"error"),
        "the braced value is not a command"
    );
}

// Append / lappend statement-position specialisations.

#[test]
fn append_scalar_single_uses_append_scalar1() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["x".into(), "a".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "append", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::APPEND_SCALAR1, Op::POP]);
}

#[test]
fn append_multi_uses_reverse_then_append_per_value() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["x".into(), "a".into(), "b".into(), "c".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "append", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // push×3, reverse 3, then (appendScalar1; pop)×3.
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::PUSH1,
            Op::PUSH1,
            Op::REVERSE,
            Op::APPEND_SCALAR1,
            Op::POP,
            Op::APPEND_SCALAR1,
            Op::POP,
            Op::APPEND_SCALAR1,
            Op::POP,
        ]
    );
}

#[test]
fn append_array_element_uses_append_array1() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["arr(k)".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "append", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::PUSH1, Op::APPEND_ARRAY1, Op::POP]);
}

#[test]
fn append_toplevel_uses_the_evaluated_stack_name() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let args = vec!["x".into(), "a".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "append", &args, &mut used));
    assert!(ctx.instructions.iter().any(|i| i.op == Op::APPEND_STK));
    assert!(ctx.lvt.is_empty());
}

#[test]
fn append_qualified_and_dynamic_names_use_the_stack_once() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for name in ["::g::x", "$dyn"] {
        let mut ctx = CodegenCtx::new(true, &[], registry.facts());
        let mut used = false;
        assert!(try_bytecoded(
            &mut ctx,
            "append",
            &[name.into(), "a".into()],
            &mut used
        ));
        assert_eq!(
            ctx.instructions
                .iter()
                .filter(|i| i.op == Op::APPEND_STK)
                .count(),
            1
        );
        let mut multi = CodegenCtx::new(true, &[], registry.facts());
        assert!(!try_bytecoded(
            &mut multi,
            "append",
            &[name.into(), "a".into(), "b".into()],
            &mut used
        ));
        assert_eq!(multi.instructions, [] as [tcl_bytecode::Instruction; 0]);
    }
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "append", &["x".into()], &mut used));
    assert!(ctx.instructions.iter().any(|i| i.op == Op::LOAD_SCALAR1));
}

#[test]
fn lappend_scalar_single_uses_lappend_scalar1() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["y".into(), "a".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lappend", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::LAPPEND_SCALAR1, Op::POP]);
}

#[test]
fn lappend_multi_builds_list_then_lappend_list() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["y".into(), "a".into(), "b".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lappend", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![Op::PUSH1, Op::PUSH1, Op::LIST, Op::LAPPEND_LIST, Op::POP]
    );
}

#[test]
fn lappend_array_element_uses_lappend_array1() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["arr(k)".into(), "v".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lappend", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::PUSH1, Op::LAPPEND_ARRAY1, Op::POP]);
}

#[test]
fn lappend_multi_array_captures_one_key_and_builds_one_list() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let args = vec!["arr(k)".into(), "a".into(), "b".into()];
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "lappend", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::PUSH1,
            Op::PUSH1,
            Op::LIST,
            Op::LAPPEND_LIST_ARRAY,
            Op::POP
        ]
    );
}

#[test]
fn registry_append_lappend_specs_carry_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert_eq!(
        registry
            .get("append")
            .expect("append registered")
            .codegen_hook,
        Some(CodegenHookId::Append)
    );
    assert_eq!(
        registry
            .get("lappend")
            .expect("lappend registered")
            .codegen_hook,
        Some(CodegenHookId::Lappend)
    );
}

// Unset statement-position specialisation.

#[test]
fn unset_scalar_uses_unset_scalar() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "unset", &["x".into()], &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // unsetScalar, then the empty result push + pop (folded to nops later).
    assert_eq!(ops, vec![Op::UNSET_SCALAR, Op::PUSH1, Op::POP]);
    assert_eq!(ctx.instructions[0].operands[0], Operand::Imm(1)); // complain flag
}

#[test]
fn unset_nocomplain_clears_flag() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["-nocomplain".into(), "x".into()];
    assert!(try_bytecoded(&mut ctx, "unset", &args, &mut used));
    assert_eq!(ctx.instructions[0].op, Op::UNSET_SCALAR);
    assert_eq!(ctx.instructions[0].operands[0], Operand::Imm(0));
}

#[test]
fn unset_double_dash_ends_options() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    // `--` terminates options; `-x` is then a (compiled-local) var name.
    let args = vec!["--".into(), "-x".into()];
    assert!(try_bytecoded(&mut ctx, "unset", &args, &mut used));
    assert_eq!(ctx.instructions[0].op, Op::UNSET_SCALAR);
}

#[test]
fn unset_unknown_and_repeated_options_remain_variable_operands() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for (args, first_name, flag) in [
        (vec!["-bad".into(), "x".into()], "-bad", 1),
        (
            vec!["-nocomplain".into(), "-nocomplain".into(), "x".into()],
            "-nocomplain",
            0,
        ),
    ] {
        let mut ctx = CodegenCtx::new(true, &[], registry.facts());
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "unset", &args, &mut used));
        let targets: Vec<_> = ctx
            .instructions
            .iter()
            .filter(|instruction| instruction.op == Op::UNSET_SCALAR)
            .collect();
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].operands[0], Operand::Imm(flag));
        assert_eq!(
            targets[0].operands[1],
            Operand::Imm(bytecode_imm(ctx.lvt.find(first_name).unwrap()))
        );
    }
}

#[test]
fn unset_array_uses_unset_array() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(
        &mut ctx,
        "unset",
        &["arr(k)".into()],
        &mut used
    ));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::UNSET_ARRAY, Op::PUSH1, Op::POP]);
}

#[test]
fn unset_multi_unsets_each_then_one_result() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["x".into(), "y".into()];
    assert!(try_bytecoded(&mut ctx, "unset", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![Op::UNSET_SCALAR, Op::UNSET_SCALAR, Op::PUSH1, Op::POP]
    );
}

#[test]
fn unset_qualified_uses_stk_form() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(
        &mut ctx,
        "unset",
        &["::g::v".into()],
        &mut used
    ));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::UNSET_STK, Op::PUSH1, Op::POP]);
}

#[test]
fn unset_toplevel_falls_back() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "unset", &["x".into()], &mut used));
}

#[test]
fn unset_no_names_falls_back() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(!try_bytecoded(
        &mut ctx,
        "unset",
        &["-nocomplain".into()],
        &mut used
    ));
}

#[test]
fn registry_unset_spec_carries_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert_eq!(
        registry
            .get("unset")
            .expect("unset registered")
            .codegen_hook,
        Some(CodegenHookId::Unset)
    );
}

// Tailcall statement-position specialisation.

#[test]
fn tailcall_captures_namespace_after_legacy_arguments() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["foo".into(), "a".into(), "b".into()];
    assert!(try_bytecoded(&mut ctx, "tailcall", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::PUSH1,
            Op::PUSH1,
            Op::CURRENT_NAMESPACE,
            Op::REVERSE,
            Op::REVERSE,
            Op::TAILCALL,
            Op::POP
        ]
    );
    // Operand counts the retained namespace plus the three arguments.
    let tc = ctx
        .instructions
        .iter()
        .find(|i| i.op == Op::TAILCALL)
        .unwrap();
    assert_eq!(tc.operands[0], Operand::Imm(4));
    assert_eq!(ctx.literals.entries()[0], "foo");
}

#[test]
fn tailcall_no_args_falls_back() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "tailcall", &[], &mut used));
}

#[test]
fn registry_tailcall_spec_carries_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert_eq!(
        registry
            .get("tailcall")
            .expect("tailcall registered")
            .codegen_hook,
        Some(CodegenHookId::Tailcall)
    );
}

// Concat statement-position specialisation.

#[test]
fn concat_all_literal_folds() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["a".into(), "b".into(), "c".into()];
    assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::POP]);
    assert_eq!(ctx.literals.entries()[0], "a b c");
}

#[test]
fn concat_fold_trims_and_drops_empties() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["  a ".into(), String::new(), " b".into()];
    assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
    assert_eq!(ctx.literals.entries()[0], "a b");
}

#[test]
fn concat_with_substitution_uses_concat_stk() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    // A `$`-bearing argument is not folded; the command takes the
    // concatStk path (the byte-true loadScalar emission for `$x` in a
    // real proc body is covered by the concat-mixed golden fixture).
    let args = vec!["a".into(), "$x".into(), "b".into()];
    assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops.last(), Some(&Op::POP));
    let cc = ctx
        .instructions
        .iter()
        .find(|i| i.op == Op::CONCAT_STK)
        .expect("concatStk emitted for a non-foldable concat");
    assert_eq!(cc.operands[0], Operand::Imm(3));
}

#[test]
fn concat_backslash_arg_not_folded() {
    crate::install_surfaces();
    // A backslash escape must not be naively folded; it takes concatStk.
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["a".into(), "b\\tc".into()];
    assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert!(ops.contains(&Op::CONCAT_STK));
}

#[test]
fn concat_no_args_pushes_empty() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "concat", &[], &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(ops, vec![Op::PUSH1, Op::POP]);
    assert_eq!(ctx.literals.entries()[0], "");
}

#[test]
fn registry_concat_spec_carries_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert_eq!(
        registry
            .get("concat")
            .expect("concat registered")
            .codegen_hook,
        Some(CodegenHookId::Concat)
    );
}

// Global / upvar statement-position specialisation.

#[test]
fn global_single_uses_nsupvar() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(try_bytecoded(&mut ctx, "global", &["x".into()], &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    // push "::"; push "x"; nsupvar; pop; push ""; pop
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::PUSH1,
            Op::NSUPVAR,
            Op::POP,
            Op::PUSH1,
            Op::POP
        ]
    );
    assert_eq!(ctx.literals.entries()[0], "::");
}

#[test]
fn global_multi_reuses_namespace() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["x".into(), "y".into()];
    assert!(try_bytecoded(&mut ctx, "global", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::PUSH1,
            Op::NSUPVAR,
            Op::PUSH1,
            Op::NSUPVAR,
            Op::POP,
            Op::PUSH1,
            Op::POP
        ]
    );
}

#[test]
fn global_qualified_or_toplevel_falls_back() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut proc_ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    assert!(!try_bytecoded(
        &mut proc_ctx,
        "global",
        &["::g::x".into()],
        &mut used
    ));
    // `global` scans `::` even inside an array-looking index. The generic
    // command owns that unusual tail rule; NSUPVAR's scalar LVT form does
    // not represent it.
    assert!(!try_bytecoded(
        &mut proc_ctx,
        "global",
        &["v(x::y)".into()],
        &mut used
    ));
    let mut top = CodegenCtx::new(false, &[], registry.facts());
    assert!(!try_bytecoded(&mut top, "global", &["x".into()], &mut used));
}

#[test]
fn upvar_with_level_uses_upvar_op() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["1".into(), "foo".into(), "bar".into()];
    assert!(try_bytecoded(&mut ctx, "upvar", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![Op::PUSH1, Op::PUSH1, Op::UPVAR, Op::POP, Op::PUSH1, Op::POP]
    );
    assert_eq!(ctx.literals.entries()[0], "1");
}

#[test]
fn upvar_without_level_defaults_to_one() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["foo".into(), "bar".into()];
    assert!(try_bytecoded(&mut ctx, "upvar", &args, &mut used));
    // The implicit level is the literal "1".
    assert_eq!(ctx.literals.entries()[0], "1");
    assert!(ctx.instructions.iter().any(|i| i.op == Op::UPVAR));
}

#[test]
fn standalone_upvar_uses_the_shared_compiler_probe_before_emission() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    assert!(upvar_cmd(
        &mut ctx,
        &["+0".into(), "other".into(), "local".into()]
    ));
    assert_eq!(ctx.literals.entries()[0], "+0");
    assert!(
        ctx.instructions
            .iter()
            .any(|instruction| instruction.op == Op::UPVAR)
    );
    // A first word that is no level with two words after it is left to the
    // invoked command: tclsh 8.5.19-9.1.0 disassemble `upvar abc other local`
    // as invokeStk (`upvar 12 other local` compiles with the level 12).
    let mut unavailable = CodegenCtx::new(true, &[], registry.facts());
    assert!(!upvar_cmd(
        &mut unavailable,
        &["abc".into(), "other".into(), "local".into()]
    ));
    assert_eq!(
        unavailable.instructions,
        [] as [tcl_bytecode::Instruction; 0]
    );
    assert!(unavailable.lvt.is_empty());
}

#[test]
fn upvar_multi_pair_reuses_level() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["1".into(), "a".into(), "x".into(), "b".into(), "y".into()];
    assert!(try_bytecoded(&mut ctx, "upvar", &args, &mut used));
    let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
    assert_eq!(
        ops,
        vec![
            Op::PUSH1,
            Op::PUSH1,
            Op::UPVAR,
            Op::PUSH1,
            Op::UPVAR,
            Op::POP,
            Op::PUSH1,
            Op::POP
        ]
    );
}

#[test]
fn upvar_qualified_local_falls_back() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(true, &[], registry.facts());
    let mut used = false;
    let args = vec!["1".into(), "foo".into(), "::g::bar".into()];
    assert!(!try_bytecoded(&mut ctx, "upvar", &args, &mut used));
}

#[test]
fn registry_global_upvar_specs_carry_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    assert_eq!(
        registry
            .get("global")
            .expect("global registered")
            .codegen_hook,
        Some(CodegenHookId::Global)
    );
    assert_eq!(
        registry
            .get("upvar")
            .expect("upvar registered")
            .codegen_hook,
        Some(CodegenHookId::Upvar)
    );
}

#[test]
fn unknown_command_returns_false() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let mut ctx = CodegenCtx::new(false, &[], registry.facts());
    let mut used = false;
    assert!(!try_bytecoded(&mut ctx, "foobar", &[], &mut used));
}

/// Registry-side hook ID for `llength` is the canonical source
/// of truth for codegen routing.
#[test]
fn registry_llength_spec_carries_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("llength").expect("llength is registered");
    assert_eq!(spec.codegen_hook, Some(CodegenHookId::Llength));
}

/// Registry-side hook ID for `dict` covers all dict subcommand
/// emissions through one hook.
#[test]
fn registry_dict_spec_carries_codegen_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("dict").expect("dict is registered");
    assert_eq!(spec.codegen_hook, Some(CodegenHookId::Dict));
}

/// Resolving the `dict set` subcommand call yields the parent
/// `dict` command's `Dict` codegen hook.
#[test]
fn resolve_call_routes_dict_set_subcommand_to_dict_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let resolved = registry
        .resolve_call(
            "dict",
            &["set", "d", "k", "v"],
            Some(SurfaceQuery::core(Family::Tcl, "8.6")),
        )
        .expect("dict set resolves");
    assert_eq!(resolved.codegen_hook, Some(CodegenHookId::Dict));
    assert_eq!(
        resolved.sub.expect("dict set has a subcommand entry").name,
        "set",
    );
}

/// Resolving an iRules command form: the `HTTP::header` command
/// must come back from the registry (after loading the iRules
/// dialect) so the resolved-call API can drive iRules-aware
/// pipelines without command-name dispatch tables in the
/// compiler.
#[test]
fn resolve_call_irules_http_header_form() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let resolved = registry
        .resolve_call(
            "HTTP::header",
            &["names"],
            Some(SurfaceQuery::any_release(Family::F5Irules)),
        )
        .expect("HTTP::header resolves under iRules");
    assert_eq!(resolved.spec.name, "HTTP::header");
}

/// `try_bytecoded` reads its registry from `ctx.registry`,
/// not from a private static. Loading the iRules dialect into the
/// registry passed into the context must therefore make
/// dialect-only specs visible to codegen-hook resolution. Today
/// no iRules command carries a `codegen_hook`, so the visible
/// proof is that the dialect-only spec resolves; coupled with
/// the absence of any `OnceLock<CommandRegistry>` static, this
/// is the registry-threading contract.
#[test]
fn ctx_registry_drives_codegen_hook_resolution() {
    crate::install_surfaces();
    // Plain default registry: an iRules-only command is unknown,
    // so resolve_call returns None and try_bytecoded would skip
    // the hook path even if one existed.
    let default = CommandRegistry::build_default();
    assert!(
        default
            .resolve_call(
                "HTTP::header",
                &["names"],
                Some(SurfaceQuery::any_release(Family::F5Irules)),
            )
            .is_none()
    );

    // A registry with iRules loaded sees the same name. The
    // CodegenCtx built from this registry would see whatever
    // codegen_hook the iRules spec carries (currently None,
    // since no iRules command has a registry-side codegen
    // hook yet). The point is `ctx.registry` is what drives
    // resolution, not a hardcoded default.
    let mut irules = CommandRegistry::build_default();
    irules.load_irules();
    let resolved = irules
        .resolve_call(
            "HTTP::header",
            &["names"],
            Some(SurfaceQuery::any_release(Family::F5Irules)),
        )
        .expect("HTTP::header resolves once iRules is loaded");

    // Wire it through CodegenCtx: the ctx's registry field is
    // what try_bytecoded reads.
    let ctx = CodegenCtx::new(true, &[], irules.facts());
    assert!(ctx.registry.is_over(&irules));
    assert_eq!(resolved.spec.name, "HTTP::header");
}
#[test]
fn unset_literal_operand_keeps_name_and_index_data_in_compiler_slots() {
    crate::install_surfaces();
    // tclsh 8.6, `proc p {} {unset {$literal}}`: `unsetScalar 1 %v0` on the
    // local named `$literal`; `unset {array($index)}` pushes the literal
    // index `$index` and emits `unsetArray`, reading no variable.
    let registry = CommandRegistry::build_default();
    for name in ["$literal", "[literal]", ""] {
        let function = compiled_proc(&format!("proc p {{}} {{unset {{{name}}}}}"), &registry);
        let slot = function.lvt.find(name).expect("compiled local");
        let unset = function
            .instructions
            .iter()
            .find(|instruction| instruction.op == Op::UNSET_SCALAR)
            .expect("unsetScalar");
        assert_eq!(
            unset.operands,
            vec![Operand::Imm(1), Operand::Imm(bytecode_imm(slot))],
            "{name}"
        );
    }
    let function = compiled_proc("proc p {} {unset {array($index)}}", &registry);
    assert!(has_op(&function, Op::UNSET_ARRAY));
    assert!(has_literal(&function, b"$index"));
    assert!(!has_op(&function, Op::LOAD_SCALAR1) && !has_op(&function, Op::LOAD_SCALAR4));
}
