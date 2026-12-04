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

//! Intra-procedural transfer functions + walker.
//!
//! Pulls together:
//!
//! * Barrier handlers (`eval`, `uplevel`, generic
//!   barriers) plus `escape_every_name_touched` for literal eval
//!   bodies.
//! * The `handle_call` dispatcher that routes a
//!   [`Statement::Call`] to the per-command handlers in
//!   [`super::handlers`], plus original-source substitutions for introspection
//!   hazards and non-frameless command substitutions.
//! * `walk` (recursive structural traversal) and
//!   [`analyse_script`] (the public per-proc entry point).

use crate::var_escape::handlers::{
    handle_normal_variable_aliases, handle_source_introspection, handle_source_name_first,
    has_expand_word,
};
use crate::var_escape::helpers::{
    is_dynamic_name, is_dynamic_token, normal_handler_is_frameless, retained_registry_for_script,
};
use crate::var_escape::known_names::{
    collect_known_name_inventory_with_registry, collect_known_names,
};
use crate::var_escape::state::EscapeState;
use crate::var_escape::types::{EscapeTag, ProcEscapeSummary};
use tcl_binding::command_binding::ir::{Script, Statement};
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::ir_helpers::{
    invocation_facts, invocation_facts_from_tokens, original_substitution_invocations,
    statement_needs_original_substitution_inventory,
};

fn apply_original_substitution_scan(
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    state: &mut EscapeState,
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
            handle_source_introspection(&invocation, state);
        } else {
            state.mark_pessimistic();
        }
    }
}

/// Handle a generic [`Statement::Call`] — dispatch to the per-
/// command handlers and record callee / fallback flags.
pub(crate) fn handle_call(
    stmt: &Statement,
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let Statement::Call {
        command, tokens, ..
    } = stmt
    else {
        return;
    };
    let cmd = command.as_str();
    let facts = invocation_facts(stmt, registry);
    let source_names = tokens.as_ref().and_then(|tokens| {
        tcl_binding::registry_invocation::original_source_name_roles(registry, tokens)
    });

    // Commands outside the frameless-runtime allow-list could
    // reach the eval fallback via the codegen. Mark accordingly.
    if !normal_handler_is_frameless(stmt, registry) {
        if cmd.is_empty() || is_dynamic_token(cmd) {
            state.record_fallback();
        } else {
            state.record_call_fallback();
        }
    }

    // ``{*}``-expansion in an unknown call defeats argument-index-
    // based analysis (we can't tell where the name arg landed).
    if has_expand_word(tokens.as_ref())
        && !facts.as_ref().is_some_and(|facts| {
            facts
                .traits
                .contains(tcl_registry::prelude::Traits::EXPANSION_ESCAPE_SAFE)
        })
    {
        use crate::var_escape::types::{Barrier, BarrierKind};
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Expand,
            format!("{{*}}-expansion in {cmd}"),
        ));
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
        handle_normal_variable_aliases(&normal, state);
    }
    if let Some(source) = &source_names {
        handle_source_introspection(source, state);
    }
    if let Some(facts) = facts.as_deref()
        && facts
            .traits
            .contains(tcl_registry::prelude::Traits::FIRST_ARG_VARNAME)
    {
        handle_source_name_first(&facts.canonical_command, source_names.as_ref(), state);
    }
    // Record statically resolvable callees for interprocedural
    // propagation. Bare or ``::``-qualified command words are
    // candidates; substitutions are ignored.
    if !cmd.is_empty() && !is_dynamic_token(cmd) {
        state.record_callee(cmd);
    }
}

/// Handle an ``eval`` barrier: literal body is recursively walked
/// with `escape_every_name_touched`; non-literal body is
/// pessimistic.
fn handle_eval(
    args: &[String],
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) {
    use crate::var_escape::types::{Barrier, BarrierKind, EscapeReason, EscapeReasonKind};
    if args.is_empty() {
        state.record_barrier(Barrier::with_detail(BarrierKind::Eval, "eval (no body)"));
        return;
    }
    let body: String = if args.len() == 1 {
        args[0].clone()
    } else {
        args.join(" ")
    };
    if is_dynamic_token(&body) {
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Eval,
            "eval (dynamic body)",
        ));
        return;
    }
    // Cheap scan first — any ``$var`` reference escapes that name.
    //
    // Deliberately ``scan_word``, not ``scan_script``: escape analysis wants
    // *every name the text mentions*, not the names Tcl's own word-splitting
    // says are substituted at this level. A brace-quoted word inside the body
    // (`eval {if {$x > 1} {...}}` — the expression is braced) suppresses
    // substitution here but is re-parsed and substituted when the inner
    // command runs, so the name really does escape. Missing it would be
    // unsound in the direction that matters: a variable wrongly believed
    // frame-local is one the optimiser may keep in a register.
    //
    // Note the ``is_dynamic_token`` guard above already takes the pessimistic
    // path for *any* body containing ``$`` or ``[``, which is every body this
    // scan could find a reference in — so today the mode is unobservable and
    // the guard is what carries the soundness. It is written as ``scan_word``
    // so that narrowing that guard cannot silently reintroduce the hole.
    let mut scanner = tcl_binding::var_refs::VarReferenceScanner::for_registry(
        tcl_binding::var_refs::VarScanOptions::default(),
        registry,
    );
    for ref_ in scanner.scan_word(&body, registry) {
        state.escape_with_reason(
            &ref_,
            EscapeReason::with_detail(
                EscapeReasonKind::EvalReference,
                format!("eval body references ${ref_}"),
            ),
        );
    }
    // Recurse into the literal body and escape every name it
    // touches.
    let sub_module = tcl_lowering::lowering::lower_to_ir_with_dialect(
        &body,
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
        registry.profile(),
    );
    escape_every_name_touched(&sub_module.top_level, state, registry);
}

/// Handle an ``uplevel`` barrier: only ``#0`` / ``0`` with a
/// literal body is safe (body runs at global scope, our locals
/// aren't visible). Everything else is pessimistic.
fn handle_uplevel(
    args: &[String],
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) {
    use crate::var_escape::types::{Barrier, BarrierKind};
    if args.is_empty() {
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Upvar,
            "uplevel (no body)",
        ));
        return;
    }
    let first = &args[0];
    // The level word's grammar is registry data
    // ([`tcl_registry::frame_effect::FrameLevel`]), not a local digit sniff:
    // C Tcl reads `+0`, `-0`, `#-0`, `0x0`, and `" 0"` as level 0 too, and a
    // sniff that missed them sent a provably-safe body down the pessimistic
    // path.
    let Some(level) = tcl_registry::frame_effect::FrameLevel::parse_in(first, registry) else {
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Upvar,
            format!("uplevel {first}"),
        ));
        return;
    };
    // `uplevel 0` runs the body in the *current* frame, so a `set x` inside it
    // name-writes our proc's local `x` exactly like `eval`. Walk it the same
    // way and escape every name it touches. Treating `0` as global-safe like
    // `#0` wrongly whitelists our own frame.
    if level.is_current_frame() {
        handle_eval(&args[1..], state, registry);
        return;
    }
    // Only `uplevel #0` (global scope) is safe: our locals aren't visible
    // there, so a literal body can't touch them. Any other level runs in a
    // different caller frame — handled pessimistically.
    if !level.is_global_frame() {
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Upvar,
            format!("uplevel {first}"),
        ));
        return;
    }
    let body_parts = &args[1..];
    if body_parts.is_empty() {
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Upvar,
            "uplevel #0 (no body)",
        ));
        return;
    }
    let body: String = if body_parts.len() == 1 {
        body_parts[0].clone()
    } else {
        body_parts.join(" ")
    };
    if is_dynamic_token(&body) {
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Upvar,
            "uplevel #0 (dynamic body)",
        ));
    }
}

/// Dispatch on the barrier command name.
fn handle_barrier(
    stmt: &Statement,
    args: &[String],
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) {
    use crate::var_escape::types::{Barrier, BarrierKind};
    // Any Statement::Barrier means the codegen can dispatch to the
    // interpreter; the proc prologue must push a frame so the
    // fallback sees locals.
    state.record_fallback();
    let operation = invocation_facts(stmt, registry).map(|facts| facts.operation);
    match operation {
        Some(tcl_registry::SemanticOperationId::StructuredLowering(
            tcl_registry::hooks::LoweringHookId::Eval,
        )) => handle_eval(args, state, registry),
        Some(tcl_registry::SemanticOperationId::StructuredLowering(
            tcl_registry::hooks::LoweringHookId::Uplevel,
        )) => handle_uplevel(args, state, registry),
        _ => {
            // Any other barrier (subst, trace, catch reraise, …)
            // — be safe.
            state.record_barrier(Barrier::with_detail(
                BarrierKind::Unknown,
                "uncategorised registry barrier",
            ));
        }
    }
}

/// Reconstitute a `Statement::Barrier`-style view of an eval-shape
/// `Statement::Block` for the escape walk.
fn synthesise_eval_args(
    block_tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
) -> Vec<String> {
    block_tokens.map_or_default(|t| t.argv_texts.iter().skip(1).cloned().collect())
}

fn synthesise_uplevel_args(
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
) -> Vec<String> {
    tokens.map_or_default(|t| t.argv_texts.iter().skip(1).cloned().collect())
}

/// True when an [`Statement::Block`] was produced by relaxing
/// `eval` (vs `namespace eval`).
fn is_eval_block(
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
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

/// Escape every literal Tcl name the body writes, reads, or
/// declares. Used for literal `eval` / `uplevel #0` bodies — the
/// body runs through the interpreter which resolves names against
/// the frame, so any name it touches must be visible there.
pub(crate) fn escape_every_name_touched(
    script: &Script,
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) {
    for stmt in &script.statements {
        if stmt.is_executable_invocation()
            && stmt
                .tokens()
                .is_some_and(|tokens| tokens.synthetic.is_none())
        {
            apply_original_substitution_scan(stmt.tokens(), state, registry);
        } else if statement_needs_original_substitution_inventory(stmt) {
            state.mark_pessimistic();
        }
        if state.dynamic_barrier() {
            return;
        }
        if escape_assign_or_incr(
            stmt,
            script.retained_source_tokens_for_statement(stmt),
            state,
            registry,
        ) {
            continue;
        }
        if escape_call_or_barrier(stmt, state, registry) {
            continue;
        }
        escape_structural(stmt, state, registry);
    }
}

/// `escape_every_name_touched` arm: assignment / increment shapes.
/// Returns `true` when *stmt* matched.
fn escape_assign_or_incr(
    stmt: &Statement,
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    state: &mut EscapeState,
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
            if name.is_empty() || is_dynamic_token(name) {
                state.mark_pessimistic();
                return true;
            }
            state.escape(name);
            true
        }
        _ => false,
    }
}

/// `escape_every_name_touched` arm: Call / Barrier / Return /
/// `ExprEval` shapes.  Returns `true` when *stmt* matched.
fn escape_call_or_barrier(
    stmt: &Statement,
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    match stmt {
        Statement::Call { defs, reads, .. } => {
            for n in defs.iter().chain(reads.iter()) {
                if !n.is_empty() && !is_dynamic_token(n) {
                    state.escape(n);
                }
            }
            handle_call(stmt, state, registry);
            true
        }
        Statement::Barrier { args, .. } => {
            handle_barrier(stmt, args, state, registry);
            true
        }
        Statement::Return { .. } | Statement::ExprEval { .. } => true,
        _ => false,
    }
}

/// `escape_every_name_touched` arm: structural recursion (`If` /
/// `For` / `While` / `Foreach` / `Catch` / `Try` / `Switch` /
/// `Block` / `UpFrame`).
fn escape_structural(
    stmt: &Statement,
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) {
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            for c in clauses {
                escape_every_name_touched(&c.body, state, registry);
            }
            if let Some(b) = else_body {
                escape_every_name_touched(b, state, registry);
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            escape_every_name_touched(init, state, registry);
            escape_every_name_touched(next, state, registry);
            escape_every_name_touched(body, state, registry);
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. } => {
            escape_every_name_touched(body, state, registry);
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            escape_every_name_touched(body, state, registry);
            for h in handlers {
                escape_every_name_touched(&h.body, state, registry);
            }
            if let Some(f) = finally_body {
                escape_every_name_touched(f, state, registry);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for a in arms {
                if let Some(b) = &a.body {
                    escape_every_name_touched(b, state, registry);
                }
            }
            if let Some(d) = default_body {
                escape_every_name_touched(d, state, registry);
            }
        }
        Statement::Block { body, tokens, .. } => {
            if is_eval_block(tokens.as_ref(), registry) {
                let args = synthesise_eval_args(tokens.as_ref());
                state.record_fallback();
                handle_eval(&args, state, registry);
            } else {
                escape_every_name_touched(body, state, registry);
            }
        }
        Statement::UpFrame { tokens, .. } => {
            let args = synthesise_uplevel_args(tokens.as_ref());
            state.record_fallback();
            handle_uplevel(&args, state, registry);
        }
        _ => {}
    }
}

/// Unattributed hints preserve possible names without closing dynamic targets.
fn walk_dynamic_name_escape(state: &mut EscapeState, name: &str) {
    if let Some(literal) = state.resolve_literal(name) {
        state.escape(&literal);
    }
    state.mark_pessimistic();
    state.escape_all_known();
}

fn walk_assign_or_incr(
    stmt: &Statement,
    tokens: Option<&tcl_binding::command_binding::ir::CommandTokens>,
    state: &mut EscapeState,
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
        state.escape_all_known();
        return true;
    }
    match stmt {
        Statement::AssignConst { name, value, .. } => {
            if is_dynamic_name(name) {
                walk_dynamic_name_escape(state, name);
            } else {
                state.note_literal_assign(name, value);
            }
            true
        }
        Statement::AssignValue { name, value, .. } => {
            if is_dynamic_name(name) {
                walk_dynamic_name_escape(state, name);
            } else if !value.is_empty() && !is_dynamic_token(value) {
                state.note_literal_assign(name, value);
            } else {
                state.invalidate_literal(name);
            }
            true
        }
        Statement::AssignExpr { name, .. } | Statement::Incr { name, .. } => {
            if is_dynamic_name(name) {
                walk_dynamic_name_escape(state, name);
            } else {
                state.invalidate_literal(name);
            }
            true
        }
        _ => false,
    }
}

/// Depth cap for [`walk`]'s recursion over nested `if`/`for`/`while`/
/// `foreach`/`catch`/`try`/`switch`/`Block` bodies.
/// Transitively bounded via `MAX_LOWER_NEST_DEPTH` (every `Script`
/// this walk sees was built by `tcl_lowering::lowering`, which already caps its
/// own construction at 256), capped here independently for
/// defence-in-depth and consistency with every other full-tree walker in
/// this crate.
const MAX_ESCAPE_WALK_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(256);

/// Walk each retained script and its statements with the escape transfer functions.
fn walk(
    script: &Script,
    state: &mut EscapeState,
    depth: u32,
    registry: tcl_registry::facts::FactView<'_>,
) {
    if MAX_ESCAPE_WALK_DEPTH.exceeded(depth) {
        return;
    }
    for stmt in &script.statements {
        if state.dynamic_barrier() {
            return;
        }
        walk_statement(script, stmt, state, depth, registry);
    }
}

fn walk_statement(
    script: &Script,
    stmt: &Statement,
    state: &mut EscapeState,
    depth: u32,
    registry: tcl_registry::facts::FactView<'_>,
) {
    // A typed statement keeps no words of its own; the script retains the
    // original invocation it was lowered from.
    let original = stmt
        .tokens()
        .or_else(|| script.retained_source_tokens_for_statement(stmt));
    if stmt.is_executable_invocation() && original.is_some_and(|tokens| tokens.synthetic.is_none())
    {
        apply_original_substitution_scan(original, state, registry);
    } else if statement_needs_original_substitution_inventory(stmt) {
        state.mark_pessimistic();
    }
    if walk_assign_or_incr(
        stmt,
        script.retained_source_tokens_for_statement(stmt),
        state,
        registry,
    ) {
        return;
    }
    match stmt {
        Statement::Call { args, .. } => {
            handle_call(stmt, state, registry);
            // A call the registry lowers as `eval` runs its joined words as a
            // script, whichever statement shape carries it.
            if matches!(
                invocation_facts(stmt, registry).map(|facts| facts.operation),
                Some(tcl_registry::SemanticOperationId::StructuredLowering(
                    tcl_registry::hooks::LoweringHookId::Eval,
                ))
            ) {
                handle_eval(args, state, registry);
            }
        }
        Statement::Barrier { args, .. } => handle_barrier(stmt, args, state, registry),
        Statement::UpFrame { tokens, .. } => {
            let args = synthesise_uplevel_args(tokens.as_ref());
            state.record_fallback();
            handle_uplevel(&args, state, registry);
        }
        Statement::Return { .. } | Statement::ExprEval { .. } => {}
        _ => walk_structured_statement(stmt, state, depth, registry),
    }
}

fn walk_structured_statement(
    stmt: &Statement,
    state: &mut EscapeState,
    depth: u32,
    registry: tcl_registry::facts::FactView<'_>,
) {
    let nested_depth = depth + 1;
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            for clause in clauses {
                walk(&clause.body, state, nested_depth, registry);
            }
            if let Some(body) = else_body {
                walk(body, state, nested_depth, registry);
            }
        }
        Statement::For {
            init, next, body, ..
        } => {
            walk(init, state, nested_depth, registry);
            walk(next, state, nested_depth, registry);
            walk(body, state, nested_depth, registry);
        }
        Statement::While { body, .. }
        | Statement::Foreach { body, .. }
        | Statement::Catch { body, .. } => {
            walk(body, state, nested_depth, registry);
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            walk(body, state, nested_depth, registry);
            for handler in handlers {
                walk(&handler.body, state, nested_depth, registry);
            }
            if let Some(finally_body) = finally_body {
                walk(finally_body, state, nested_depth, registry);
            }
        }
        Statement::Switch {
            arms, default_body, ..
        } => {
            for arm in arms {
                if let Some(body) = &arm.body {
                    walk(body, state, nested_depth, registry);
                }
            }
            if let Some(default_body) = default_body {
                walk(default_body, state, nested_depth, registry);
            }
        }
        Statement::Block { body, tokens, .. } => {
            if is_eval_block(tokens.as_ref(), registry) {
                let args = synthesise_eval_args(tokens.as_ref());
                state.record_fallback();
                handle_eval(&args, state, registry);
            } else {
                walk(body, state, nested_depth, registry);
            }
        }
        _ => {}
    }
}

/// Run the intra-procedural escape analysis over *body* and
/// return the resulting [`ProcEscapeSummary`].
///
/// The returned summary is *intra-procedural* — callee-induced
/// escapes haven't been folded in yet. Run the interprocedural
/// pass to produce the final summary the codegen should
/// consume.
#[must_use]
pub fn analyse_script<I: IntoIterator<Item = String>>(
    body: &Script,
    params: I,
) -> ProcEscapeSummary {
    if let Some(registry) = retained_registry_for_script(body) {
        return analyse_script_with_registry(body, params, registry);
    }
    let mut state = EscapeState::new(collect_known_names(params, body));
    if !body.statements.is_empty() {
        state.mark_pessimistic();
    }
    summary_from_state(state)
}

/// Registry-aware form of [`analyse_script`]. Production callers that already
/// selected a dialect/profile registry should use this entry point so command
/// availability and invocation facts match lowering exactly.
#[must_use]
pub fn analyse_script_with_registry<I: IntoIterator<Item = String>>(
    body: &Script,
    params: I,
    registry: tcl_registry::facts::FactView<'_>,
) -> ProcEscapeSummary {
    let inventory = collect_known_name_inventory_with_registry(params, body, registry);
    let mut state = EscapeState::new(inventory.names)
        .with_config(tcl_lexer::LexerConfig::for_profile(registry.profile()));
    if inventory.unknown_residual {
        state.mark_pessimistic();
    }
    walk(body, &mut state, 0, registry);
    summary_from_state(state)
}

fn summary_from_state(state: EscapeState) -> ProcEscapeSummary {
    let frame_needed =
        state.dynamic_barrier() || state.tags.values().any(|t| *t == EscapeTag::Frame);
    // Tentative pure_leaf — the interprocedural fixpoint can only
    // downgrade it (a proc with an opaque callee loses the flag). Pure
    // means: no escape, no eval/call fallback, no `upvar` source out, no
    // unbounded upvar source.
    let pure_leaf = !frame_needed
        && !state.flags.has_fallback()
        && !state.flags.has_call_fallback()
        && state.upvar_source_names.is_empty()
        && !state.flags.unbounded_upvar_source();
    ProcEscapeSummary {
        tags: state.tags,
        flags: state.flags,
        frame_needed,
        upvar_source_names: state.upvar_source_names,
        direct_callees: state.direct_callees,
        ssa_tags: std::collections::HashMap::new(),
        local_slots: std::collections::BTreeMap::new(),
        pure_leaf,
        // Thread the structured
        // per-proc barriers + per-name escape reasons recorded by
        // the handlers into the summary so downstream consumers
        // (LSP hover, compiler-explorer surface) can render the
        // specific trigger instead of opaque "dynamic barrier".
        barriers: state.barriers,
        tag_reasons: state.tag_reasons,
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    #[test]
    fn standalone_alias_hints_keep_other_dynamic_targets_unknown() {
        let mut state = EscapeState::new(["protected".to_owned()]);
        state.note_literal_assign("selector", "guessed_target");
        walk_dynamic_name_escape(&mut state, "$selector");
        assert!(state.dynamic_barrier());
        assert!(state.tags.contains_key("protected"));
        assert!(state.tags.contains_key("guessed_target"));
    }
}
