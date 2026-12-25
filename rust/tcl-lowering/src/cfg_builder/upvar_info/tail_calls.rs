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

//! What a call that replaces the procedure's frame does to its caller's.
//!
//! `tailcall` runs its command once the procedure's own frame is gone, so the
//! command sees the caller's frame as its own: `tailcall set n 7` sets the
//! caller's `n`, and `tailcall uplevel 1 $body` runs past the caller. On tclsh
//! 8.6.18 and 9.0.5 alike.

use super::super::frame_effects::FrameContext;
use super::frame_commands::widen_beyond_caller;
use super::selected_frame_bodies::record_readable_frame_body;
use super::{UpvarBindings, UpvarInfo};
use tcl_binding::command_binding::ResolvedBindingInvocation;
use tcl_binding::command_binding::ir_facts::ModuleBinding;
use tcl_registry::facts::FactView;
use tcl_registry::frame_effect::{FrameArgLayout, FrameArgumentResolution, FrameLevel};
use tcl_registry::{InvocationArguments, InvocationWord};

pub(super) fn replaces_frame(invocation: &ResolvedBindingInvocation) -> bool {
    invocation
        .facts
        .traits
        .contains(tcl_registry::Traits::REPLACES_FRAME)
}

pub(super) fn record_tail_call(
    invocation: &ResolvedBindingInvocation,
    registry: FactView<'_>,
    bindings: UpvarBindings<'_>,
    namespace: &tcl_names::namespace::SourceNamespaceKey,
    info: &mut UpvarInfo,
) {
    if invocation.arguments.is_empty() {
        return;
    }
    let Some(head) = invocation.literal_argument(0) else {
        widen(info);
        return;
    };
    let tail = tcl_syntax::naming::key_holder_and_tail(head).1;
    let named: Vec<_> = bindings
        .module
        .summary_procedure_bodies()
        .filter(|(_, procedure)| {
            tcl_syntax::naming::key_holder_and_tail(&procedure.qualified_name).1 == tail
        })
        .map(|(id, _)| *id)
        .collect();
    let command = tcl_syntax::naming::without_leading_colons(head);
    let shipped = registry.get(command).is_some();
    if named.is_empty() && !shipped {
        widen(info);
        return;
    }
    info.tail_calls.extend(named);
    if shipped
        && !record_frame_past_the_caller(invocation, command, registry, bindings, info)
        && !record_plain_writes(invocation, command, registry, bindings, info)
    {
        let Some(script) = spelled_call(invocation, command, bindings) else {
            widen(info);
            return;
        };
        record_readable_frame_body(
            &script,
            FrameContext::DirectCaller,
            &[],
            registry,
            bindings,
            namespace,
            info,
            0,
        );
    }
}

/// `tailcall uplevel 1 …`: a frame `command` selects past the caller's, `false`
/// where it selects the caller's own or none.
fn record_frame_past_the_caller(
    invocation: &ResolvedBindingInvocation,
    command: &str,
    registry: FactView<'_>,
    bindings: UpvarBindings<'_>,
    info: &mut UpvarInfo,
) -> bool {
    let Some(spec) = registry
        .frame_effect(command)
        .filter(|spec| spec.layout == FrameArgLayout::ScriptInSelectedFrame)
    else {
        return false;
    };
    let Some(count) = invocation.exact_argument_count() else {
        return false;
    };
    let words = (1..count)
        .map(|index| {
            invocation
                .literal_argument(index)
                .map_or(InvocationWord::Dynamic, InvocationWord::Literal)
        })
        .collect::<Vec<_>>();
    let mut arguments = InvocationArguments::Structured(&words).with_profile(registry.profile());
    if let Some(dialect) = bindings.invocation_dialect() {
        arguments = arguments.with_dialect(dialect);
    }
    let level = match spec.successful_layout(arguments).layout {
        FrameArgumentResolution::Valid { level, .. } => level,
        FrameArgumentResolution::Invalid => return true,
        FrameArgumentResolution::Unknown => FrameLevel::Dynamic,
    };
    match FrameContext::DirectCaller.level(level) {
        FrameContext::Beyond(target) => {
            widen_beyond_caller(info, target);
            true
        }
        FrameContext::Global => true,
        FrameContext::Own | FrameContext::DirectCaller => false,
    }
}

/// The variables a command that runs no script writes, `false` for any other.
fn record_plain_writes(
    invocation: &ResolvedBindingInvocation,
    command: &str,
    registry: FactView<'_>,
    bindings: UpvarBindings<'_>,
    info: &mut UpvarInfo,
) -> bool {
    let words: Option<Vec<&str>> = invocation.exact_argument_count().and_then(|count| {
        (1..count)
            .map(|index| invocation.literal_argument(index))
            .collect()
    });
    let Some(words) = words else {
        return false;
    };
    if registry.frame_effect(command).is_some()
        || !registry
            .arg_indices_for_role(command, &words, tcl_registry::ArgRole::Body)
            .is_empty()
    {
        return false;
    }
    let Some(called) = tcl_registry::model::assembly::resolve_invocation_in_context(
        registry,
        Some(bindings.metadata.context()),
        command,
        &words,
    ) else {
        return false;
    };
    let writes = FactView::variable_write_projection_for_selected_source(&called);
    info.uplevel_literal_writes.extend(writes.literal_names);
    if writes.opaque_variable_frame {
        info.widen_caller_writes();
    }
    true
}

fn widen(info: &mut UpvarInfo) {
    info.widen_caller_writes();
    info.caller_frame_opaque_reads = true;
}

/// The call as a script of its own. A word that substitutes becomes a
/// substitution of nothing the caller has.
fn spelled_call(
    invocation: &ResolvedBindingInvocation,
    command: &str,
    bindings: UpvarBindings<'_>,
) -> Option<String> {
    let rules = tcl_syntax::word_rules::WordValueRules::from_config(&bindings.input.lexer_config());
    let mut script = command.to_owned();
    for index in 1..invocation.exact_argument_count()? {
        script.push(' ');
        match invocation.literal_argument(index) {
            Some(word) => script.push_str(&rules.checked_list_spelling(&[word])?),
            None => script.push_str("$::tail_call_word"),
        }
    }
    Some(script)
}
