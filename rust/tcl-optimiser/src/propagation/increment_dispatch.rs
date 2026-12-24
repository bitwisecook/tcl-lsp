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

//! Which substitutions would make Tcl select another `incr` instruction.
//!
//! Tcl 9 compiles `incr` of a local scalar by a small literal amount to an
//! instruction that wraps at the edge of a wide integer, where the amount read
//! from the stack widens. Tcl 8.4's compiled and dispatched forms disagree at
//! the same edge. Writing a known value over the command, the variable name or
//! the amount can therefore change the sum (#3222).
//!
//! The rule holds for every release: a program with no stated dialect is
//! optimised as Tcl 8.6 and may still run under Tcl 9.

use super::super::PassContext;
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::registry_invocation::{
    CompiledLocalNameWord, EffectiveInvocationWord, compiled_local_name_word,
    effective_invocation_word,
};
use tcl_dialect::TclVersion;
use tcl_lexer::LexerConfig;
use tcl_source::words::WordExpr;
use tcl_syntax::word_rules::WordValueRules;

/// Whether `written` may name `incr`, under any name the module gives it.
fn may_increment(ctx: &PassContext<'_>, written: &str) -> bool {
    use tcl_registry::{SemanticOperationId, hooks::LoweringHookId};
    use tcl_syntax::naming::{
        canonical_written_command, is_absolute, key_holder_and_tail, unroot_rooted_key,
    };

    let Some(registry) = ctx.registry else {
        return true;
    };
    let head = canonical_written_command(written);
    let bare = unroot_rooted_key(&head).unwrap_or(&head);
    let mutations = &ctx.command_mutations;
    registry
        .command_names_for_semantic_operation(SemanticOperationId::StructuredLowering(
            LoweringHookId::Incr,
        ))
        .any(|name| name == bare)
        || !mutations.observed_proc_binding(&head)
        || mutations.nameable_rebound_builtins().is_none()
        || (!is_absolute(&head)
            && mutations.rebinds_tail_outside_global(key_holder_and_tail(&head).1))
}

fn is_local_scalar(name: &str) -> bool {
    use tcl_syntax::naming::{is_qualified, split_element_ref};

    !is_qualified(name.as_bytes()) && split_element_ref(name).is_none()
}

/// Whether `amount` compiles to an immediate that can carry a wide past its
/// edge. Zero cannot.
fn is_wrapping_immediate(amount: &str) -> bool {
    use tcl_syntax::scalar_getter::{
        NativeScalarGetterKind, NativeScalarGetterProtocol, NativeScalarGetterValue,
    };

    NativeScalarGetterProtocol::for_tcl_version(TclVersion::V9_0)
        .fresh_conversion(NativeScalarGetterKind::Wide, amount.as_bytes())
        .and_then(|conversion| conversion.outcome().ok())
        .is_some_and(|value| matches!(value, NativeScalarGetterValue::Wide(-127..=-1 | 1..=127)))
}

/// What `word` compiles as. `Err` holds whether an undecided word may still
/// become a literal, through a rewrite of its own.
fn compiled_operand(
    word: &WordExpr,
    config: LexerConfig,
    rewritable: bool,
) -> Result<String, bool> {
    let rules = WordValueRules::from_config(&config);
    match effective_invocation_word(word, config.escapes, rules) {
        EffectiveInvocationWord::Literal(value)
            if compiled_local_name_word(word) == CompiledLocalNameWord::Direct =>
        {
            Ok(value)
        }
        EffectiveInvocationWord::Literal(_) | EffectiveInvocationWord::ByteLiteral(_) => Err(false),
        _ => Err(rewritable),
    }
}

/// Whether replacing word `edited` of `tokens` with `value` leaves the
/// instruction an `incr` selects as it was. Each word can be rewritten on its
/// own, so one that is still dynamic does not rule the wrapping form out.
pub(super) fn word_edit_keeps_increment(
    ctx: &PassContext<'_>,
    tokens: &CommandTokens,
    edited: usize,
    value: &str,
) -> bool {
    let words = tokens.words();
    let expanded = tokens.expand_word.is_some();
    if !expanded && !(2..=3).contains(&words.len()) {
        return true;
    }
    let names_the_command = edited == 0;
    let reaches_8_4 = ctx
        .dialect
        .is_none_or(|profile| profile.runtime_version() == Some(TclVersion::V8_4));
    let config = ctx.lexer_config();
    let increments = if names_the_command {
        may_increment(ctx, value)
    } else {
        words.first().is_some_and(|head| {
            match effective_invocation_word(
                head,
                config.escapes,
                WordValueRules::from_config(&config),
            ) {
                EffectiveInvocationWord::Literal(head) => may_increment(ctx, &head),
                // A rewrite of the head answers for itself.
                EffectiveInvocationWord::Dynamic => false,
                _ => true,
            }
        })
    };
    if !increments {
        return true;
    }
    if expanded || (names_the_command && reaches_8_4) {
        return false;
    }
    let admits = |index: usize, test: &dyn Fn(&str) -> bool| {
        if index == edited {
            return test(value);
        }
        words
            .get(index)
            .is_none_or(|word| match compiled_operand(word, config, true) {
                Ok(value) => test(&value),
                Err(possible) => possible,
            })
    };
    !(admits(1, &is_local_scalar) && admits(2, &is_wrapping_immediate))
}

/// Whether rewriting the script `before` to `after`, the content of one
/// command substitution, leaves every `incr` in it the instruction it
/// selected.
pub(super) fn script_edit_keeps_increments(
    ctx: &PassContext<'_>,
    config: LexerConfig,
    before: &str,
    after: &str,
) -> bool {
    use tcl_source::segment::segment_commands_with_offset_and_config;

    let original = segment_commands_with_offset_and_config(before, 0, config);
    let rewritten = segment_commands_with_offset_and_config(after, 0, config);
    let (old_map, new_map) = (
        tcl_lexer::SourceMap::new(before),
        tcl_lexer::SourceMap::new(after),
    );
    original.len() == rewritten.len()
        && original.iter().zip(&rewritten).all(|(old, new)| {
            let new = CommandTokens::from_segmented(&new_map, config, new);
            !compiles_to_wrapping_increment(ctx, config, &new)
                || compiles_to_wrapping_increment(
                    ctx,
                    config,
                    &CommandTokens::from_segmented(&old_map, config, old),
                )
        })
}

fn compiles_to_wrapping_increment(
    ctx: &PassContext<'_>,
    config: LexerConfig,
    tokens: &CommandTokens,
) -> bool {
    let words = tokens.words();
    let Some(head) = words.first() else {
        return false;
    };
    match effective_invocation_word(head, config.escapes, WordValueRules::from_config(&config)) {
        EffectiveInvocationWord::Literal(head) if !may_increment(ctx, &head) => return false,
        EffectiveInvocationWord::Dynamic => return false,
        _ => {}
    }
    if tokens.expand_word.is_some() {
        return true;
    }
    let ([_, name] | [_, name, _]) = words else {
        return false;
    };
    compiled_operand(name, config, false).is_ok_and(|name| is_local_scalar(&name))
        && words.get(2).is_none_or(|amount| {
            compiled_operand(amount, config, false)
                .is_ok_and(|amount| is_wrapping_immediate(&amount))
        })
}
