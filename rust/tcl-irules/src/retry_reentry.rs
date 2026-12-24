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

//! Identify a saved-request replay whose response handler has no retry limit.

use tcl_binding::realm::{CommandBindingRealm, document_realm_bindings};
use tcl_binding::word_subst::parse_command_substitution_with_config;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_expr::expr::parser::parse_expr_for_profile;
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::events::{
    closed_braced_argument_words, top_level_when_handlers_with_registry_and_head_resolver,
};
use tcl_registry::hooks::LoweringHookId;
use tcl_registry::{CommandRegistry, CommandSpec, Traits};
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

/// The source location of a retry that can re-enter its response handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetrySite {
    /// The response handler retries without checking a limit.
    Unbounded(Span),
    /// The request handler resets the variable used to limit retries.
    RequestReset(Span),
}

/// One parsed rule shape shared by both retry proofs.
struct RetryBodies {
    request: Vec<SegmentedCommand>,
    response: Vec<SegmentedCommand>,
    realm: CommandBindingRealm,
    config: LexerConfig,
}

/// Split exactly one top-level `HTTP_REQUEST` and `HTTP_RESPONSE` handler.
/// Keeping this shared prevents the bounded-reset path from admitting a wider
/// source shape than the existing unbounded-retry proof.
fn retry_bodies(source: &str, registry: &CommandRegistry) -> Option<RetryBodies> {
    let config = crate::irules_lexer_config();
    let realm = document_realm_bindings(source, crate::irules_profile(), registry.into());
    let top = segment_commands_with_offset_and_config(source, 0, config);
    if top.len() != 2 || top.iter().any(|command| command.is_partial) {
        return None;
    }
    let handlers =
        top_level_when_handlers_with_registry_and_head_resolver(source, registry, &realm);
    let (request, response) = match handlers.as_slice() {
        [first, second] if first.event == "HTTP_REQUEST" && second.event == "HTTP_RESPONSE" => {
            (first, second)
        }
        [first, second] if first.event == "HTTP_RESPONSE" && second.event == "HTTP_REQUEST" => {
            (second, first)
        }
        _ => return None,
    };
    Some(RetryBodies {
        request: body_commands(source, request.body_span, config)?,
        response: body_commands(source, response.body_span, config)?,
        realm,
        config,
    })
}

/// Find a direct retry of a saved request whose limit can fail on re-entry.
/// The caller establishes the measured deployment and single attached rule.
#[must_use]
pub fn retry_site(source: &str, registry: &CommandRegistry) -> Option<RetrySite> {
    let proof = retry_bodies(source, registry)?;
    match proof.request.as_slice() {
        [save] => unbounded_site(source, registry, &proof, save).map(RetrySite::Unbounded),
        [first, second] => {
            request_reset_site(source, registry, &proof, first, second).map(RetrySite::RequestReset)
        }
        _ => None,
    }
}

/// Find a direct saved-request retry whose response handler has no retry limit.
#[must_use]
pub fn unbounded_retry_site(source: &str, registry: &CommandRegistry) -> Option<Span> {
    match retry_site(source, registry)? {
        RetrySite::Unbounded(span) => Some(span),
        RetrySite::RequestReset(_) => None,
    }
}

fn unbounded_site(
    source: &str,
    registry: &CommandRegistry,
    proof: &RetryBodies,
    save: &SegmentedCommand,
) -> Option<Span> {
    let name = saved_request_variable(source, save, registry, &proof.realm, proof.config)?;

    let retry = match proof.response.as_slice() {
        [retry] => retry,
        [retry, tail]
            if tail.args().is_empty()
                && has_hook(tail, registry, &proof.realm, LoweringHookId::Return) =>
        {
            retry
        }
        _ => return None,
    };
    if !replays_request(retry, registry, &proof.realm) {
        return None;
    }
    (simple_var_argument(source, retry, proof.config) == Some(name))
        .then(|| tcl_lexer::word_span_at(source, retry.argv[0].span))
}

fn request_reset_site(
    source: &str,
    registry: &CommandRegistry,
    proof: &RetryBodies,
    first: &SegmentedCommand,
    second: &SegmentedCommand,
) -> Option<Span> {
    let (reset, save, counter) = if let Some(counter) = reset_counter(first, registry, &proof.realm)
    {
        (first, second, counter)
    } else {
        (
            second,
            first,
            reset_counter(second, registry, &proof.realm)?,
        )
    };
    let saved_name = saved_request_variable(source, save, registry, &proof.realm, proof.config)?;
    if counter == saved_name {
        return None;
    }

    let [guard] = proof.response.as_slice() else {
        return None;
    };
    if !has_hook(guard, registry, &proof.realm, LoweringHookId::If) || guard.args().len() != 2 {
        return None;
    }
    let closed =
        closed_braced_argument_words(source, guard.arg_tokens(), guard.arg_single_token())?;
    if closed.as_slice() != [true, true] {
        return None;
    }
    let condition = braced_content(source, guard.arg_tokens().first()?)?;
    let condition = source.get(condition.as_range())?;
    let condition = parse_expr_for_profile(condition, registry.profile());
    if !is_exact_zero_guard(&condition, counter) {
        return None;
    }
    let body = braced_content(source, guard.arg_tokens().get(1)?)?;
    let body = body_commands(source, body, proof.config)?;
    let [increment, retry] = body.as_slice() else {
        return None;
    };
    if !has_hook(increment, registry, &proof.realm, LoweringHookId::Incr)
        || !matches!(increment.args(), [name] if name == counter)
        || increment.arg_single_token() != [true]
        || !replays_request(retry, registry, &proof.realm)
    {
        return None;
    }
    if simple_var_argument(source, retry, proof.config) != Some(saved_name) {
        return None;
    }
    let reset_var = reset.arg_tokens().first()?;
    Some(tcl_lexer::word_span_at(source, reset_var.span))
}

fn saved_request_variable<'a>(
    source: &str,
    command: &'a SegmentedCommand,
    registry: &CommandRegistry,
    realm: &CommandBindingRealm,
    config: LexerConfig,
) -> Option<&'a str> {
    if !has_hook(command, registry, realm, LoweringHookId::Set)
        || command.arg_single_token() != [true, true]
    {
        return None;
    }
    let [name, _] = command.args() else {
        return None;
    };
    if !is_simple_local(name) {
        return None;
    }
    let capture = command
        .arg_tokens()
        .get(1)
        .filter(|token| token.kind == TokenType::Cmd)?;
    let capture_span = tcl_lexer::word_span_at(source, capture.span);
    let (getter, arguments) =
        parse_command_substitution_with_config(source.get(capture_span.as_range())?, config)?;
    (arguments.is_empty()
        && registry
            .get(realm.head_words(&getter, capture.span.start()).resolved)
            .is_some_and(|spec| spec.traits.contains(Traits::CAPTURES_HTTP_REQUEST)))
    .then_some(name.as_str())
}

fn simple_var_argument<'a>(
    source: &'a str,
    command: &SegmentedCommand,
    config: LexerConfig,
) -> Option<&'a str> {
    let [_] = command.args() else {
        return None;
    };
    if command.arg_single_token() != [true] {
        return None;
    }
    let token = command.arg_tokens().first()?;
    // A braced word such as `{$saved}` is a literal string, not a Tcl Var.
    if token.kind != TokenType::Var {
        return None;
    }
    let word = source.get(tcl_lexer::word_span_at(source, token.span).as_range())?;
    simple_var_name(word, config)
}

/// The simple local a whole `$name` / `${name}` word reads.
pub(crate) fn simple_var_name(word: &str, config: LexerConfig) -> Option<&str> {
    let reference = tcl_lexer::word_parts::whole_var_ref(word.as_bytes(), config).ok()??;
    if reference.index.is_some() {
        return None;
    }
    let name = std::str::from_utf8(reference.name).ok()?;
    is_simple_local(name).then_some(name)
}

pub(crate) fn is_exact_zero_guard(expr: &ExprNode, counter: &str) -> bool {
    matches!(
        expr,
        ExprNode::Binary {
            op: BinOp::Eq,
            left,
            right,
        } if matches!(
            left.as_ref(),
            ExprNode::Var { name, text, .. }
                if name == counter && text.strip_prefix('$') == Some(counter)
        ) && matches!(
            right.as_ref(),
            ExprNode::Literal { text, .. } if text == "0"
        )
    )
}

fn reset_counter<'a>(
    command: &'a SegmentedCommand,
    registry: &CommandRegistry,
    realm: &CommandBindingRealm,
) -> Option<&'a str> {
    if !has_hook(command, registry, realm, LoweringHookId::Set)
        || command.arg_single_token() != [true, true]
    {
        return None;
    }
    let [name, value] = command.args() else {
        return None;
    };
    (is_simple_local(name) && value == "0").then_some(name.as_str())
}

pub(crate) fn braced_content(source: &str, token: &tcl_lexer::Token) -> Option<Span> {
    let start = token
        .span
        .start()
        .checked_add(u32::from(token.content_offset))?;
    let end = tcl_lexer::word_closer_offset_at(source, token.span)?;
    (start <= end).then_some(Span::new(start, end))
}

fn body_commands(source: &str, span: Span, config: LexerConfig) -> Option<Vec<SegmentedCommand>> {
    Some(segment_commands_with_offset_and_config(
        source.get(span.as_range())?,
        span.start(),
        config.nested(),
    ))
}

fn has_hook(
    command: &SegmentedCommand,
    registry: &CommandRegistry,
    realm: &CommandBindingRealm,
    hook: LoweringHookId,
) -> bool {
    command_spec(command, registry, realm).is_some_and(|spec| spec.lowering_hook == Some(hook))
}

fn replays_request(
    command: &SegmentedCommand,
    registry: &CommandRegistry,
    realm: &CommandBindingRealm,
) -> bool {
    command_spec(command, registry, realm)
        .is_some_and(|spec| spec.traits.contains(Traits::REPLAYS_HTTP_REQUEST))
}

/// The spec a command written with one literal head word resolves to.
fn command_spec<'r>(
    command: &SegmentedCommand,
    registry: &'r CommandRegistry,
    realm: &CommandBindingRealm,
) -> Option<&'r CommandSpec> {
    if command.is_partial
        || command.expand_word.is_some()
        || command.single_token_word.first() != Some(&true)
    {
        return None;
    }
    let head = command
        .argv
        .first()
        .filter(|token| matches!(token.kind, TokenType::Esc | TokenType::Str))?;
    registry.get(realm.head_words(command.name(), head.span.start()).resolved)
}

pub(crate) fn is_simple_local(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
