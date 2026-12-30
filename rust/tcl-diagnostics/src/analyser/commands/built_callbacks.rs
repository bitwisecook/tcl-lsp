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

//! Commands named by a callback value that a substitution builds: `after 10
//! [list work a]`, `trace … [namespace code [list work]]`.

use super::super::state::Analyser;
use crate::script_arg::list_quoted_script_command;
use tcl_lexer::{Token, TokenType};
use tcl_registry::{ArgRole, Traits};
use tcl_source::limits::MAX_BRACKET_TEXT_DEPTH;
use tcl_source::segment::{SegmentedCommand, segment_commands_with_offset_and_config};

/// The command a value runs once a sink evaluates it.
struct BuiltCommand {
    command: SegmentedCommand,
    /// The value carries its own namespace (`namespace code`).
    captures_namespace: bool,
}

impl Analyser {
    /// Record the command each built callback argument of a call names, unless
    /// the retained callback inventory already has the word. Calls inside a
    /// substitution (`set id [after 10 [list work]]`) are read too.
    pub(super) fn record_built_callback_invocations(
        &mut self,
        head: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
        invocation_offset: u32,
    ) {
        self.record_built_callbacks_at(head, args, arg_tokens, scope_path, invocation_offset, 0);
    }

    fn record_built_callbacks_at(
        &mut self,
        head: &str,
        args: &[String],
        arg_tokens: &[Token],
        scope_path: &[usize],
        invocation_offset: u32,
        depth: u32,
    ) {
        if MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return;
        }
        for token in arg_tokens {
            for inner in self.substituted_commands(*token) {
                let (Some((head, args)), Some((head_token, tokens))) =
                    (inner.texts.split_first(), inner.argv.split_first())
                else {
                    continue;
                };
                self.record_built_callbacks_at(
                    head,
                    args,
                    tokens,
                    scope_path,
                    head_token.span.start(),
                    depth + 1,
                );
            }
        }
        if !arg_tokens.iter().any(|token| token.kind == TokenType::Cmd) {
            return;
        }
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let context = self.analysis_context();
        let registry = context.commands().facts();
        let traits = registry.invocation_traits(head, &words, None);
        // A prefix wrapper is followed from the command that runs its result.
        if traits.contains(Traits::WRAPS_COMMAND_PREFIX) {
            return;
        }
        let mut slots: Vec<usize> = self
            .argument_roles_for_listing(invocation_offset, arg_tokens)
            .into_iter()
            .filter_map(|(slot, role)| {
                matches!(role, ArgRole::Body | ArgRole::CommandPrefix).then_some(slot)
            })
            .collect();
        if self.reads_as_catalogue_command(head) {
            slots.extend(
                registry
                    .command_prefixes(head, &words)
                    .into_iter()
                    .map(|(slot, _)| slot),
            );
        }
        slots.sort_unstable();
        slots.dedup();
        for slot in slots {
            let Some(built) = arg_tokens
                .get(slot)
                .zip(args.get(slot))
                .and_then(|(token, text)| self.built_command(*token, text, 0))
            else {
                continue;
            };
            let (Some(name), Some(token)) =
                (built.command.texts.first(), built.command.argv.first())
            else {
                continue;
            };
            if self
                .result
                .command_invocations
                .iter()
                .any(|known| known.range == token.span)
            {
                continue;
            }
            let resolved = if traits.contains(Traits::DEFERS_BODY) && !built.captures_namespace {
                self.resolve_command_qualified_name(name, &[])
            } else {
                self.resolve_command_qualified_name(name, scope_path)
            };
            self.push_command_reference(name.clone(), token.span, resolved, None);
        }
    }

    /// Whether the file gives `head` no command of its own.
    pub(in crate::analyser) fn reads_as_catalogue_command(&self, head: &str) -> bool {
        let name = tcl_syntax::naming::qualify("::", head);
        !self.result.all_procs.contains_key(&name)
            && !self.result.command_aliases.contains_key(&name)
            && !self.result.renamed_commands.contains_key(&name)
    }

    /// The commands of a word that is one command substitution. The span of
    /// such a token ends before its closing bracket.
    fn substituted_commands(&self, token: Token) -> Vec<SegmentedCommand> {
        let whole = token.kind == TokenType::Cmd
            && matches!(
                self.cmd_fragments(token, self.file_lexer_config()).as_slice(),
                [fragment] if fragment.span == token.span
            );
        let inner = whole
            .then(|| self.source.get(token.span.as_range()))
            .flatten()
            .and_then(|text| text.get(usize::from(token.content_offset)..))
            .filter(|inner| *inner != "]");
        inner.map_or_default(|inner| {
            segment_commands_with_offset_and_config(
                inner,
                token.span.start() + u32::from(token.content_offset),
                self.file_lexer_config().nested(),
            )
        })
    }

    fn built_command(&self, token: Token, text: &str, depth: u32) -> Option<BuiltCommand> {
        if token.kind != TokenType::Cmd || MAX_BRACKET_TEXT_DEPTH.exceeded(depth) {
            return None;
        }
        let context = self.analysis_context();
        let registry = context.commands().facts();
        if let Some(command) = list_quoted_script_command(registry, token, text) {
            return Some(BuiltCommand {
                command,
                captures_namespace: false,
            });
        }
        let commands = self.substituted_commands(token);
        let [wrapper] = commands.as_slice() else {
            return None;
        };
        let (head, words) = wrapper.texts.split_first()?;
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        if !registry
            .invocation_traits(head, &words, None)
            .contains(Traits::WRAPS_COMMAND_PREFIX)
        {
            return None;
        }
        let slots = registry.arg_indices_for_role(head, &words, ArgRole::Body);
        let [slot] = slots.as_slice() else {
            return None;
        };
        let word = slot + 1;
        if wrapper.single_token_word.get(word) != Some(&true) {
            return None;
        }
        self.built_command(
            *wrapper.argv.get(word)?,
            wrapper.texts.get(word)?,
            depth + 1,
        )
        .map(|built| BuiltCommand {
            captures_namespace: true,
            ..built
        })
    }
}
