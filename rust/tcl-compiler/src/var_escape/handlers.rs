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

//! Per-call escape handlers.
//!
//! Each function inspects a single `Statement::Call` shape and
//! mutates the supplied `EscapeState`.

#[cfg(test)]
use crate::var_escape::helpers::is_name_first_command;
#[cfg(test)]
use crate::var_escape::helpers::{is_dynamic_token, is_dynamic_upvar_level};
use crate::var_escape::state::EscapeState;
use crate::var_escape::types::{Barrier, BarrierKind, EscapeReason, EscapeReasonKind};
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::var_scoping::{
    global_declaration_indices, upvar_local_declaration_indices, variable_declaration_indices,
};
use tcl_lowering::cfg_builder::frame_effects::escape::{AliasEscape, CallerSource};
use tcl_registry::{ArgRole, InvocationFacts, OwnedSubcommandResolution, StateTransition};

/// True if any word in *tokens* is `{*}`-expanded.
#[must_use]
pub fn has_expand_word(tokens: Option<&CommandTokens>) -> bool {
    tokens
        .and_then(|t| t.expand_word.as_ref())
        .is_some_and(|ew| ew.iter().any(|&e| e))
}

/// Apply every variable-cell alias declared by the registry invocation.
/// Returns whether at least one alias transition was present.
pub fn handle_variable_aliases(
    facts: &InvocationFacts,
    state: &mut EscapeState,
    registry: tcl_registry::facts::FactView<'_>,
) -> bool {
    let aliases = facts
        .state_transitions
        .declared()
        .into_iter()
        .flat_map(tcl_registry::StateTransitions::facts)
        .filter_map(|fact| match &fact.transition {
            StateTransition::VariableCellAlias(alias) => Some(alias),
            _ => None,
        });
    let projected = aliases.map(|alias| {
        AliasEscape::from_transition(alias, |_, level| {
            tcl_registry::FrameLevel::parse_in(level, registry)
        })
    });
    apply_variable_aliases(projected, state)
}

/// Apply the purpose-limited normal alias projection without requiring a compiler hook.
pub fn handle_normal_variable_aliases(
    normal: &tcl_binding::registry_invocation::NormalTransferInvocation,
    state: &mut EscapeState,
) -> bool {
    let aliases = normal.variable_alias_transitions().map(|alias| {
        AliasEscape::from_transition(alias, |frame, _| normal.variable_alias_frame_level(frame))
    });
    apply_variable_aliases(aliases, state)
}

fn apply_variable_aliases<'a>(
    aliases: impl Iterator<Item = AliasEscape<'a>>,
    state: &mut EscapeState,
) -> bool {
    let mut handled = false;
    for alias in aliases {
        handled = true;
        let Some(local) = alias.local else {
            state.escape_all_known();
            continue;
        };
        state.escape_with_reason(
            local,
            EscapeReason::with_detail(
                EscapeReasonKind::UpvarSource,
                format!("variable alias binds {local}"),
            ),
        );
        match alias.source {
            CallerSource::None => {}
            CallerSource::DynamicFrame => {
                state.record_barrier(Barrier::with_detail(
                    BarrierKind::Upvar,
                    "variable alias has dynamic frame selection",
                ));
                state.record_unbounded_upvar();
            }
            CallerSource::DynamicName => state.record_unbounded_upvar(),
            CallerSource::Literal(name) => state.record_upvar_source(name),
        }
    }
    handled
}

/// Apply registry-declared variable-name and current-frame introspection.
pub fn handle_introspection(
    invocation: &tcl_binding::registry_invocation::ResolvedStatementInvocation,
    state: &mut EscapeState,
) {
    let roles = invocation
        .facts
        .arg_roles
        .iter()
        .map(|&(index, role)| (invocation.facts.argument_offset + usize::from(index), role))
        .collect::<Vec<_>>();
    transfer_introspection(
        &invocation.facts,
        &roles,
        |argument| invocation.original_variable_name_operand(argument),
        state,
    );
}

pub(crate) fn handle_source_introspection(
    invocation: &tcl_binding::registry_invocation::SourceNameRoleInventory,
    state: &mut EscapeState,
) {
    transfer_introspection(
        invocation.facts(),
        invocation.roles(),
        |argument| invocation.original_variable_name_operand(argument),
        state,
    );
    if invocation.has_unknown_residual() {
        state.mark_pessimistic();
    }
}

fn transfer_introspection(
    facts: &InvocationFacts,
    roles: &[(usize, ArgRole)],
    argument_literal: impl Fn(
        usize,
    )
        -> Option<tcl_binding::registry_invocation::OriginalVariableNameOperand>,
    state: &mut EscapeState,
) {
    if (facts
        .traits
        .contains(tcl_registry::prelude::Traits::INTROSPECTS_BY_NAME)
        && facts.arity_accepts_frozen_arguments() != Some(true))
        || facts
            .traits
            .contains(tcl_registry::prelude::Traits::CURRENT_FRAME_INTROSPECTION)
        || matches!(
            &facts.subcommand,
            OwnedSubcommandResolution::Indeterminate { .. }
                | OwnedSubcommandResolution::Unknown { .. }
                | OwnedSubcommandResolution::Ambiguous { .. }
        )
    {
        let detail = facts.subcommand.canonical_name().map_or_else(
            || {
                format!(
                    "{} performs indeterminate frame introspection",
                    facts.canonical_command
                )
            },
            |subcommand| format!("{} {subcommand}", facts.canonical_command),
        );
        state.record_barrier(Barrier::with_detail(BarrierKind::Info, detail));
        return;
    }
    if !facts
        .traits
        .contains(tcl_registry::prelude::Traits::INTROSPECTS_BY_NAME)
    {
        return;
    }
    for (argument, role) in roles {
        if !matches!(role, ArgRole::VarRead | ArgRole::VarWrite) {
            continue;
        }
        let target = argument_literal(*argument);
        let Some(target) = target else {
            state.record_barrier(Barrier::with_detail(
                BarrierKind::Info,
                format!(
                    "{} has an unavailable variable operand",
                    facts.canonical_command
                ),
            ));
            state.escape_all_known();
            continue;
        };
        let name = target.as_str();
        if facts.operation
            == tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists)
        {
            state.escape_original_name_with_reason(
                &target,
                EscapeReason::with_detail(
                    EscapeReasonKind::InfoExists,
                    format!(
                        "{} {} {name}",
                        facts.canonical_command,
                        facts.subcommand.canonical_name().unwrap_or("<subcommand>")
                    ),
                ),
            );
        } else if *role == ArgRole::VarWrite {
            state.escape_original_name_with_reason(
                &target,
                EscapeReason::with_detail(
                    EscapeReasonKind::InfoVarWrite,
                    format!("{} writes {name}", facts.canonical_command),
                ),
            );
        } else {
            state.escape_original_name_with_reason(
                &target,
                EscapeReason::with_detail(
                    EscapeReasonKind::InfoVarRead,
                    format!("{} reads {name}", facts.canonical_command),
                ),
            );
        }
    }
}

/// Detect the `upvar ?level? src dst ...` shape and apply escape
/// rules: escape every local-side var, record caller-frame
/// source names when the level targets a caller, mark
/// pessimistic on a dynamic level.
#[cfg(test)]
pub fn handle_upvar(args: &[String], state: &mut EscapeState) {
    if args.is_empty() {
        return;
    }
    let head = &args[0];
    let is_level_literal = args.len() % 2 == 1;
    if is_level_literal && is_dynamic_upvar_level(head) {
        // Dynamic level — pessimistic. Also flag the unbounded-
        // upvar source so the interprocedural pass forces every
        // caller to spill its locals: a dynamic level can resolve
        // to any caller frame and the source-name pairs that
        // follow may name any of the caller's vars. Without this,
        // a callsite like ``upvar $level $vname var; set var 99``
        // leaves the caller's WASM-local mirror stale because the
        // alias write back into the runtime frame's slot never
        // reaches the mirror.
        state.record_barrier(Barrier::with_detail(
            BarrierKind::Upvar,
            format!("upvar {head}"),
        ));
        state.record_unbounded_upvar();
        return;
    }
    for idx in upvar_local_declaration_indices(
        crate::var_escape::helpers::default_registry(),
        "upvar",
        args,
    ) {
        if let Some(name) = args.get(idx) {
            state.escape_with_reason(
                name,
                EscapeReason::with_detail(
                    EscapeReasonKind::UpvarSource,
                    format!("upvar {head} {name}"),
                ),
            );
        }
    }

    let (level_literal, pairs_start) = if is_level_literal {
        (head.as_str(), 1usize)
    } else {
        ("1", 0usize)
    };
    let targets_caller = level_literal != "#0" && level_literal != "0";
    if targets_caller && args.len() >= pairs_start + 2 {
        let mut i = pairs_start;
        while i + 1 < args.len() {
            let src = &args[i];
            if is_dynamic_token(src) {
                state.record_unbounded_upvar();
            } else {
                state.record_upvar_source(src);
            }
            i += 2;
        }
    }
}

/// Escape every var named in `global a b c`.
pub fn handle_global(
    registry: tcl_registry::facts::FactView<'_>,
    args: &[String],
    state: &mut EscapeState,
) {
    for idx in global_declaration_indices(registry, args) {
        if let Some(name) = args.get(idx) {
            state.escape(name);
        }
    }
}

/// Escape every var declared by `variable name ?value? ...`.
pub fn handle_variable(
    registry: tcl_registry::facts::FactView<'_>,
    args: &[String],
    state: &mut EscapeState,
) {
    for idx in variable_declaration_indices(registry, args) {
        if let Some(name) = args.get(idx) {
            state.escape(name);
        }
    }
}

/// Handle the `namespace` compound command for escape purposes.
/// Currently only `namespace upvar ns src dst ...` matters.
pub fn handle_namespace_call(
    registry: tcl_registry::facts::FactView<'_>,
    args: &[String],
    state: &mut EscapeState,
) {
    let Some(sub) = args.first() else {
        return;
    };
    if sub != "upvar" {
        return;
    }
    for idx in upvar_local_declaration_indices(registry, "namespace", args) {
        if let Some(name) = args.get(idx) {
            state.escape(name);
        }
    }
}

#[cfg(test)]
fn handle_info(args: &[String], state: &mut EscapeState) {
    if !args.is_empty() {
        let source = format!("info {}", args.join(" "));
        if let Some(invocation) =
            crate::var_escape::info_subcommands::original_info_invocation(&source)
        {
            handle_introspection(&invocation, state);
            return;
        }
    }
    state.record_barrier(Barrier::with_detail(
        BarrierKind::Info,
        "info invocation unavailable",
    ));
}

/// Escape unresolved first-name operands using the actual source-role owner.
pub(crate) fn handle_source_name_first(
    command: &str,
    source: Option<&tcl_binding::registry_invocation::SourceNameRoleInventory>,
    state: &mut EscapeState,
) {
    if let Some(source) = source
        && source
            .original_variable_name_operand(source.facts().argument_offset)
            .is_some()
    {
        if source.has_unknown_residual() {
            state.mark_pessimistic();
        }
        return;
    }
    state.record_barrier(Barrier::with_detail(
        BarrierKind::DynName,
        format!("{command} name value unavailable"),
    ));
    state.escape_all_known();
}

/// Handle `set` / `incr` / `append` / `lappend` / `unset` whose
/// first arg is a variable name. If the name is a `$n` reference
/// and `n` was assigned exactly one literal identifier earlier,
/// treat the call as targeting that literal (escape just that
/// name). Otherwise fall back to spilling every known proc-local.
#[cfg(test)]
pub fn handle_dynamic_name_first(cmd: &str, args: &[String], state: &mut EscapeState) {
    debug_assert!(is_name_first_command(cmd));
    let Some(name) = args.first() else {
        return;
    };
    if !crate::var_escape::helpers::is_dynamic_name(name) {
        return;
    }
    if let Some(literal) = state.resolve_literal(name) {
        state.escape_with_reason(
            &literal,
            EscapeReason::with_detail(
                EscapeReasonKind::DynNameResolved,
                format!("{cmd} {name} (resolved to {literal})"),
            ),
        );
    } else {
        // Fallback: spill every known proc-local *and* record the
        // dynamic-name barrier so consumers can render the
        // specific trigger.
        state.record_barrier(Barrier::with_detail(
            BarrierKind::DynName,
            format!("{cmd} {name}"),
        ));
        state.escape_all_known();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_of(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn upvar_dynamic_level_marks_pessimistic() {
        let mut s = EscapeState::default();
        handle_upvar(&args_of(&["$lvl", "src", "dst"]), &mut s);
        assert!(s.dynamic_barrier());
        // Dynamic-level path also flags the unbounded-upvar source
        // for the interprocedural pass.
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_command_substitution_level_marks_pessimistic() {
        let mut s = EscapeState::default();
        handle_upvar(&args_of(&["[expr {$n}]", "src", "dst"]), &mut s);
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_quoted_substituted_level_marks_pessimistic() {
        let mut s = EscapeState::default();
        handle_upvar(&args_of(&["\"#${n}\"", "src", "dst"]), &mut s);
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_namespaced_dollar_level_marks_pessimistic() {
        let mut s = EscapeState::default();
        handle_upvar(&args_of(&["$::ns::level", "src", "dst"]), &mut s);
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_hash_substituted_level_marks_pessimistic() {
        let mut s = EscapeState::default();
        handle_upvar(&args_of(&["#$n", "src", "dst"]), &mut s);
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn info_no_subcommand_is_pessimistic() {
        let mut s = EscapeState::default();
        handle_info(&[], &mut s);
        assert!(s.dynamic_barrier());
    }

    // Test-only convenience: read the effective tag for *name*.
    impl EscapeState {}
}
