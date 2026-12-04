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

//! CFG-flavoured walker for var-escape.
//!
//! Pulls together:
//!
//! * barrier handlers (`eval`, `uplevel`, generic
//!   barriers) plus `escape_every_name_touched_tree` (the
//!   tree-walk variant used inside literal eval bodies, since
//!   those statements aren't part of the enclosing SSA).
//! * `handle_call` dispatcher + value/expr scans
//!   that thread the per-statement `defs` map through.
//! * `handle_statement` (per `SsaStatement`),
//!   `walk_block` (per SSA block), `block_order` (deterministic
//!   RPO traversal), and the public [`analyse_cfg_function`]
//!   entry point.

use std::collections::HashMap;

use crate::expr_ast::ExprNode;
use crate::var_escape::cfg_propagation::handlers::{
    handle_normal_variable_aliases, handle_source_introspection, handle_source_name_first,
};
use crate::var_escape::cfg_propagation::known_names::collect_known_names_from_cfg;
use crate::var_escape::cfg_propagation::state::{CfgEscapeResult, CfgState};
use crate::var_escape::handlers::has_expand_word;
use crate::var_escape::helpers::{
    is_dynamic_name, is_dynamic_token, normal_handler_is_frameless, retained_registry_for_cfg,
};
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction, Terminator};
use tcl_binding::command_binding::ir::{CommandTokens, Script, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::ir_helpers::{
    invocation_facts, invocation_facts_from_tokens, original_substitution_invocations,
    statement_needs_original_substitution_inventory,
};
use tcl_lowering::ssa::{SsaBlock, SsaFunction, SsaStatement, Version};

fn apply_original_substitution_scan(
    tokens: Option<&CommandTokens>,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let Some(tokens) = tokens else {
        state.mark_pessimistic();
        return;
    };
    let Some(calls) = original_substitution_invocations(tokens, registry) else {
        state.mark_pessimistic();
        return;
    };
    if calls.unknown_residual {
        state.mark_pessimistic();
    }
    for call in calls {
        if !call.frameless {
            state.record_fallback();
        }
        if let Some(invocation) = call.invocation {
            handle_source_introspection(&invocation, state, defs);
        } else {
            state.mark_pessimistic();
        }
    }
}

/// Generic call dispatcher. Mirrors the intra-procedural variant
/// but threads *defs* through to the per-command handlers.
fn handle_call(
    stmt: &Statement,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let Statement::Call {
        command,
        args,
        tokens,
        ..
    } = stmt
    else {
        return;
    };
    let cmd = command.as_str();
    let facts = invocation_facts(stmt, registry);
    let source_names = tokens.as_ref().and_then(|tokens| {
        tcl_binding::registry_invocation::original_source_name_roles(registry, tokens)
    });

    if !normal_handler_is_frameless(stmt, registry) {
        if cmd.is_empty() || is_dynamic_token(cmd) {
            state.record_fallback();
        } else {
            state.record_call_fallback();
        }
    }

    if has_expand_word(tokens.as_ref())
        && !facts.as_ref().is_some_and(|facts| {
            facts
                .traits
                .contains(tcl_registry::prelude::Traits::EXPANSION_ESCAPE_SAFE)
        })
    {
        state.mark_pessimistic();
        return;
    }

    if let Some(normal) = tokens.as_ref().and_then(|tokens| {
        let metadata = tokens
            .source_binding()?
            .original_source_metadata_for_advice(tokens, registry)
            .ok()?;
        tcl_binding::registry_invocation::normal_transfer_invocation_with_metadata_context(
            registry, metadata, tokens,
        )
    }) {
        handle_normal_variable_aliases(&normal, state, defs);
    }
    if let Some(source) = &source_names {
        handle_source_introspection(source, state, defs);
    }
    if let Some(facts) = facts.as_deref() {
        if facts
            .traits
            .contains(tcl_registry::prelude::Traits::FIRST_ARG_VARNAME)
        {
            handle_source_name_first(&facts.canonical_command, source_names.as_ref(), state, defs);
        }
        if facts.operation
            == tcl_registry::SemanticOperationId::StructuredLowering(
                tcl_registry::hooks::LoweringHookId::Catch,
            )
        {
            handle_catch(args, state, defs, registry);
        }
    }
    if !cmd.is_empty() && !is_dynamic_token(cmd) {
        state.record_callee(cmd);
    }
}

/// Handle ``eval``: literal body is recursively walked with
/// [`escape_every_name_touched_tree`]; non-literal body is
/// pessimistic.
fn handle_eval(
    args: &[String],
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    if args.is_empty() {
        state.mark_pessimistic();
        return;
    }
    let body: String = if args.len() == 1 {
        args[0].clone()
    } else {
        args.join(" ")
    };
    if is_dynamic_token(&body) {
        state.mark_pessimistic();
        return;
    }
    // [`scan_word`], not `scan_script`: this scan over-approximates on
    // purpose — every name the body text mentions escapes, whether or not
    // Tcl substitutes it at *this* level. A brace-quoted word (`eval {if
    // {$x > 1} {...}}`) is re-parsed and substituted when the inner command
    // runs, so its names escape too. See `var_escape::walker::handle_eval`.
    let mut scanner = tcl_binding::var_refs::VarReferenceScanner::for_registry(
        tcl_binding::var_refs::VarScanOptions::default(),
        registry,
    );
    for ref_ in scanner.scan_word(&body, registry) {
        state.escape(&ref_, defs);
    }
    let sub_module = tcl_lowering::lowering::lower_to_ir_with_dialect(
        &body,
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.profile(),
    );
    escape_every_name_touched_tree(&sub_module.top_level, state, defs, registry);
}

/// Handle ``catch``: the CFG lowers ``catch {body}`` to an opaque
/// ``Call`` whose first raw arg is the (brace-stripped) body script, so the
/// flow-sensitive walker never sees an ``upvar``/``global``/``uplevel`` inside
/// it. Mirror [`handle_eval`]: a *literal* body is re-scanned and walked so its
/// scope-crossing escapes — notably the upvar **source name** the
/// interprocedural pass needs to spill the caller's local — are recorded. A
/// non-literal body keeps the call-fallback already recorded by the caller.
fn handle_catch(
    args: &[String],
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let Some(body) = args.first() else {
        return;
    };
    if is_dynamic_token(body) {
        return;
    }
    // [`scan_word`] for the same over-approximation reason as `handle_eval`:
    // a brace-quoted word inside the caught body still escapes its names.
    let mut scanner = tcl_binding::var_refs::VarReferenceScanner::for_registry(
        tcl_binding::var_refs::VarScanOptions::default(),
        registry,
    );
    for ref_ in scanner.scan_word(body, registry) {
        state.escape(&ref_, defs);
    }
    let sub_module = tcl_lowering::lowering::lower_to_ir_with_dialect(
        body,
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.profile(),
    );
    escape_every_name_touched_tree(&sub_module.top_level, state, defs, registry);
}

/// Handle ``uplevel``: only ``#0`` (global scope) with a literal body is safe.
/// ``uplevel 0`` runs in the *current* frame and is walked like ``eval``;
/// everything else is pessimistic.
fn handle_uplevel(
    args: &[String],
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    if args.is_empty() {
        state.mark_pessimistic();
        return;
    }
    let first = &args[0];
    // Registry level-word grammar, not a local digit sniff — see the twin in
    // `crate::var_escape::walker::handle_uplevel`.
    let Some(level) = tcl_registry::frame_effect::FrameLevel::parse_in(first, registry) else {
        state.mark_pessimistic();
        return;
    };
    // `uplevel 0` runs the body in the *current* frame — a `set x` there
    // name-writes our proc's local `x` exactly like `eval`. Walk it the same
    // way so those escapes are recorded; treating `0` as global-safe like `#0`
    // wrongly whitelists our own frame.
    if level.is_current_frame() {
        handle_eval(&args[1..], state, defs, registry);
        return;
    }
    // Only `uplevel #0` (global scope) is safe: our locals aren't visible
    // there. Any other level runs in a different caller frame — pessimistic.
    if !level.is_global_frame() {
        state.mark_pessimistic();
        return;
    }
    let body_parts = &args[1..];
    if body_parts.is_empty() {
        state.mark_pessimistic();
        return;
    }
    let body: String = if body_parts.len() == 1 {
        body_parts[0].clone()
    } else {
        body_parts.join(" ")
    };
    if is_dynamic_token(&body) {
        state.mark_pessimistic();
    }
}

/// Dispatch on the barrier command name.
fn handle_barrier(
    stmt: &Statement,
    args: &[String],
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    state.record_fallback();
    let operation = invocation_facts(stmt, registry).map(|facts| facts.operation);
    match operation {
        Some(tcl_registry::SemanticOperationId::StructuredLowering(
            tcl_registry::hooks::LoweringHookId::Eval,
        )) => handle_eval(args, state, defs, registry),
        Some(tcl_registry::SemanticOperationId::StructuredLowering(
            tcl_registry::hooks::LoweringHookId::Uplevel,
        )) => handle_uplevel(args, state, defs, registry),
        _ => state.mark_pessimistic(),
    }
}

fn synthesise_eval_args(tokens: Option<&CommandTokens>) -> Vec<String> {
    tokens.map_or_default(|t| t.argv_texts.iter().skip(1).cloned().collect())
}

fn synthesise_uplevel_args(tokens: Option<&CommandTokens>) -> Vec<String> {
    tokens.map_or_default(|t| t.argv_texts.iter().skip(1).cloned().collect())
}

fn is_eval_block(
    tokens: Option<&CommandTokens>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    tokens
        .and_then(|tokens| invocation_facts_from_tokens(tokens, registry))
        .is_some_and(|facts| {
            facts.operation
                == tcl_registry::SemanticOperationId::StructuredLowering(
                    tcl_registry::hooks::LoweringHookId::Eval,
                )
        })
}

/// Handle the assign / incr arms of the tree walk.  Returns `true` when
/// *stmt* matched.
fn tree_assign_or_incr(
    stmt: &Statement,
    tokens: Option<&CommandTokens>,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let name = match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::Incr { name, .. } => tokens.and_then(|tokens| {
            tcl_binding::registry_invocation::original_assignment_name_operand(
                registry, tokens, name,
            )
        }),
        _ => None,
    };
    if let Some((name, unknown)) = name {
        state.escape_original_name_with_reason(
            &name,
            defs,
            crate::var_escape::types::EscapeReason::new(
                crate::var_escape::types::EscapeReasonKind::EvalReference,
            ),
        );
        if unknown {
            state.mark_pessimistic();
        }
        return true;
    }
    match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::Incr { name, .. } => {
            if name.is_empty() || is_dynamic_name(name) {
                state.mark_pessimistic();
                return true;
            }
            state.escape(name, defs);
            true
        }
        _ => false,
    }
}

fn tree_call_or_barrier(
    stmt: &Statement,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    match stmt {
        Statement::Call {
            defs: call_defs,
            reads,
            ..
        } => {
            for n in call_defs.iter().chain(reads.iter()) {
                if !n.is_empty() && !is_dynamic_token(n) {
                    state.escape(n, defs);
                }
            }
            handle_call(stmt, state, defs, registry);
            true
        }
        Statement::Barrier { args, .. } => {
            handle_barrier(stmt, args, state, defs, registry);
            true
        }
        Statement::UpFrame { tokens, .. } => {
            let args = synthesise_uplevel_args(tokens.as_ref());
            state.record_fallback();
            handle_uplevel(&args, state, defs, registry);
            true
        }
        Statement::Block { body, tokens, .. } => {
            if is_eval_block(tokens.as_ref(), registry) {
                let args = synthesise_eval_args(tokens.as_ref());
                state.record_fallback();
                handle_eval(&args, state, defs, registry);
            } else {
                escape_every_name_touched_tree(body, state, defs, registry);
            }
            true
        }
        Statement::Return { .. } | Statement::ExprEval { .. } => true,
        _ => false,
    }
}

fn tree_structural(
    stmt: &Statement,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                escape_every_name_touched_tree(&c.body, state, defs, registry);
            }
            if let Some(b) = else_body {
                escape_every_name_touched_tree(b, state, defs, registry);
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            escape_every_name_touched_tree(init, state, defs, registry);
            escape_every_name_touched_tree(next, state, defs, registry);
            escape_every_name_touched_tree(body, state, defs, registry);
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. } => {
            escape_every_name_touched_tree(body, state, defs, registry);
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            escape_every_name_touched_tree(body, state, defs, registry);
            for h in handlers {
                escape_every_name_touched_tree(&h.body, state, defs, registry);
            }
            if let Some(f) = finally_body {
                escape_every_name_touched_tree(f, state, defs, registry);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms {
                if let Some(b) = &a.body {
                    escape_every_name_touched_tree(b, state, defs, registry);
                }
            }
            if let Some(d) = default_body {
                escape_every_name_touched_tree(d, state, defs, registry);
            }
        }
        _ => {}
    }
}

/// Tree walk used inside literal `eval` and `catch` bodies: every name the
/// statements touch escapes.  Those statements aren't part of the enclosing
/// SSA, so each escape is tagged at the caller's current version from *defs*.
pub(crate) fn escape_every_name_touched_tree(
    script: &Script,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) {
    for stmt in &script.statements {
        if stmt.is_executable_invocation()
            && stmt
                .tokens()
                .is_some_and(|tokens| tokens.synthetic.is_none())
        {
            apply_original_substitution_scan(stmt.tokens(), state, defs, registry);
        } else if statement_needs_original_substitution_inventory(stmt) {
            state.mark_pessimistic();
        }
        if state.dynamic_barrier() {
            return;
        }
        if tree_assign_or_incr(
            stmt,
            script.retained_source_tokens_for_statement(stmt),
            state,
            defs,
            registry,
        ) {
            continue;
        }
        if tree_call_or_barrier(stmt, state, defs, registry) {
            continue;
        }
        tree_structural(stmt, state, defs, registry);
    }
}

/// Unattributed hints preserve possible names without closing dynamic targets.
fn dynamic_name_escape(state: &mut CfgState, defs: &HashMap<String, Version>, name: &str) {
    if let Some(literal) = state.resolve_literal(name) {
        state.escape(&literal, defs);
    }
    state.mark_pessimistic();
    state.escape_all_known(defs);
}

/// Handle the call / barrier / block / upframe / return / exprEval
/// arms of `handle_statement`.  Returns `true` when *stmt* matched.
fn handle_stmt_call_or_barrier(
    stmt: &Statement,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    // The marker for a call to code the module cannot see is an analysis-only
    // companion of the source command: it must not make the escape analysis
    // pessimistic as though it ran Tcl.
    if matches!(stmt, Statement::Call { .. } | Statement::Barrier { .. })
        && !stmt.is_executable_invocation()
    {
        return true;
    }

    match stmt {
        Statement::Call { .. } => {
            handle_call(stmt, state, defs, registry);
            true
        }
        Statement::Barrier { args, .. } => {
            handle_barrier(stmt, args, state, defs, registry);
            true
        }
        Statement::UpFrame { tokens, .. } => {
            let args = synthesise_uplevel_args(tokens.as_ref());
            state.record_fallback();
            handle_uplevel(&args, state, defs, registry);
            true
        }
        Statement::Block { body, tokens, .. } => {
            if is_eval_block(tokens.as_ref(), registry) {
                let args = synthesise_eval_args(tokens.as_ref());
                state.record_fallback();
                handle_eval(&args, state, defs, registry);
            } else {
                escape_every_name_touched_tree(body, state, defs, registry);
            }
            true
        }
        Statement::Return { .. } | Statement::ExprEval { .. } => true,
        _ => false,
    }
}

/// Handle the assign / incr arms of `handle_statement`.  Returns
/// `true` when *stmt* matched.
fn handle_stmt_assign_or_incr(
    stmt: &Statement,
    tokens: Option<&CommandTokens>,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let original_name = match stmt {
        Statement::AssignConst { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::Incr { name, .. } => tokens.and_then(|tokens| {
            tcl_binding::registry_invocation::original_assignment_name_operand(
                registry, tokens, name,
            )
        }),
        _ => None,
    };
    if let Some((name, unknown)) = original_name {
        if unknown {
            state.mark_pessimistic();
            return true;
        }
        match stmt {
            Statement::AssignConst { value, .. } => {
                state.note_original_literal_assign(&name, value);
            }
            Statement::AssignValue { value, .. }
                if !value.is_empty() && !is_dynamic_token(value) =>
            {
                state.note_original_literal_assign(&name, value);
            }
            _ => state.invalidate_original_literal(&name),
        }
        return true;
    }
    if tokens.is_some()
        && matches!(
            stmt,
            Statement::AssignConst { .. }
                | Statement::AssignValue { .. }
                | Statement::AssignExpr { .. }
                | Statement::Incr { .. }
        )
    {
        state.mark_pessimistic();
        state.escape_all_known(defs);
        return true;
    }
    match stmt {
        Statement::AssignConst { name, value, .. } => {
            if is_dynamic_name(name) {
                dynamic_name_escape(state, defs, name);
            } else {
                state.note_literal_assign(name, value);
            }
            true
        }
        Statement::AssignValue { name, value, .. } => {
            if is_dynamic_name(name) {
                dynamic_name_escape(state, defs, name);
            } else if !value.is_empty() && !is_dynamic_token(value) {
                state.note_literal_assign(name, value);
            } else {
                state.invalidate_literal(name);
            }
            true
        }
        Statement::AssignExpr { name, .. } | Statement::Incr { name, .. } => {
            if is_dynamic_name(name) {
                dynamic_name_escape(state, defs, name);
            } else {
                state.invalidate_literal(name);
            }
            true
        }
        _ => false,
    }
}

/// Process one [`SsaStatement`] — apply the appropriate
/// per-Statement transfer function.
fn handle_statement(
    ssa_stmt: &SsaStatement,
    tokens: Option<&CommandTokens>,
    state: &mut CfgState,
    ssa: &SsaFunction,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let stmt = &ssa_stmt.statement;
    // The SSA per-statement `defs` map is keyed by interned [`Symbol`]; the
    // escape handlers work in display names, so resolve each symbol once here.
    let defs: HashMap<String, Version> = ssa_stmt
        .defs
        .iter()
        .map(|(&sym, &ver)| (ssa.var_name(sym).to_owned(), ver))
        .collect();
    let defs = &defs;
    state.remember_versions(ssa_stmt, ssa);

    // A typed statement keeps no words of its own; the SSA source view
    // retains the original invocation it was lowered from.
    let original = stmt.tokens().or(tokens);
    if stmt.is_executable_invocation() && original.is_some_and(|tokens| tokens.synthetic.is_none())
    {
        apply_original_substitution_scan(original, state, defs, registry);
    } else if statement_needs_original_substitution_inventory(stmt) {
        state.mark_pessimistic();
    }
    if handle_stmt_call_or_barrier(stmt, state, defs, registry) {
        return;
    }
    if handle_stmt_assign_or_incr(stmt, tokens, state, defs, registry) {
        return;
    }
    // Structured statements: recurse via the tree walker.
    match stmt {
        // Structured statements appear in the SSA stream as flat
        // statements after CFG lowering — but they may still be
        // present for non-flattened compound shapes. Recurse into
        // their inner scripts via the tree walker.
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                escape_every_name_touched_tree(&c.body, state, defs, registry);
            }
            if let Some(b) = else_body {
                escape_every_name_touched_tree(b, state, defs, registry);
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            escape_every_name_touched_tree(init, state, defs, registry);
            escape_every_name_touched_tree(next, state, defs, registry);
            escape_every_name_touched_tree(body, state, defs, registry);
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. } => {
            escape_every_name_touched_tree(body, state, defs, registry);
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            escape_every_name_touched_tree(body, state, defs, registry);
            for h in handlers {
                escape_every_name_touched_tree(&h.body, state, defs, registry);
            }
            if let Some(f) = finally_body {
                escape_every_name_touched_tree(f, state, defs, registry);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms {
                if let Some(b) = &a.body {
                    escape_every_name_touched_tree(b, state, defs, registry);
                }
            }
            if let Some(d) = default_body {
                escape_every_name_touched_tree(d, state, defs, registry);
            }
        }
        // All other Statement variants (Call / Barrier / etc.) are
        // handled by the early-return helpers above.
        _ => {}
    }
}

/// Whether evaluating `condition` can run a command: a substitution the
/// expression parsed, or unparsed text that spells one. A test the CFG
/// builder made for a `switch` arm or a `foreach` header runs none, and a
/// plain variable read escapes nothing.
fn condition_may_run_a_command(condition: &ExprNode, depth: u32) -> bool {
    if tcl_source::limits::MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return true;
    }
    match condition {
        ExprNode::Command { .. } => true,
        ExprNode::Binary { left, right, .. } => {
            condition_may_run_a_command(left, depth + 1)
                || condition_may_run_a_command(right, depth + 1)
        }
        ExprNode::Unary { operand, .. } => condition_may_run_a_command(operand, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            condition_may_run_a_command(condition, depth + 1)
                || condition_may_run_a_command(true_branch, depth + 1)
                || condition_may_run_a_command(false_branch, depth + 1)
        }
        ExprNode::Call { args, .. } => args
            .iter()
            .any(|argument| condition_may_run_a_command(argument, depth + 1)),
        ExprNode::String { text, .. } | ExprNode::Raw { text } => text.contains('['),
        ExprNode::CompiledWord { text, braced } => !braced && text.contains('['),
        ExprNode::Literal { .. } | ExprNode::Var { .. } => false,
    }
}

/// Process one SSA block — every statement plus the terminator's
/// branch condition (so `[info exists ...]` inside an `if`
/// condition isn't missed).
fn walk_block(
    block_id: BlockId,
    block: &SsaBlock,
    state: &mut CfgState,
    terminator_condition: Option<(&ExprNode, Option<&CommandTokens>)>,
    ssa: &SsaFunction,
    registry: tcl_registry::facts::FactView<'_>,
) {
    for (index, stmt) in block.statements.iter().enumerate() {
        if state.dynamic_barrier() {
            return;
        }
        let tokens =
            tcl_lowering::ssa::SsaSourceView::at_statement(ssa, block_id, index).source_tokens();
        handle_statement(stmt, tokens, state, ssa, registry);
    }
    if let Some((condition, tokens)) = terminator_condition
        && condition_may_run_a_command(condition, 0)
    {
        let unchanged = tokens.is_some_and(|tokens| {
            (0..tokens.words().len()).any(|written| {
                tcl_binding::registry_invocation::original_expression_operand_advice_for_word(
                    registry, tokens, written,
                )
                .is_some_and(|advice| advice.expression == *condition)
            })
        });
        if unchanged {
            apply_original_substitution_scan(tokens, state, &HashMap::new(), registry);
        } else {
            state.mark_pessimistic();
        }
    }
}

/// Reverse-postorder block traversal. The escape analysis is
/// monotone, so any order produces the same final tags; RPO
/// gives tests a deterministic walk order.
fn block_order(cfg: &CfgFunction) -> Vec<BlockId> {
    cfg.reverse_postorder()
}

/// Run the flow-sensitive per-SSA-version escape analysis over
/// *cfg* / *ssa*. Returns the [`CfgEscapeResult`].
#[must_use]
pub fn analyse_cfg_function<I: IntoIterator<Item = String>>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    params: I,
) -> CfgEscapeResult {
    if let Some(registry) = retained_registry_for_cfg(cfg) {
        return analyse_cfg_function_with_registry(cfg, ssa, params, registry);
    }
    let mut state = CfgState::new(collect_known_names_from_cfg(params, ssa));
    if cfg
        .blocks
        .values()
        .any(|block| !block.statements.is_empty() || block.terminator.is_some())
    {
        state.mark_pessimistic();
    }
    state.into_result()
}

/// Registry-aware form of [`analyse_cfg_function`].
#[must_use]
pub fn analyse_cfg_function_with_registry<I: IntoIterator<Item = String>>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    params: I,
    registry: tcl_registry::facts::FactView<'_>,
) -> CfgEscapeResult {
    let known = collect_known_names_from_cfg(params, ssa);
    let mut state =
        CfgState::new(known).with_config(tcl_lexer::LexerConfig::for_profile(registry.profile()));

    for block_id in block_order(cfg) {
        let Some(block) = ssa.blocks.get(&block_id) else {
            continue;
        };
        let term_cond = cfg
            .blocks
            .get(&block_id)
            .and_then(|b| b.terminator.as_ref())
            .and_then(|t| match t {
                Terminator::Branch { condition, .. } => Some(condition),
                _ => None,
            });
        let condition_tokens = cfg
            .condition_binding_sites
            .get(&block_id)
            .and_then(|site| site.source_tokens.as_deref());
        walk_block(
            block_id,
            block,
            &mut state,
            term_cond.map(|condition| (condition, condition_tokens)),
            ssa,
            registry,
        );
    }

    state.into_result()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_alias_hints_keep_other_dynamic_targets_unknown() {
        let mut state = CfgState::new(["protected".to_owned()]);
        state.note_literal_assign("selector", "guessed_target");
        dynamic_name_escape(&mut state, &HashMap::new(), "$selector");
        assert!(state.dynamic_barrier());
        assert!(state.ssa_tags.contains_key(&("protected".to_owned(), 0)));
        assert!(
            state
                .ssa_tags
                .contains_key(&("guessed_target".to_owned(), 0))
        );
    }
}
