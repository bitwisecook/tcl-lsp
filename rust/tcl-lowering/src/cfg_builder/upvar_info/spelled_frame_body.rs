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

//! What a script run in the caller's frame names, as its words spell it.
//!
//! The binding walk calls such a script opaque once it loses what `list`
//! names, and then no name in the caller is known unset. Advice about a read
//! takes the spelling instead, unless the script runs a command of its own.

use super::frame_commands::{record_upframe_body, resolve_frame_args};
use super::{OpaqueWriteReason, UpvarBindings, UpvarInfo};
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_registry::facts::FactView;
use tcl_registry::frame_effect::FrameArgLayout;

/// Settle how far `info` was widened by the call `tokens` spell, which it was
/// not before.
pub(super) fn settle_spelled_frame_body(
    command: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    registry: FactView<'_>,
    bindings: UpvarBindings<'_>,
    namespace: &tcl_names::namespace::SourceNamespaceKey,
    info: &mut UpvarInfo,
) {
    let Some(spec) = registry
        .frame_effect(tcl_syntax::naming::without_leading_colons(command))
        .filter(|spec| spec.layout == FrameArgLayout::ScriptInSelectedFrame)
    else {
        return;
    };
    let (level, words) =
        resolve_frame_args(spec, args, registry, bindings.invocation_dialect(), tokens);
    if !level.is_caller_frame() {
        return;
    }
    let Some(script) = spelled_script(words, registry, bindings) else {
        return;
    };
    let names = spelled_names(&script, registry, bindings, namespace);
    info.opaque_write_reason = if names.is_some() {
        OpaqueWriteReason::CommandNames
    } else {
        OpaqueWriteReason::Unreadable
    };
    info.uplevel_literal_writes
        .extend(names.unwrap_or_default());
}

fn commands(
    script: &str,
    config: tcl_lexer::LexerConfig,
) -> Vec<tcl_source::segment::SegmentedCommand> {
    tcl_source::segment::segment_commands_with_offset_and_config(script, 0, config)
}

/// The script the words make: a list constructor's elements, or literal words.
fn spelled_script(
    words: &[String],
    registry: FactView<'_>,
    bindings: UpvarBindings<'_>,
) -> Option<String> {
    if !words.iter().any(|word| word.contains(['$', '['])) {
        return Some(words.join(" "));
    }
    let [word] = words else {
        return None;
    };
    let inner = word.strip_prefix('[')?.strip_suffix(']')?;
    let config = bindings.input.lexer_config().nested();
    let commands = commands(inner, config);
    let [constructor] = commands.as_slice() else {
        return None;
    };
    let (head, elements) = constructor.texts.split_first()?;
    let elements: Vec<&str> = elements.iter().map(String::as_str).collect();
    let returned = registry
        .resolve_invocation(head, &elements, registry.own_surface_query())?
        .semantics
        .return_elements;
    let Some(tcl_registry::ReturnElements::ListOfArgs { from }) = returned else {
        return None;
    };
    let first = constructor.argv.get(usize::from(from) + 1)?;
    Some(inner.get(first.span.start() as usize..)?.to_owned())
}

/// The caller's names a script of shipped commands writes, or `None` where it
/// may write one it does not spell.
fn spelled_names(
    script: &str,
    registry: FactView<'_>,
    bindings: UpvarBindings<'_>,
    namespace: &tcl_names::namespace::SourceNamespaceKey,
) -> Option<std::collections::BTreeSet<String>> {
    let config = bindings.input.lexer_config();
    let shipped = commands(script, config).iter().all(|command| {
        command.texts.first().is_some_and(|head| {
            registry
                .get(tcl_syntax::naming::without_leading_colons(head))
                .is_some()
        })
    });
    if !shipped {
        return None;
    }
    let module = crate::lowering::Lowerer::with_config(registry, config)
        .with_dialect(Some(bindings.input.unit_profile()))
        .with_context_registry(bindings.input.context_registry())
        .lower(script)
        .clone();
    let mut spelled = UpvarInfo::default();
    record_upframe_body(
        &module.top_level,
        registry,
        Some(bindings),
        namespace,
        &mut spelled,
    );
    (!spelled.writes_unspelled_caller_names()).then_some(spelled.uplevel_literal_writes)
}
