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

//! Find direct reads of cached HTTP data in measured one-shot callbacks.

use tcl_compiler::realm::{CommandBindingRealm, document_realm_bindings_with_config};
use tcl_compiler::segmenter::{SegmentedCommand, segment_commands_with_offset_and_config};
use tcl_lexer::{LexerConfig, Span, TokenType};
use tcl_registry::events::{
    closed_braced_argument_words, top_level_when_handlers_with_registry_and_head_resolver,
};
use tcl_registry::model::SpecKey;
use tcl_registry::{ArgRole, CommandRegistry, CommandSpec, Traits};

/// A measured getter that needs cached HTTP headers during a timer callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerHttpReadKind {
    Uri,
    HeaderValue,
}

/// The getter and its written range in the rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimerHttpRead {
    pub kind: TimerHttpReadKind,
    pub span: Span,
}

/// Find the measured HTTP getters in a proven one-shot timer body registered
/// from `HTTP_REQUEST`. The caller supplies the deployment gate.
/// Conditional script bodies, dynamic registration, and handlers with a
/// visible cancel are outside this first pass.
#[must_use]
pub fn timer_http_reads(source: &str, registry: &CommandRegistry) -> Vec<TimerHttpRead> {
    let Some(timer_command) = registry
        .get("after")
        .filter(|spec| spec.traits.contains(Traits::DEFERS_BODY))
        .map(SpecKey::new)
    else {
        return Vec::new();
    };
    let uri_getter = registry.get("HTTP::uri").map(SpecKey::new);
    let config = crate::irules_lexer_config();
    let realm = document_realm_bindings_with_config(source, config, registry);
    let analysis = Analysis {
        source,
        registry,
        realm,
        config,
    };
    let mut findings = Vec::new();
    for handler in
        top_level_when_handlers_with_registry_and_head_resolver(source, registry, &analysis.realm)
    {
        if handler.event != "HTTP_REQUEST" {
            continue;
        }
        let mut timers = Vec::new();
        let mut has_cancel = false;
        analysis.visit(handler.body_span, 0, &mut |command, spec| {
            // Only the measured iRules command supplies this behavior.
            if SpecKey::new(spec) != timer_command {
                return;
            }
            if command
                .args()
                .first()
                // registry-axis-ok: subcommands — the iRules timer spec models body roles but has no cancellation subcommand row; until timer cancellation is represented in the registry
                .is_some_and(|first| first == "cancel")
            {
                has_cancel = true;
            } else if let Some(body) = literal_one_shot_body(source, registry, command, spec) {
                timers.push(body);
            }
        });
        if has_cancel {
            continue;
        }
        for body in timers {
            analysis.visit(body, 0, &mut |command, spec| {
                if Some(SpecKey::new(spec)) == uri_getter && command.args().is_empty() {
                    findings.push(TimerHttpRead {
                        kind: TimerHttpReadKind::Uri,
                        span: tcl_lexer::word_span_at(source, command.argv[0].span),
                    });
                } else if let [subcommand, _] = command.args()
                    && command.arg_single_token().first() == Some(&true)
                    && matches!(
                        command.arg_tokens()[0].kind,
                        TokenType::Esc | TokenType::Str
                    )
                    // The iRules lexer treats an expansion prefix as a brace
                    // word, so the regular expand_word check can miss it.
                    && !matches!(
                        command.word_fragments[2].as_slice(),
                        [first, _, ..]
                            if source[first.token.span.start() as usize..].starts_with("{*}")
                    )
                    && spec.subcommand(subcommand).is_some_and(|subcommand| {
                        subcommand.traits.contains(Traits::READS_HTTP_HEADER_VALUE)
                            && subcommand.arity.accepts(1)
                    })
                {
                    findings.push(TimerHttpRead {
                        kind: TimerHttpReadKind::HeaderValue,
                        span: command.execution_span(source),
                    });
                }
            });
        }
    }
    findings.sort_unstable_by_key(|finding| (finding.span.start(), finding.span.end()));
    findings.dedup();
    findings
}

/// Find the measured zero-argument URI reads in proven timer callbacks.
#[must_use]
pub fn timer_http_uri_reads(source: &str, registry: &CommandRegistry) -> Vec<Span> {
    timer_http_reads(source, registry)
        .into_iter()
        .filter(|read| read.kind == TimerHttpReadKind::Uri)
        .map(|read| read.span)
        .collect()
}

struct Analysis<'a> {
    source: &'a str,
    registry: &'a CommandRegistry,
    realm: CommandBindingRealm,
    config: LexerConfig,
}

impl Analysis<'_> {
    /// Visit only immediate script commands and their substitutions. Body
    /// arguments stay opaque until explicitly entered as a proven timer body.
    /// This leaves deliberately caught reads alone while still seeing a read
    /// evaluated to construct the argument passed to catch.
    fn visit(
        &self,
        span: Span,
        depth: u8,
        on_command: &mut impl FnMut(&SegmentedCommand, &'static CommandSpec),
    ) {
        if depth >= 64 {
            return;
        }
        let Some(script) = self.source.get(span.as_range()) else {
            return;
        };
        for command in
            segment_commands_with_offset_and_config(script, span.start(), self.config.nested())
        {
            if command.is_partial {
                break;
            }
            for token in command
                .all_tokens
                .iter()
                .filter(|token| token.kind == TokenType::Cmd)
            {
                let start = token.span.start();
                let interior = Span::new(start + u32::from(token.content_offset), token.span.end());
                if tcl_lexer::command_substitution_end(self.source, start as usize)
                    == Some(token.span.end() as usize + 1)
                {
                    self.visit(interior, depth + 1, on_command);
                }
            }
            if let Some(spec) = self.spec(&command) {
                on_command(&command, spec);
                if spec.traits.contains(Traits::TERMINATES_BLOCK) {
                    break;
                }
            }
        }
    }

    fn spec(&self, command: &SegmentedCommand) -> Option<&'static CommandSpec> {
        let head = command.argv.first()?;
        if command.expand_word.is_some()
            || command.single_token_word.first() != Some(&true)
            || !matches!(head.kind, TokenType::Esc | TokenType::Str)
        {
            return None;
        }
        let words = self.realm.head_words(command.name(), head.span.start());
        self.registry.get(words.resolved)
    }
}

fn literal_one_shot_body(
    source: &str,
    registry: &CommandRegistry,
    command: &SegmentedCommand,
    spec: &CommandSpec,
) -> Option<Span> {
    let [delay, body] = command.args() else {
        return None;
    };
    // Accept positive decimal delays without a leading zero or interpolation,
    // and stay within a common representable timing range.
    if !delay
        .as_bytes()
        .first()
        .is_some_and(|first| matches!(first, b'1'..=b'9'))
        || !delay.bytes().all(|byte| byte.is_ascii_digit())
        || delay.parse::<i32>().is_err()
        || command.arg_single_token().first() != Some(&true)
    {
        return None;
    }
    let indices = registry.arg_indices_for_role(spec.name, &[delay, body], ArgRole::Body);
    let &[index] = indices.as_slice() else {
        return None;
    };
    let closed =
        closed_braced_argument_words(source, command.arg_tokens(), command.arg_single_token())?;
    if !*closed.get(index)? {
        return None;
    }
    let token = command.arg_tokens().get(index)?;
    Some(Span::new(
        token.span.start() + u32::from(token.content_offset),
        token.span.end(),
    ))
}
