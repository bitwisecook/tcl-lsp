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

//! Per-call escape handlers, CFG-flavoured.
//!
//! Each function takes the call's args, the per-statement
//! `defs: &HashMap<String, Version>` (from the surrounding
//! `SsaStatement`), and a `&mut CfgState`. The handlers tag every
//! escape at the SSA version live at this statement.
//!
//! The shape follows the intra-procedural
//! [`super::super::handlers`] exactly — only the ``state.escape``
//! call site is different (`CfgState`'s `escape` takes a defs map).

use std::collections::HashMap;
use tcl_registry::InvocationFacts;

use tcl_registry::{ArgRole, OwnedSubcommandResolution};

use crate::var_escape::cfg_propagation::state::CfgState;
#[cfg(test)]
use crate::var_escape::helpers::is_dynamic_token;
#[cfg(test)]
use crate::var_escape::helpers::is_dynamic_upvar_level;
use crate::var_escape::types::{Barrier, BarrierKind, EscapeReason, EscapeReasonKind};
#[cfg(test)]
use tcl_binding::var_scoping::upvar_local_declaration_indices;
use tcl_lowering::cfg_builder::frame_effects::escape::{AliasEscape, CallerSource};
use tcl_lowering::ssa::Version;

/// Apply the purpose-limited normal alias projection without requiring a compiler hook.
pub(crate) fn handle_normal_variable_aliases(
    normal: &tcl_binding::registry_invocation::NormalTransferInvocation,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
) -> bool {
    let aliases = normal.variable_alias_transitions().map(|alias| {
        AliasEscape::from_transition(alias, |frame, _| normal.variable_alias_frame_level(frame))
    });
    let mut handled = false;
    for alias in aliases {
        handled = true;
        let Some(local) = alias.local else {
            state.escape_all_known(defs);
            continue;
        };
        state.escape_resolved_name_with_reason(
            local,
            defs,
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
#[cfg(test)]
pub(crate) fn handle_introspection(
    invocation: &tcl_binding::registry_invocation::ResolvedStatementInvocation,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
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
        defs,
    );
}

pub(crate) fn handle_source_introspection(
    invocation: &tcl_binding::registry_invocation::SourceNameRoleInventory,
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
) {
    transfer_introspection(
        invocation.facts(),
        invocation.roles(),
        |argument| invocation.original_variable_name_operand(argument),
        state,
        defs,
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
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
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
        state.mark_pessimistic();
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
            state.escape_all_known(defs);
            continue;
        };
        let name = target.as_str();
        if facts.operation
            == tcl_registry::SemanticOperationId::Intrinsic(tcl_registry::IntrinsicId::InfoExists)
        {
            state.escape_original_name_with_reason(
                &target,
                defs,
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
                defs,
                EscapeReason::with_detail(
                    EscapeReasonKind::InfoVarWrite,
                    format!("{} writes {name}", facts.canonical_command),
                ),
            );
        } else {
            state.escape_original_name_with_reason(
                &target,
                defs,
                EscapeReason::with_detail(
                    EscapeReasonKind::InfoVarRead,
                    format!("{} reads {name}", facts.canonical_command),
                ),
            );
        }
    }
}

/// Detect the `upvar ?level? src dst ...` shape and apply escape
/// rules. Mirrors the intra-procedural variant.
#[cfg(test)]
pub(crate) fn handle_upvar(args: &[String], state: &mut CfgState, defs: &HashMap<String, Version>) {
    if args.is_empty() {
        return;
    }
    let head = &args[0];
    let is_level_literal = args.len() % 2 == 1;
    if is_level_literal && is_dynamic_upvar_level(head) {
        // Dynamic level — pessimistic. See the matching block in
        // [`super::super::handlers::handle_upvar`] for the
        // unbounded-upvar rationale.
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
                defs,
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

#[cfg(test)]
fn handle_info(args: &[String], state: &mut CfgState, defs: &HashMap<String, Version>) {
    if !args.is_empty() {
        let source = format!("info {}", args.join(" "));
        if let Some(invocation) =
            crate::var_escape::info_subcommands::original_info_invocation(&source)
        {
            handle_introspection(&invocation, state, defs);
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
    state: &mut CfgState,
    defs: &HashMap<String, Version>,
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
    state.escape_all_known(defs);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_of(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn upvar_dynamic_level_marks_pessimistic() {
        let mut s = CfgState::default();
        handle_upvar(&args_of(&["$lvl", "src", "dst"]), &mut s, &HashMap::new());
        assert!(s.dynamic_barrier());
        // Dynamic-level path also flags the unbounded-upvar source.
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_command_substitution_level_marks_pessimistic() {
        let mut s = CfgState::default();
        handle_upvar(
            &args_of(&["[expr {$n}]", "src", "dst"]),
            &mut s,
            &HashMap::new(),
        );
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_quoted_substituted_level_marks_pessimistic() {
        let mut s = CfgState::default();
        handle_upvar(
            &args_of(&["\"#${n}\"", "src", "dst"]),
            &mut s,
            &HashMap::new(),
        );
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_namespaced_dollar_level_marks_pessimistic() {
        let mut s = CfgState::default();
        handle_upvar(
            &args_of(&["$::ns::level", "src", "dst"]),
            &mut s,
            &HashMap::new(),
        );
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn upvar_hash_substituted_level_marks_pessimistic() {
        let mut s = CfgState::default();
        handle_upvar(&args_of(&["#$n", "src", "dst"]), &mut s, &HashMap::new());
        assert!(s.dynamic_barrier());
        assert!(s.unbounded_upvar_source());
    }

    #[test]
    fn info_no_subcommand_is_pessimistic() {
        let mut s = CfgState::default();
        handle_info(&[], &mut s, &HashMap::new());
        assert!(s.dynamic_barrier());
    }
}
