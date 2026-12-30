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

//! Per-command codegen hook dispatch.
//!
//! Commands with compiled bytecode forms are routed through this dispatcher.
//! Statement-only [`CodegenHookId`] emitters live here; statement-safe forms
//! of a value-position [`tcl_registry::hooks::InlineCodegenHookId`] delegate
//! to their existing emitter. Hook selection is registry-driven: it
//! reads the active [`tcl_registry::CommandRegistry`] from
//! `ctx.registry` so dialect-loaded specs (iRules, Tk, EDA) drive
//! codegen-hook resolution. The compiler still owns the per-variant
//! emitter; the registry decides which variant applies.

use tcl_registry::hooks::CodegenHookId;
use tcl_registry::stamp_window::StampSelection;

use crate::ir::CommandTokens;

use super::super::Op;
use super::super::Operand;
use super::super::statements::StoreTarget;
use super::super::values::{is_qualified, split_array_ref};
use super::super::{CodegenCtx, SiteBinding};
use super::super::{INDEX_END, bytecode_imm};
use tcl_syntax::naming::names_namespace_variable;

/// Try to emit specialised bytecode for `cmd args...` via a typed registry
/// hook. Returns `true` if the hook handled the command;
/// `false` if the caller should fall back to the generic invoke.
///
/// Hooks are responsible for leaving a single result value on top of
/// the stack followed by a `POP` (mirroring the generic invoke
/// emission), and for marking `*used_generic_invoke` when appropriate
/// so that downstream startCommand peephole passes behave.
pub fn try_bytecoded(
    ctx: &mut CodegenCtx,
    cmd: &str,
    args: &[String],
    used_generic_invoke: &mut bool,
) -> bool {
    try_bytecoded_with_tokens(ctx, cmd, args, None, used_generic_invoke)
}

/// Source-aware variant used by executable IR emission.  Hand-built callers
/// have no lexical word facts and therefore take the conservative wrapper.
pub fn try_bytecoded_with_tokens(
    ctx: &mut CodegenCtx,
    cmd: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    used_generic_invoke: &mut bool,
) -> bool {
    if let Some((hook, site)) = resolved_codegen_hook(ctx, cmd, args) {
        let emitted = dispatch_codegen_hook(hook, ctx, cmd, args, used_generic_invoke);
        if emitted {
            let shape = ctx.invocation_shape(args, |index| {
                ctx.cmd_arg_braced.get(index).copied().unwrap_or(false)
            });
            ctx.require_site_binding(&site, &shape);
            return true;
        }
    }

    // Some typed inline hooks are shared with value position. Their command
    // statement bridge owns the narrower applicability check and trailing
    // result discard; unsupported hook variants safely fall through here.
    ctx.try_inline_statement_codegen(cmd, args, tokens)
}

/// Return the registry hook and binding identity available to the bytecode
/// emitter before its command-specific shape guard runs.
fn resolved_codegen_hook(
    ctx: &CodegenCtx,
    cmd: &str,
    args: &[String],
) -> Option<(CodegenHookId, SiteBinding)> {
    if ctx.plain_command_dispatch {
        return None;
    }
    registry_codegen_hook(ctx, cmd, args)
}

/// Resolve the registry-owned typed hook for this exact command shape without
/// applying a compilation unit's conservative source-level trust summary.
///
/// The registry/profile answer is the semantic fact. Both specialised
/// statements and generic value-position surrogates retain the returned
/// binding, so the VM can admit or deoptimise the artifact against the live
/// command table. That runtime proof is more precise than rejecting a hook
/// merely because another procedure in the same source can mutate its name.
fn registry_codegen_hook(
    ctx: &CodegenCtx,
    cmd: &str,
    args: &[String],
) -> Option<(CodegenHookId, SiteBinding)> {
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    // The registry's own point: a
    // profile-built registry suppresses the specialised emission of a
    // command its release does not have, keeping it on the generic invoke
    // where the runtime's availability gate can reject it.
    let resolved = ctx
        .registry
        .resolve_call(cmd, &arg_refs, ctx.registry.own_surface_query())?;
    let hook = resolved.codegen_hook?;
    if ctx.release_invokes_builtin(
        resolved.spec.name,
        resolved.sub.map(|sub| sub.name),
        args.len(),
    ) {
        return None;
    }
    // The builtin a pack command is, when the hook is that builtin's own
    // (`alias_of`, the one admissible source): the VM's alias hop resolves
    // the pack name to the target, so recording the target is what lets the
    // specialised site be admitted at all, and the pack facts behind the
    // claim travel with it. Everything else records its own name.
    let site = ctx.stamped_binding(
        cmd,
        &arg_refs,
        &resolved,
        tcl_registry::codegen_stamp::CodegenStamp::Codegen(hook),
    );
    Some((hook, site))
}

/// Binding assumed when this exact command shape would use a typed bytecode
/// hook in statement position.
///
/// Whole-command substitutions deliberately use a yieldable generic invoke,
/// but C Tcl has already entered a command whose compile hook accepted that
/// shape. Probe the same dispatcher in an isolated context so the surrogate
/// inherits the hook's one authoritative applicability guard rather than a
/// second command/arity table. The probe's local table holds the compiled
/// locals the hook's emission makes.
pub(crate) fn applicable_codegen_binding(
    ctx: &CodegenCtx,
    cmd: &str,
    args: &[String],
) -> Option<(SiteBinding, tcl_bytecode::LocalVarTable)> {
    if ctx.plain_command_dispatch {
        return None;
    }
    let (hook, site) = registry_codegen_hook(ctx, cmd, args)?;
    let mut probe = CodegenCtx::new(ctx.is_proc, &[], ctx.registry);
    probe.numbers = ctx.numbers;
    probe.escapes = ctx.escapes;
    probe.braced_var = ctx.braced_var;
    probe.dialect = ctx.dialect;
    probe.cmd_arg_braced.clone_from(&ctx.cmd_arg_braced);
    probe.current_span = ctx.current_span;
    probe.current_span_is_command = ctx.current_span_is_command;
    probe.direct_commands.clone_from(&ctx.direct_commands);
    let mut used_generic_invoke = false;
    let applies = dispatch_codegen_hook(hook, &mut probe, cmd, args, &mut used_generic_invoke);
    applies.then_some((site, probe.lvt))
}

/// Dispatch a typed [`CodegenHookId`] to its emitter.
///
/// Public so external pipelines (tests, future LSP feature
/// providers) can reuse the per-hook implementations without
/// duplicating the table.
pub fn dispatch_codegen_hook(
    hook: CodegenHookId,
    ctx: &mut CodegenCtx,
    cmd: &str,
    args: &[String],
    used_generic_invoke: &mut bool,
) -> bool {
    match hook {
        CodegenHookId::Lassign => lassign(ctx, args),
        CodegenHookId::Llength => llength(ctx, args),
        CodegenHookId::Lrange => lrange(ctx, args),
        CodegenHookId::Linsert => linsert(ctx, args),
        CodegenHookId::Lset => lset(ctx, args),
        CodegenHookId::Dict => dict(ctx, args),
        CodegenHookId::Array => array(ctx, cmd, args),
        CodegenHookId::Namespace => namespace_cmd(ctx, args, used_generic_invoke),
        CodegenHookId::Append => append_cmd(ctx, args),
        CodegenHookId::Lappend => lappend_cmd(ctx, args),
        CodegenHookId::Unset => unset_cmd(ctx, args),
        CodegenHookId::Tailcall => tailcall_cmd(ctx, args),
        CodegenHookId::Concat => concat_cmd(ctx, args),
        CodegenHookId::Global => global_cmd(ctx, args),
        CodegenHookId::Upvar => upvar_cmd(ctx, args),
        CodegenHookId::Set => set_cmd(ctx, args),
        CodegenHookId::ArraySet => array_set(ctx, cmd, args),
        CodegenHookId::ArrayExists if args.len() != 2 => array(ctx, cmd, args),
        CodegenHookId::ArrayUnset if !matches!(args.len(), 2 | 3) => array(ctx, cmd, args),
        CodegenHookId::ArrayExists | CodegenHookId::ArrayUnset => array_local(ctx, args, 2),
        CodegenHookId::Variable => variable_locals(ctx, args),
        CodegenHookId::NamespaceUpvar => namespace_upvar_locals(ctx, args),
    }
}

// list

/// `llength $list` → `emit_word list; LIST_LENGTH; POP`.
fn llength(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() != 1 {
        return false;
    }
    ctx.emit_word_arg(0, &args[0]);
    ctx.emit(Op::LIST_LENGTH, vec![]);
    ctx.emit(Op::POP, vec![]);
    true
}

/// `lassign list var1 var2 ...` → load the list, then for each var:
/// push varname; `OVER 1`; `LIST_INDEX_IMM i`; `STORE_STK`; `POP`.
/// Final: `LIST_RANGE_IMM <num_vars> end`; `POP`.
fn lassign(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() < 2 {
        return false;
    }
    ctx.emit_word_arg(0, &args[0]);
    let var_names = &args[1..];
    for (i, var) in var_names.iter().enumerate() {
        ctx.intern_compiled_local(var);
        ctx.emit_word_arg(i + 1, var);
        ctx.emit(Op::OVER, vec![Operand::Imm(1)]);
        ctx.emit(Op::LIST_INDEX_IMM, vec![Operand::Imm(bytecode_imm(i))]);
        ctx.emit(named_target_op(ctx, i + 1, var, Op::STORE_STK), vec![]);
        ctx.emit(Op::POP, vec![]);
    }
    ctx.emit(
        Op::LIST_RANGE_IMM,
        vec![
            Operand::Imm(bytecode_imm(var_names.len())),
            Operand::Imm(INDEX_END),
        ],
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// The instruction for `general` on the variable the word `word`, at `index`,
/// names on the stack.
fn named_target_op(ctx: &CodegenCtx, index: usize, word: &str, general: Op) -> Op {
    let literal = ctx.cmd_arg_braced.get(index).copied().unwrap_or(false)
        || !(tcl_syntax::naming::word_is_dynamic(word, false) || word.contains('\\'));
    if literal && !crate::codegen::values::is_array_ref(word) {
        ctx.named_scalar_op(general)
    } else {
        general
    }
}

/// `lrange list first last` — emits `LIST_RANGE_IMM` when both
/// indices are compile-time constants (integers or `end[-N]`).
/// Mixed or non-constant indices fall back to the generic invoke.
fn lrange(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() != 3 {
        return false;
    }
    let Some(start_idx) = ctx.literal_index_imm(&args[1]) else {
        return false;
    };
    let Some(end_idx) = ctx.literal_index_imm(&args[2]) else {
        return false;
    };
    ctx.emit_word_arg(0, &args[0]);
    ctx.emit(
        Op::LIST_RANGE_IMM,
        vec![Operand::Imm(start_idx), Operand::Imm(end_idx)],
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// `linsert list index element ...` — emits `LREPLACE4 N 2` where
/// the final `2` operand distinguishes insert from replace in the
/// shared lreplace opcode family.
fn linsert(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() < 2 {
        return false;
    }
    if ctx.vm_release().splices_linsert() {
        let Some(at) = ctx.linsert_splice_index(&args[1]) else {
            return false;
        };
        ctx.emit_word_arg(0, &args[0]);
        for (i, a) in args.iter().enumerate().skip(2) {
            ctx.emit_word_arg(i, a);
        }
        ctx.emit_linsert_splice(at, args.len() - 2);
        ctx.emit(Op::POP, vec![]);
        return true;
    }
    let respelt = ctx.compiled_index_words(
        tcl_cmd_core::index::IndexCompiler::Linsert,
        &[args[1].as_str()],
    );
    for (i, a) in args.iter().enumerate() {
        match respelt[0].filter(|_| i == 1) {
            Some(compiled) => ctx.push_lit_exact(compiled),
            None => ctx.emit_word_arg(i, a),
        }
    }
    ctx.emit(
        Op::LREPLACE4,
        vec![Operand::Imm(bytecode_imm(args.len())), Operand::Imm(2)],
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// `lset varname ?index ...? newvalue` — proc-context with a
/// simple (non-qualified) variable name compiles to
/// `loadScalar1 SLOT; LSET_LIST | LSET_FLAT; storeScalar1 SLOT`;
/// everything else uses stack-based `loadStk` / `storeStk`.
fn lset(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() < 3 {
        // `lset varName newValue` compiles too, its variable a compiled local.
        if let [var, _] = args {
            ctx.intern_compiled_local(var);
        }
        return false;
    }
    let var_name = &args[0];
    let index_count = args.len() - 2;

    if let Some(var_name) = scalar_target(ctx, 0, var_name) {
        let slot = ctx.lvt.intern(&var_name);
        for (i, word) in args.iter().enumerate().skip(1) {
            ctx.emit_word_arg(i, word);
        }
        let load_op = if slot < 256 {
            Op::LOAD_SCALAR1
        } else {
            Op::LOAD_SCALAR4
        };
        ctx.emit_comment(
            load_op,
            vec![Operand::Imm(i32::try_from(slot).unwrap_or(i32::MAX))],
            &format!("var \"{var_name}\""),
        );
        if index_count >= 2 {
            ctx.emit(
                Op::LSET_FLAT,
                vec![Operand::Imm(bytecode_imm(index_count + 2))],
            );
        } else {
            ctx.emit(Op::LSET_LIST, vec![]);
        }
        let op = if slot < 256 {
            Op::STORE_SCALAR1
        } else {
            Op::STORE_SCALAR4
        };
        ctx.emit_comment(
            op,
            vec![Operand::Imm(i32::try_from(slot).unwrap_or(i32::MAX))],
            &format!("var \"{var_name}\""),
        );
    } else {
        // Anything but a local scalar: stack-based form with OVER to duplicate
        // the variable reference onto the top of stack so loadStk finds it. A single
        // index uses `LSET_LIST` (the index arg is itself an index *path*, so
        // `lset l {1 0} v` works); two or more indices are flat, so they use
        // `LSET_FLAT N` like the proc path — otherwise only the last index would
        // reach `LSET_LIST`.
        ctx.intern_compiled_local(var_name);
        for (i, word) in args.iter().enumerate() {
            ctx.emit_word_arg(i, word);
        }
        ctx.emit(Op::OVER, vec![Operand::Imm(bytecode_imm(index_count + 1))]);
        ctx.emit(named_target_op(ctx, 0, var_name, Op::LOAD_STK), vec![]);
        if index_count >= 2 {
            ctx.emit(
                Op::LSET_FLAT,
                vec![Operand::Imm(bytecode_imm(index_count + 2))],
            );
        } else {
            ctx.emit(Op::LSET_LIST, vec![]);
        }
        ctx.emit(named_target_op(ctx, 0, var_name, Op::STORE_STK), vec![]);
    }
    ctx.emit(Op::POP, vec![]);
    true
}

// dict

/// `dict SUBCOMMAND …` — dispatch to a handful of specialised
/// opcodes when the target variable is a proc-local (non-qualified)
/// scalar. Falls back to the generic invoke otherwise.
///
/// Covered subcommands:
/// - `dict set var k1 ?k2 …? value` — `DICT_SET N slot`.
/// - `dict unset var k1 ?k2 …?` — `DICT_UNSET N slot`.
/// - `dict incr var key ?amount?` — `DICT_INCR_IMM amt slot`.
/// - `dict append var key value` — `DICT_APPEND slot`.
/// - `dict lappend var key value` — `DICT_LAPPEND slot`.
fn dict(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() < 2 {
        return false;
    }
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    // The member an abbreviation selects.
    let sub = ctx
        .registry
        .resolve_call("dict", &words, ctx.registry.own_surface_query())
        .and_then(|resolved| resolved.sub)
        .map_or(words[0], |sub| sub.name);
    let rest = &args[1..];

    // Non-proc (or qualified-var) mutating `dict` subcommand → the top-level
    // ensemble-rewrite `INVOKE_REPLACE` form (see [`dict_ensemble`]); the
    // proc-local scalar path below keeps its specialised `DICT_*` opcodes.
    let local = scalar_target(ctx, 1, &rest[0]);
    if local.is_none() && matches!(sub, "set" | "unset" | "incr" | "append" | "lappend") {
        if !ctx.vm_release().has_invoke_replace() {
            return false;
        }
        dict_ensemble(ctx, sub, rest);
        return true;
    }

    let Some(var_name) = local.filter(|_| args.len() >= 3) else {
        return false;
    };
    let var_name = var_name.as_str();

    // A script word with a substitution is not compiled with the command
    // (C's `TclCompileDictUpdateCmd`/`TclCompileDictWithCmd` decline it): its
    // value is the script, evaluated at run time.
    let last = args.len() - 1;
    let script_is_literal = ctx.cmd_arg_braced.get(last).copied().unwrap_or(false)
        || !(tcl_syntax::naming::word_is_dynamic(&args[last], false) || args[last].contains('\\'));
    let discard = |ctx: &mut CodegenCtx| {
        ctx.emit(Op::POP, vec![]);
        true
    };
    match sub {
        "set" if rest.len() >= 3 => dict_set(ctx, var_name, rest),
        "unset" if rest.len() >= 2 => dict_unset(ctx, var_name, rest),
        "incr" if matches!(rest.len(), 2 | 3) => dict_incr(ctx, var_name, rest),
        "append" if rest.len() == 3 => dict_append(ctx, var_name, rest),
        "lappend" if rest.len() == 3 => dict_lappend(ctx, var_name, rest),
        // `dict update var k1 v1 ?k2 v2 …? body` and `dict with var body`
        // compile inline (C Tcl's `dictUpdateStart`/`dictExpand` machinery) when
        // the body is straight-line; otherwise fall through to the runtime
        // invoke. The path form of `dict with` (`rest.len() > 2`) is not inlined.
        // The inline emitters take their variables by spelling, so a name an
        // escape or substitution spells is left to the runtime.
        "update"
            if script_is_literal
                && rest.len() >= 4
                && rest.len().is_multiple_of(2)
                && var_name == rest[0]
                && (2..rest.len()).step_by(2).all(|i| {
                    scalar_target(ctx, i + 1, &rest[i]).as_deref() == Some(rest[i].as_str())
                }) =>
        {
            ctx.emit_dict_update(rest) && discard(ctx)
        }
        "with"
            if script_is_literal
                && rest.len() == 2
                && var_name == rest[0]
                && ctx.vm_release() >= tcl_dialect::TclVersion::V8_6 =>
        {
            ctx.emit_dict_with(&rest[0], &rest[1]) && discard(ctx)
        }
        _ => false,
    }
}

/// `dict set var k1 ?k2 …? value` → `DICT_SET N slot`.
fn dict_set(ctx: &mut CodegenCtx, var_name: &str, rest: &[String]) -> bool {
    let keys = &rest[1..rest.len() - 1];
    let slot = ctx.lvt.intern(var_name);
    for (i, word) in rest.iter().enumerate().skip(1) {
        ctx.emit_word_arg(i + 1, word);
    }
    ctx.emit_comment(
        Op::DICT_SET,
        vec![
            Operand::Imm(bytecode_imm(keys.len())),
            Operand::Imm(bytecode_imm(slot)),
        ],
        &format!("var \"{var_name}\""),
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// `dict unset var k1 ?k2 …?` → `DICT_UNSET N slot`.
fn dict_unset(ctx: &mut CodegenCtx, var_name: &str, rest: &[String]) -> bool {
    let keys = &rest[1..];
    let slot = ctx.lvt.intern(var_name);
    for (i, key) in keys.iter().enumerate() {
        ctx.emit_word_arg(i + 2, key);
    }
    ctx.emit_comment(
        Op::DICT_UNSET,
        vec![
            Operand::Imm(bytecode_imm(keys.len())),
            Operand::Imm(bytecode_imm(slot)),
        ],
        &format!("var \"{var_name}\""),
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// `dict incr var key ?amount?` → `DICT_INCR_IMM amt slot`.
fn dict_incr(ctx: &mut CodegenCtx, var_name: &str, rest: &[String]) -> bool {
    let key = &rest[1];
    let amount: i32 = if rest.len() == 3 {
        match rest[2].parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        }
    } else {
        1
    };
    let slot = ctx.lvt.intern(var_name);
    ctx.emit_word_arg(2, key);
    ctx.emit_comment(
        Op::DICT_INCR_IMM,
        vec![Operand::Imm(amount), Operand::Imm(bytecode_imm(slot))],
        &format!("var \"{var_name}\""),
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// `dict append var key value` → `DICT_APPEND slot`.
fn dict_append(ctx: &mut CodegenCtx, var_name: &str, rest: &[String]) -> bool {
    let key = &rest[1];
    let value = &rest[2];
    let slot = ctx.lvt.intern(var_name);
    ctx.emit_word_arg(2, key);
    ctx.emit_word_arg(3, value);
    ctx.emit_comment(
        Op::DICT_APPEND,
        vec![Operand::Imm(bytecode_imm(slot))],
        &format!("var \"{var_name}\""),
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// `dict lappend var key value` → `DICT_LAPPEND slot`.
fn dict_lappend(ctx: &mut CodegenCtx, var_name: &str, rest: &[String]) -> bool {
    let key = &rest[1];
    let value = &rest[2];
    let slot = ctx.lvt.intern(var_name);
    ctx.emit_word_arg(2, key);
    ctx.emit_word_arg(3, value);
    ctx.emit_comment(
        Op::DICT_LAPPEND,
        vec![Operand::Imm(bytecode_imm(slot))],
        &format!("var \"{var_name}\""),
    );
    ctx.emit(Op::POP, vec![]);
    true
}

/// Emit a top-level mutating `dict <sub> …` as the ensemble-rewrite
/// `INVOKE_REPLACE` form tclsh uses (`push dict <sub> <args…> ::tcl::dict::<sub>;
/// invokeReplace objc 2`). `sub_args` is the words after the subcommand (e.g.
/// the var name, keys, value); `sub` must have a registered
/// `::tcl::dict::<sub>` implementation.
fn dict_ensemble(ctx: &mut CodegenCtx, sub: &str, sub_args: &[String]) {
    ctx.push_lit("dict");
    ctx.push_lit(sub);
    for (i, a) in sub_args.iter().enumerate() {
        ctx.emit_word_arg(i + 1, a);
    }
    ctx.push_lit(&format!("::tcl::dict::{sub}"));
    let objc = bytecode_imm(2 + sub_args.len());
    ctx.emit(
        Op::INVOKE_REPLACE,
        vec![Operand::Imm(objc), Operand::Imm(2)],
    );
    ctx.emit(Op::POP, vec![]);
    ctx.seen_generic_invoke = true;
}

// namespace

/// `namespace eval ns body` — C Tcl compiles the ensemble to the
/// `invokeReplace` rewrite of `::tcl::namespace::eval`: it pushes the original
/// words (`namespace eval ns body`) followed by the resolved implementation
/// name, then `invokeReplace objc 2` replaces the two-word `namespace eval`
/// prefix with `::tcl::namespace::eval` at runtime. The body is pushed as an
/// unparsed literal (it is not compiled). Mirrors [`dict_ensemble`]. Other
/// `namespace` subcommands fall through to the generic invoke, as does `eval`
/// before 8.6, where `namespace` is no ensemble.
fn namespace_cmd(ctx: &mut CodegenCtx, args: &[String], used_generic_invoke: &mut bool) -> bool {
    // `namespace eval ns body ...` → args = [eval, ns, body, ...]. C Tcl uses
    // the ensemble-rewrite form for the `eval` subcommand with a namespace and
    // at least one body word, whether the body is a braced literal, a dynamic
    // `$body`, or several words concatenated into the script.
    if !ctx.vm_release().has_invoke_replace()
        || args.first().map(String::as_str) != Some("eval")
        || args.len() < 3
    {
        return false;
    }
    ctx.push_lit("namespace");
    ctx.push_lit("eval");
    // Push the namespace and every body word exactly as the generic path would:
    // `emit_word_arg` reads `cmd_arg_braced[idx]` (arg 0 is `eval`), so args[i]
    // is original index `i` — a braced body word is pushed verbatim, a dynamic
    // `$body` is interpolated.
    for (i, a) in args.iter().enumerate().skip(1) {
        ctx.emit_word_arg(i, a);
    }
    ctx.push_lit("::tcl::namespace::eval");
    // objc = all original words (`namespace eval ns body ...`); replace the
    // two-word `namespace eval` prefix with the resolved implementation.
    let objc = bytecode_imm(1 + args.len());
    ctx.emit(
        Op::INVOKE_REPLACE,
        vec![Operand::Imm(objc), Operand::Imm(2)],
    );
    ctx.emit(Op::POP, vec![]);
    ctx.seen_generic_invoke = true;
    *used_generic_invoke = true;
    true
}

// array

/// `array <sub> ...` from 8.6, where `array` is an ensemble.
///
/// `TclCompileEnsemble` (tclEnsemble.c) maps a literal subcommand word,
/// exactly or by unique prefix, to `::tcl::array::<sub>`. A subcommand whose
/// `TclCompileBasic*ArgCmd` accepts the argument count invokes that command
/// directly; a count it rejects goes through `invokeReplace` of the
/// subcommand, and a word naming no subcommand through `invokeReplace` of
/// `::array`. A subcommand with a compiler of its own ([`has_own_compiler`]) is
/// left to it.
fn array(ctx: &mut CodegenCtx, cmd: &str, args: &[String]) -> bool {
    if !ctx.vm_release().has_array_ensemble() {
        return false;
    }
    let Some(sub) = array_subcommand(ctx, args) else {
        array_invoke_replace(ctx, cmd, args, None);
        return true;
    };
    let rest = &args[1..];
    if !array_arity_accepts(sub, rest.len()) {
        array_invoke_replace(ctx, cmd, args, Some(sub.name));
        return true;
    }
    if has_own_compiler(ctx, sub) {
        return false;
    }
    invoke_array_implementation(ctx, sub.name, rest)
}

/// The `array` subcommand a literal first word resolves to in this release.
fn array_subcommand(
    ctx: &CodegenCtx,
    args: &[String],
) -> Option<&'static tcl_registry::SubCommand> {
    let word = args.first()?;
    let literal = ctx.cmd_arg_braced.first().copied().unwrap_or(false)
        || !(tcl_syntax::naming::word_is_dynamic(word, false) || word.contains('\\'));
    if !literal {
        return None;
    }
    ctx.registry
        .get("array")?
        .resolve_subcommand_for_dialect(word, ctx.registry.own_surface_query())
}

/// Whether `sub` compiles through a codegen hook of its own at this release
/// (`TclCompileArrayExistsCmd`, `TclCompileArraySetCmd`,
/// `TclCompileArrayUnsetCmd`) rather than `TclCompileBasic*ArgCmd`.
fn has_own_compiler(ctx: &CodegenCtx, sub: &tcl_registry::SubCommand) -> bool {
    matches!(
        sub.codegen_hook_selection(ctx.registry.own_surface_query().as_ref()),
        StampSelection::Stamp(_)
    )
}

fn array_arity_accepts(sub: &tcl_registry::SubCommand, count: usize) -> bool {
    u16::try_from(count).is_ok_and(|count| sub.arity.accepts(count))
}

/// `CompileToInvokedCommand`: push the words, the subcommand's resolved name
/// in place of its word, then the implementation, and `invokeReplace` the
/// `array <sub>` prefix with it — or `array` alone with `::array` when no
/// subcommand resolved.
fn array_invoke_replace(ctx: &mut CodegenCtx, cmd: &str, args: &[String], sub: Option<&str>) {
    ctx.push_lit(cmd);
    for (i, a) in args.iter().enumerate() {
        match sub {
            Some(name) if i == 0 => ctx.push_lit(name),
            _ => ctx.emit_word_arg(i, a),
        }
    }
    let (implementation, replaced) = match sub {
        Some(name) => (format!("::tcl::array::{name}"), 2),
        None => ("::array".to_owned(), 1),
    };
    ctx.push_lit(&implementation);
    ctx.emit(
        Op::INVOKE_REPLACE,
        vec![
            Operand::Imm(bytecode_imm(1 + args.len())),
            Operand::Imm(replaced),
        ],
    );
    ctx.emit(Op::POP, vec![]);
    ctx.seen_generic_invoke = true;
}

/// Invoke `::tcl::array::<sub>` with `rest`, as `TclCompileEnsemble` compiles
/// a subcommand it cannot compile inline; 8.5's `array` is no ensemble.
fn invoke_array_implementation(ctx: &mut CodegenCtx, sub: &str, rest: &[String]) -> bool {
    if !ctx.vm_release().has_array_ensemble() || rest.is_empty() {
        return false;
    }
    let implementation = format!("::tcl::array::{sub}");
    let words: Vec<(&str, bool)> = rest
        .iter()
        .enumerate()
        .map(|(i, word)| {
            let braced = ctx.cmd_arg_braced.get(i + 1).copied().unwrap_or(false);
            (word.as_str(), braced)
        })
        .collect();
    // The script may be a substitution the release compiles in a procedure.
    let release_compiled = ctx.release_compiled(&implementation, &words);
    ctx.push_lit(&implementation);
    for (i, a) in rest.iter().enumerate() {
        ctx.emit_word_arg(i + 1, a);
    }
    let n_args = bytecode_imm(1 + rest.len());
    let op = if n_args < 256 {
        Op::INVOKE_STK1
    } else {
        Op::INVOKE_STK4
    };
    let invoke = ctx.emit(op, vec![Operand::Imm(n_args)]);
    ctx.instructions[invoke].release_compiled = release_compiled;
    ctx.emit(Op::POP, vec![]);
    ctx.seen_generic_invoke = true;
    true
}

/// `set varName` — the load `TclCompileSetCmd` compiles the one-word form
/// to. The two-word form is lowered as an assignment before it gets here.
fn set_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    let [var] = args else {
        return false;
    };
    let Some(target) = local_target(ctx, 0, var) else {
        return false;
    };
    ctx.load_target(&target);
    ctx.emit(Op::POP, vec![]);
    true
}

/// `array set arrayName list`: compiled in a procedure, and at the top level
/// for an empty literal list (`TclCompileArraySetCmd`); otherwise invoked
/// through `::tcl::array::set`.
fn array_set(ctx: &mut CodegenCtx, cmd: &str, args: &[String]) -> bool {
    if args.len() != 3 {
        return array(ctx, cmd, args);
    }
    if ctx.compiles_locals() || (args.len() == 3 && args[2].is_empty()) {
        return array_local(ctx, args, 3);
    }
    invoke_array_implementation(ctx, "set", &args[1..])
}

/// `array exists arrayName`, `array set arrayName list` and `array unset
/// arrayName`, `words` long with the subcommand: 8.6 compiles each, making the
/// array a compiled local; the command itself runs here.
fn array_local(ctx: &mut CodegenCtx, args: &[String], words: usize) -> bool {
    if args.len() == words {
        ctx.intern_compiled_local(&args[1]);
    }
    false
}

/// `variable name ?value name value ...?` — `TclCompileVariableCmd` makes
/// the tail of each name a compiled local, up to the first that cannot be
/// one; the command itself runs here.
fn variable_locals(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    for name in args.iter().step_by(2) {
        let tail = name.rsplit("::").next().unwrap_or_default();
        if tail.is_empty() || split_array_ref(tail).is_some() {
            break;
        }
        ctx.intern_compiled_local(tail);
    }
    false
}

/// `namespace upvar ns otherVar myVar ...` — `TclCompileNamespaceUpvarCmd`
/// takes whole pairs and makes each `myVar` a compiled local, up to the first
/// that cannot be one; the command itself runs here.
fn namespace_upvar_locals(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() >= 4 && args.len().is_multiple_of(2) {
        for name in args.iter().skip(3).step_by(2) {
            if !is_compilable_local(ctx, name) {
                break;
            }
            // `LocalScalarFromToken` makes an element's array a local, and
            // stops the compile there.
            ctx.intern_compiled_local(name);
            if split_array_ref(name).is_some() {
                break;
            }
        }
    }
    false
}

// append / lappend

/// The compiled local the name word `args[index]` refers to, as
/// [`CodegenCtx::local_store_target`] resolves it.
fn local_target(ctx: &CodegenCtx, index: usize, word: &str) -> Option<StoreTarget> {
    let braced = ctx.cmd_arg_braced.get(index).copied().unwrap_or(false);
    ctx.local_store_target(word, braced)
}

/// The name of the compiled *scalar* `args[index]` refers to.
///
/// The link commands (`global`, `upvar`) mirror C's `LocalScalar`
/// (`tclCompCmds.c` — `TclPushVarName` with `TCL_NO_ELEMENT`, which answers -1
/// and abandons the compile for an element-looking name). It is not a nicety:
/// the link is the *point* at which C reports `bad variable name "…": can't
/// create a scalar variable that looks like an array element`, and that report
/// lives in the commands. Compiling these names to `nsupvar`/`upvar` would
/// silently create the mislinked variable instead. A relative qualified name
/// (`ns::x`) is not a local either.
/// `append`/`lappend`/`unset` take [`local_target`] — they have real element
/// opcodes.
fn scalar_target(ctx: &CodegenCtx, index: usize, word: &str) -> Option<String> {
    local_target(ctx, index, word)
        .map(|target| target.name)
        .filter(|name| split_array_ref(name).is_none() && !names_namespace_variable(name))
}

/// True when `var` names a variable codegen can resolve to a compiled
/// local — a proc context, a plain (non-`::`-qualified) name, and not a
/// dynamic `$…` / `[…]` reference.
fn is_compilable_local(ctx: &CodegenCtx, var: &str) -> bool {
    ctx.compiles_locals() && !is_qualified(var) && !var.starts_with('$') && !var.starts_with('[')
}

/// `append varName value ...` — statement-position specialisation for a
/// proc-local variable. A single value emits `appendScalar`/`appendArray`;
/// multiple scalar values push all, `reverse N`, then `appendScalar; pop`
/// per value (mirroring C Tcl's `TclCompileAppendCmd`). Toplevel, qualified,
/// dynamic, and multi-value array forms fall back to the generic invoke.
fn append_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    let Some(target) = args.first().and_then(|word| local_target(ctx, 0, word)) else {
        return false;
    };
    if args.len() == 1 {
        // `append varName` compiles as `set varName` does: a load.
        ctx.load_target(&target);
        ctx.emit(Op::POP, vec![]);
        return true;
    }
    let var = target.name.as_str();
    let values = &args[1..];

    if let Some((base, _)) = split_array_ref(var) {
        if values.len() != 1 {
            return false;
        }
        let slot = ctx.lvt.intern(base);
        let op = if slot < 256 {
            Op::APPEND_ARRAY1
        } else {
            Op::APPEND_ARRAY4
        };
        ctx.push_var_ref(var, target.key_is_literal);
        ctx.emit_word_arg(1, &values[0]);
        ctx.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{base}\""),
        );
        ctx.emit(Op::POP, vec![]);
        return true;
    }

    let slot = ctx.lvt.intern(var);
    let op = if slot < 256 {
        Op::APPEND_SCALAR1
    } else {
        Op::APPEND_SCALAR4
    };
    if values.len() == 1 {
        ctx.emit_word_arg(1, &values[0]);
        ctx.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{var}\""),
        );
        ctx.emit(Op::POP, vec![]);
    } else {
        for (i, v) in values.iter().enumerate() {
            ctx.emit_word_arg(i + 1, v);
        }
        ctx.emit(Op::REVERSE, vec![Operand::Imm(bytecode_imm(values.len()))]);
        for _ in values {
            ctx.emit_comment(
                op,
                vec![Operand::Imm(bytecode_imm(slot))],
                &format!("var \"{var}\""),
            );
            ctx.emit(Op::POP, vec![]);
        }
    }
    true
}

/// `lappend varName value ...` — statement-position specialisation for a
/// proc-local variable. A single value emits `lappendScalar`/`lappendArray`;
/// multiple scalar values build a list (`list N`) and emit `lappendList`
/// (mirroring C Tcl's `TclCompileLappendCmd`). Toplevel, qualified, dynamic,
/// and multi-value array forms fall back to the generic invoke.
fn lappend_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.len() < 2 {
        return false;
    }
    let Some(target) = local_target(ctx, 0, &args[0]) else {
        return false;
    };
    let var = target.name.as_str();
    let values = &args[1..];

    if let Some((base, _)) = split_array_ref(var) {
        if values.len() != 1 {
            return false;
        }
        let slot = ctx.lvt.intern(base);
        let op = if slot < 256 {
            Op::LAPPEND_ARRAY1
        } else {
            Op::LAPPEND_ARRAY4
        };
        ctx.push_var_ref(var, target.key_is_literal);
        ctx.emit_word_arg(1, &values[0]);
        ctx.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{base}\""),
        );
        ctx.emit(Op::POP, vec![]);
        return true;
    }

    let slot = ctx.lvt.intern(var);
    if values.len() == 1 {
        ctx.emit_word_arg(1, &values[0]);
        let op = if slot < 256 {
            Op::LAPPEND_SCALAR1
        } else {
            Op::LAPPEND_SCALAR4
        };
        ctx.emit_comment(
            op,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{var}\""),
        );
    } else {
        for (i, v) in values.iter().enumerate() {
            ctx.emit_word_arg(i + 1, v);
        }
        ctx.emit(Op::LIST, vec![Operand::Imm(bytecode_imm(values.len()))]);
        ctx.emit_comment(
            Op::LAPPEND_LIST,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{var}\""),
        );
    }
    ctx.emit(Op::POP, vec![]);
    true
}

// unset

/// `unset ?-nocomplain? ?--? name ...` — statement-position specialisation
/// in a proc body. Each variable unsets via `unsetScalar`/`unsetArray`
/// (compiled locals) or `unsetStk` (qualified / dynamic names); the command's
/// empty-string result is then `push ""; pop` (folded to `nop`s mid-body, or
/// the bare `push ""` return in tail position). Mirrors C Tcl's
/// `TclCompileUnsetCmd`, which before 9.0 compiles none outside a procedure
/// body. There, only one that names an element, which a trace callback sees
/// split, departs from the generic invoke.
fn unset_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if !ctx.compiles_locals()
        && (ctx.in_direct_command()
            || ctx.vm_release() < tcl_dialect::TclVersion::V9_0
            || !(0..args.len()).any(|i| literal_element(ctx, i, &args[i]).is_some()))
    {
        return false;
    }
    // A leading word built at run time may turn out to be an option.
    let option = |index: usize| {
        let word = args.get(index)?;
        let braced = ctx.cmd_arg_braced.get(index).copied().unwrap_or(false);
        if !braced && ctx.has_unescaped_subst(word) {
            return word.starts_with(['$', '[', '\\', '-']).then_some(None);
        }
        Some(Some(ctx.store_target(word, braced).name))
    };
    // Leading options: `-nocomplain` clears the complain flag; `--` ends
    // option parsing. The flag operand is 1 (complain) unless suppressed.
    let mut flags: i32 = 1;
    let mut first = 0;
    for (name, complain) in [("-nocomplain", 0), ("--", 1)] {
        match option(first) {
            Some(None) => return false,
            Some(Some(word)) if word == name => {
                flags &= complain;
                first += 1;
            }
            _ => {}
        }
    }
    if first == args.len() {
        return false;
    }
    for (i, word) in args.iter().enumerate().skip(first) {
        if let Some(target) = local_target(ctx, i, word) {
            let name = target.name.as_str();
            if let Some((base, _)) = split_array_ref(name) {
                let slot = ctx.lvt.intern(base);
                ctx.push_var_ref(name, target.key_is_literal);
                ctx.emit_comment(
                    Op::UNSET_ARRAY,
                    vec![Operand::Imm(flags), Operand::Imm(bytecode_imm(slot))],
                    &format!("var \"{base}\""),
                );
            } else {
                let slot = ctx.lvt.intern(name);
                ctx.emit_comment(
                    Op::UNSET_SCALAR,
                    vec![Operand::Imm(flags), Operand::Imm(bytecode_imm(slot))],
                    &format!("var \"{name}\""),
                );
            }
        } else if let Some((name, key_is_literal)) = literal_element(ctx, i, word) {
            ctx.push_name_halves(&name, key_is_literal);
            ctx.emit(Op::UNSET_ARRAY_STK, vec![Operand::Imm(flags)]);
        } else {
            // Qualified or dynamic name: push it and use the stack form.
            ctx.emit_word_arg(i, word);
            ctx.emit(Op::UNSET_STK, vec![Operand::Imm(flags)]);
        }
    }
    ctx.push_lit("");
    ctx.emit(Op::POP, vec![]);
    true
}

/// The element of a literally named array that `word`, argument `index`,
/// spells, with whether its key is literal too. As C divides the written
/// word, an escaped parenthesis divides it only once it is built.
pub(in crate::codegen) fn literal_element(
    ctx: &CodegenCtx,
    index: usize,
    word: &str,
) -> Option<(String, bool)> {
    let braced = ctx.cmd_arg_braced.get(index).copied().unwrap_or(false);
    let (base, key) = split_array_ref(word)?;
    if !braced && (base.contains('\\') || key.ends_with('\\') || ctx.has_unescaped_subst(base)) {
        return None;
    }
    let target = ctx.store_target(word, braced);
    Some((target.name, target.key_is_literal))
}

// tailcall

/// `tailcall command ?arg ...?` — push the literal `"tailcall"` word (the
/// current namespace from 9.1), then each argument, and emit `tailcall N`
/// where N counts that prefix plus the arguments (mirroring C Tcl's
/// `TclCompileTailcallCmd`). The result is popped at statement level
/// (dropped into `done` in tail position). `tailcall` with no arguments
/// falls back to the generic invoke.
fn tailcall_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.is_empty() {
        return false;
    }
    if ctx.vm_release().tailcall_pushes_namespace() {
        ctx.emit(Op::CURRENT_NAMESPACE, vec![]);
    } else {
        ctx.push_lit("tailcall");
    }
    for (i, a) in args.iter().enumerate() {
        ctx.emit_word_arg(i, a);
    }
    ctx.emit(
        Op::TAILCALL,
        vec![Operand::Imm(bytecode_imm(1 + args.len()))],
    );
    ctx.emit(Op::POP, vec![]);
    true
}

// concat

/// `concat ?arg ...?` — const-fold when every argument is a plain literal
/// (trim each, drop the empties, join with a single space — mirroring
/// `tcl_registry::const_fold::fold_concat` and C Tcl's literal `concat`
/// folding); otherwise push each word and emit `concatStk N`. No arguments
/// yields the empty result. Arguments carrying a substitution (`$`/`[`) or a
/// backslash escape are not folded — they take the `concatStk` path, which
/// substitutes correctly.
fn concat_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if args.is_empty() {
        ctx.push_lit("");
        ctx.emit(Op::POP, vec![]);
        return true;
    }
    let foldable = args.iter().all(|a| !a.contains(['$', '[', '\\']));
    if foldable {
        let folded = args
            .iter()
            .map(|a| a.trim())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        ctx.push_lit_exact(&folded);
        ctx.emit(Op::POP, vec![]);
        return true;
    }
    for (i, a) in args.iter().enumerate() {
        ctx.emit_word_arg(i, a);
    }
    ctx.emit(Op::CONCAT_STK, vec![Operand::Imm(bytecode_imm(args.len()))]);
    ctx.emit(Op::POP, vec![]);
    true
}

// global / upvar

/// `global varName ...` — link each (simple, proc-local) variable to the
/// same-named global, byte-true with C Tcl's `TclCompileGlobalCmd`:
///
///   push "::"; (push name; nsupvar %slot)…; pop; push ""; pop
///
/// The `"::"` namespace reference is pushed once and reused by each
/// `nsupvar` (which pops the variable name and leaves the namespace on the
/// stack); the trailing `pop` discards it, and the empty result folds to
/// nops (or the bare `push ""` return in tail position). Qualified/dynamic
/// names, or top-level context, fall back to the generic invoke.
fn global_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if !ctx.compiles_locals() || args.is_empty() {
        return false;
    }
    let Some(names) = args
        .iter()
        .enumerate()
        .map(|(i, word)| scalar_target(ctx, i, word))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    ctx.push_lit("::");
    for name in &names {
        let slot = ctx.lvt.intern(name);
        ctx.push_lit_exact(name);
        ctx.emit_comment(
            Op::NSUPVAR,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{name}\""),
        );
    }
    ctx.emit(Op::POP, vec![]);
    ctx.push_lit("");
    ctx.emit(Op::POP, vec![]);
    true
}

/// Whether `arg` is a literal `upvar` level: an optional `#` followed by
/// digits (`1`, `0`, `#0`) — the form that lets `upvar` push it as a literal
/// rather than evaluating it.
fn is_upvar_level(arg: &str) -> bool {
    let digits = arg.strip_prefix('#').unwrap_or(arg);
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
}

/// `upvar ?level? otherVar localVar ...` — link each caller variable to a
/// (simple, proc-local) local, byte-true with C Tcl's `TclCompileUpvarCmd`:
///
///   push <level>; (push other; upvar %slot)…; pop; push ""; pop
///
/// The level (an explicit literal `#?N`, else the default `"1"`) is pushed
/// once and reused by each `upvar`; the trailing `pop` discards it. `other`
/// may be any word (pushed through the interpolating path); each `local`
/// must be a simple proc-local name. A dynamic level, a malformed pair
/// count, a qualified/dynamic local, or top-level context fall back.
fn upvar_cmd(ctx: &mut CodegenCtx, args: &[String]) -> bool {
    if !ctx.compiles_locals() || args.len() < 2 {
        return false;
    }
    let (level, pairs): (&str, &[String]) = if is_upvar_level(&args[0]) {
        (&args[0], &args[1..])
    } else {
        ("1", args)
    };
    if pairs.is_empty() || pairs.len() % 2 != 0 {
        return false;
    }
    // Every `local` (the odd-indexed words) must be a simple compiled *scalar*
    // local. The `other` side may legally be an element (`upvar 0 arr(k) v`).
    let first = args.len() - pairs.len();
    let Some(locals) = pairs
        .iter()
        .enumerate()
        .skip(1)
        .step_by(2)
        .map(|(i, word)| scalar_target(ctx, first + i, word))
        .collect::<Option<Vec<_>>>()
    else {
        return false;
    };
    ctx.push_lit(level);
    for (pair, local) in locals.iter().enumerate() {
        let slot = ctx.lvt.intern(local);
        ctx.emit_word_arg(first + 2 * pair, &pairs[2 * pair]);
        ctx.emit_comment(
            Op::UPVAR,
            vec![Operand::Imm(bytecode_imm(slot))],
            &format!("var \"{local}\""),
        );
    }
    ctx.emit(Op::POP, vec![]);
    ctx.push_lit("");
    ctx.emit(Op::POP, vec![]);
    true
}

#[cfg(test)]
mod tests {
    use tcl_dialect::model::{Family, SurfaceQuery};

    use super::*;
    use tcl_registry::CommandRegistry;

    #[test]
    fn lassign_rejects_wrong_arity() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let mut used = false;
        // 0 args
        assert!(!try_bytecoded(&mut ctx, "lassign", &[], &mut used));
        // only list, no vars
        let args = vec!["${lst}".to_string()];
        assert!(!try_bytecoded(&mut ctx, "lassign", &args, &mut used));
    }

    #[test]
    fn lassign_emits_expected_sequence() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["${lst}".to_string()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "llength", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::LIST_LENGTH));
    }

    #[test]
    fn llength_wrong_arity_rejects() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "llength", &[], &mut used));
        let args = vec!["a".into(), "b".into()];
        assert!(!try_bytecoded(&mut ctx, "llength", &args, &mut used));
    }

    /// The ops and pushed literals of `array <args>` in a body of each kind.
    fn array_emission(is_proc: bool, args: &[&str]) -> (Vec<Op>, Vec<String>, bool) {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(is_proc, &[], &registry);
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "array", &args, &mut used));
        let ops = ctx.instructions.iter().map(|i| i.op).collect();
        (ops, ctx.literals.entries().to_vec(), used)
    }

    #[test]
    fn array_subcommand_invokes_its_implementation_in_any_body() {
        for is_proc in [false, true] {
            let (ops, literals, used) = array_emission(is_proc, &["na", "${arr}"]);
            assert_eq!(ops[ops.len() - 2..], [Op::INVOKE_STK1, Op::POP]);
            assert!(!ops.contains(&Op::INVOKE_REPLACE));
            assert_eq!(literals[0], "::tcl::array::names");
            // A compiled ensemble keeps its command's `startCommand`.
            assert!(!used);
        }
    }

    #[test]
    fn array_argument_count_its_implementation_rejects_replaces_the_subcommand() {
        let (ops, literals, _) = array_emission(false, &["size", "a", "b"]);
        assert_eq!(
            ops.iter().filter(|&&op| op == Op::INVOKE_REPLACE).count(),
            1
        );
        assert_eq!(literals, ["array", "size", "a", "b", "::tcl::array::size"]);
    }

    #[test]
    fn array_word_naming_no_subcommand_replaces_the_ensemble() {
        for args in [&["n", "a"][..], &["zz", "a"], &["${s}", "a"], &[]] {
            let (ops, literals, _) = array_emission(false, args);
            assert!(ops.contains(&Op::INVOKE_REPLACE), "{args:?}");
            assert_eq!(
                literals.last().map(String::as_str),
                Some("::array"),
                "{args:?}"
            );
        }
    }

    // Lrange / linsert / lset.

    #[test]
    fn lrange_constant_indices() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["${lst}".to_string(), "0".into(), "end".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "lrange", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::LIST_RANGE_IMM));
    }

    #[test]
    fn lrange_non_constant_indices_rejects() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["${lst}".to_string(), "$i".into(), "end".into()];
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "lrange", &args, &mut used));
    }

    #[test]
    fn linsert_emits_lreplace4_with_op2() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["${lst}".to_string(), "2".into(), "hello".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "linsert", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::LREPLACE4));
    }

    #[test]
    fn lset_proc_single_index_uses_lset_list() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["lst".to_string(), "0".into(), "2".into(), "new".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "lset", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::LSET_FLAT));
    }

    #[test]
    fn lset_toplevel_uses_stk_form() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["lst".to_string(), "new".into()];
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "lset", &args, &mut used));
    }

    // Dict subcommands.

    #[test]
    fn dict_set_proc_uses_dict_set_opcode() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["set".into(), "d".into(), "k".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::DICT_SET));
    }

    #[test]
    fn dict_incr_with_default_amount() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["incr".into(), "d".into(), "k".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::DICT_INCR_IMM));
    }

    #[test]
    fn dict_incr_with_explicit_amount() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["incr".into(), "d".into(), "k".into(), "5".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
    }

    #[test]
    fn dict_incr_rejects_non_integer_amount() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["incr".into(), "d".into(), "k".into(), "$amt".into()];
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "dict", &args, &mut used));
    }

    #[test]
    fn dict_unset_uses_dict_unset_opcode() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["unset".into(), "d".into(), "k".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::DICT_UNSET));
    }

    #[test]
    fn dict_append_uses_dict_append_opcode() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["append".into(), "d".into(), "k".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::DICT_APPEND));
    }

    #[test]
    fn dict_lappend_uses_dict_lappend_opcode() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["lappend".into(), "d".into(), "k".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::DICT_LAPPEND));
    }

    #[test]
    fn dict_in_non_proc_context_uses_ensemble() {
        // Top-level `dict set` compiles to the ensemble-rewrite invokeReplace
        // form (tclsh's top-level codegen), not the proc-local DICT_* opcodes.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["set".into(), "d".into(), "k".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::INVOKE_REPLACE));
        assert!(!ops.contains(&Op::DICT_SET));
    }

    #[test]
    fn dict_with_qualified_name_uses_ensemble() {
        // A qualified target var can't use the proc-local DICT_* slot form, so it
        // takes the same ensemble-rewrite invokeReplace path.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["set".into(), "::global::d".into(), "k".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "dict", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::INVOKE_REPLACE));
        assert!(!ops.contains(&Op::DICT_SET));
    }

    // Append / lappend statement-position specialisations.

    #[test]
    fn append_scalar_single_uses_append_scalar1() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["x".into(), "a".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "append", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::APPEND_SCALAR1, Op::POP]);
    }

    #[test]
    fn append_multi_uses_reverse_then_append_per_value() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["arr(k)".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "append", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::PUSH1, Op::APPEND_ARRAY1, Op::POP]);
    }

    #[test]
    fn append_toplevel_falls_back() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let args = vec!["x".into(), "a".into()];
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "append", &args, &mut used));
    }

    #[test]
    fn append_qualified_and_dynamic_fall_back() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        assert!(!try_bytecoded(
            &mut ctx,
            "append",
            &["::g::x".into(), "a".into()],
            &mut used
        ));
        assert!(!try_bytecoded(
            &mut ctx,
            "append",
            &["$dyn".into(), "a".into()],
            &mut used
        ));
        // No value: `append x` compiles as `set x` does, to a load.
        assert!(try_bytecoded(&mut ctx, "append", &["x".into()], &mut used));
        assert!(
            ctx.instructions
                .iter()
                .any(|instruction| instruction.op == Op::LOAD_SCALAR1)
        );
    }

    #[test]
    fn lappend_scalar_single_uses_lappend_scalar1() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["y".into(), "a".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "lappend", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::LAPPEND_SCALAR1, Op::POP]);
    }

    #[test]
    fn lappend_multi_builds_list_then_lappend_list() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["arr(k)".into(), "v".into()];
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "lappend", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::PUSH1, Op::LAPPEND_ARRAY1, Op::POP]);
    }

    #[test]
    fn lappend_multi_array_falls_back() {
        // Multi-value array lappend is not specialised (would need the key
        // re-pushed per element); it falls back to the generic invoke.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let args = vec!["arr(k)".into(), "a".into(), "b".into()];
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "lappend", &args, &mut used));
    }

    #[test]
    fn registry_append_lappend_specs_carry_codegen_hook() {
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "unset", &["x".into()], &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        // unsetScalar, then the empty result push + pop (folded to nops later).
        assert_eq!(ops, vec![Op::UNSET_SCALAR, Op::PUSH1, Op::POP]);
        assert_eq!(ctx.instructions[0].operands[0], Operand::Imm(1)); // complain flag
    }

    #[test]
    fn unset_nocomplain_clears_flag() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        let args = vec!["-nocomplain".into(), "x".into()];
        assert!(try_bytecoded(&mut ctx, "unset", &args, &mut used));
        assert_eq!(ctx.instructions[0].op, Op::UNSET_SCALAR);
        assert_eq!(ctx.instructions[0].operands[0], Operand::Imm(0));
    }

    #[test]
    fn unset_double_dash_ends_options() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        // `--` terminates options; `-x` is then a (compiled-local) var name.
        let args = vec!["--".into(), "-x".into()];
        assert!(try_bytecoded(&mut ctx, "unset", &args, &mut used));
        assert_eq!(ctx.instructions[0].op, Op::UNSET_SCALAR);
    }

    #[test]
    fn unset_array_uses_unset_array() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "unset", &["x".into()], &mut used));
    }

    #[test]
    fn unset_no_names_falls_back() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
    fn tailcall_pushes_literal_prefix_then_args() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
                Op::PUSH1,
                Op::TAILCALL,
                Op::POP
            ]
        );
        // operand counts the "tailcall" prefix plus the three args.
        let tc = ctx
            .instructions
            .iter()
            .find(|i| i.op == Op::TAILCALL)
            .unwrap();
        assert_eq!(tc.operands[0], Operand::Imm(4));
        assert_eq!(ctx.literals.entries()[0], "tailcall");
    }

    #[test]
    fn tailcall_no_args_falls_back() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "tailcall", &[], &mut used));
    }

    #[test]
    fn registry_tailcall_spec_carries_codegen_hook() {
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        let args = vec!["a".into(), "b".into(), "c".into()];
        assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::POP]);
        assert_eq!(ctx.literals.entries()[0], "a b c");
    }

    #[test]
    fn concat_fold_trims_and_drops_empties() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        let args = vec!["  a ".into(), String::new(), " b".into()];
        assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
        assert_eq!(ctx.literals.entries()[0], "a b");
    }

    #[test]
    fn concat_with_substitution_uses_concat_stk() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        // A backslash escape must not be naively folded; it takes concatStk.
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        let args = vec!["a".into(), "b\\tc".into()];
        assert!(try_bytecoded(&mut ctx, "concat", &args, &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert!(ops.contains(&Op::CONCAT_STK));
    }

    #[test]
    fn concat_no_args_pushes_empty() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        assert!(try_bytecoded(&mut ctx, "concat", &[], &mut used));
        let ops: Vec<Op> = ctx.instructions.iter().map(|i| i.op).collect();
        assert_eq!(ops, vec![Op::PUSH1, Op::POP]);
        assert_eq!(ctx.literals.entries()[0], "");
    }

    #[test]
    fn registry_concat_spec_carries_codegen_hook() {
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut proc_ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        assert!(!try_bytecoded(
            &mut proc_ctx,
            "global",
            &["::g::x".into()],
            &mut used
        ));
        assert!(!try_bytecoded(
            &mut proc_ctx,
            "global",
            &["g::x".into()],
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
        let mut top = CodegenCtx::new(false, &[], &registry);
        assert!(!try_bytecoded(&mut top, "global", &["x".into()], &mut used));
    }

    #[test]
    fn upvar_with_level_uses_upvar_op() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        let args = vec!["foo".into(), "bar".into()];
        assert!(try_bytecoded(&mut ctx, "upvar", &args, &mut used));
        // The implicit level is the literal "1".
        assert_eq!(ctx.literals.entries()[0], "1");
        assert!(ctx.instructions.iter().any(|i| i.op == Op::UPVAR));
    }

    #[test]
    fn upvar_hash_level_recognised() {
        assert!(is_upvar_level("#0"));
        assert!(is_upvar_level("1"));
        assert!(is_upvar_level("12"));
        assert!(!is_upvar_level("foo"));
        assert!(!is_upvar_level("#"));
        assert!(!is_upvar_level("$n"));
    }

    #[test]
    fn upvar_multi_pair_reuses_level() {
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(true, &[], &registry);
        let mut used = false;
        let args = vec!["1".into(), "foo".into(), "::g::bar".into()];
        assert!(!try_bytecoded(&mut ctx, "upvar", &args, &mut used));
    }

    #[test]
    fn registry_global_upvar_specs_carry_codegen_hook() {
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
        let registry = CommandRegistry::build_default();
        let mut ctx = CodegenCtx::new(false, &[], &registry);
        let mut used = false;
        assert!(!try_bytecoded(&mut ctx, "foobar", &[], &mut used));
    }

    /// Registry-side hook ID for `llength` is the canonical source
    /// of truth for codegen routing.
    #[test]
    fn registry_llength_spec_carries_codegen_hook() {
        let registry = CommandRegistry::build_default();
        let spec = registry.get("llength").expect("llength is registered");
        assert_eq!(spec.codegen_hook, Some(CodegenHookId::Llength));
    }

    /// Registry-side hook ID for `dict` covers all dict subcommand
    /// emissions through one hook.
    #[test]
    fn registry_dict_spec_carries_codegen_hook() {
        let registry = CommandRegistry::build_default();
        let spec = registry.get("dict").expect("dict is registered");
        assert_eq!(spec.codegen_hook, Some(CodegenHookId::Dict));
    }

    /// Resolving the `dict set` subcommand call yields the parent
    /// `dict` command's `Dict` codegen hook.
    #[test]
    fn resolve_call_routes_dict_set_subcommand_to_dict_hook() {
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
        let ctx = CodegenCtx::new(true, &[], &irules);
        assert!(std::ptr::eq(ctx.registry, &raw const irules));
        assert_eq!(resolved.spec.name, "HTTP::header");
    }
}
