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

//! The links a statement makes in its frame without being written as one.
//!
//! `global g` links `g` wherever it runs in the frame: in a substitution
//! (`puts [if $c {global g}]`), in a condition, or under another name (`rename
//! global gl`). Every pass that collects a frame's links reads them from the
//! statements of the graph, so an analysis build states each such link as the
//! command that makes it, ahead of the statement that runs it. A trace on a
//! variable is stated in the same way.

use super::{CfgBuilder, Span, Statement, TokenType};
use crate::ir::{CommandTokens, SyntheticMarker};
use crate::ir_helpers::CommandWord;

impl CfgBuilder<'_> {
    /// The links the commands a substitution runs make.
    pub(super) fn substituted_link_commands<'w>(
        &self,
        commands: impl IntoIterator<Item = &'w Vec<CommandWord>>,
        span: Span,
    ) -> Vec<Statement> {
        let mut links = Vec::new();
        if self.faithful_exceptions {
            for words in commands {
                self.extend_links(&mut links, words, false, span);
            }
        }
        links
    }

    /// The links the call `stmt` makes under a name other than the command's,
    /// or in a script it runs in this frame (`eval global g`).
    pub(super) fn call_links(&self, stmt: &Statement) -> Vec<Statement> {
        let mut links = Vec::new();
        if self.faithful_exceptions
            && let Some(words) = crate::ir_helpers::statement_command_words(stmt)
        {
            self.extend_links(&mut links, &words, true, stmt.span());
            let resolve = self.embedded_head_resolver();
            let scripts =
                crate::ir_helpers::commands_of_scripts(&words, self.registry, Some(&resolve));
            links.extend(self.substituted_link_commands(scripts.all_commands(), stmt.span()));
        }
        links
    }

    fn extend_links(
        &self,
        links: &mut Vec<Statement>,
        words: &[CommandWord],
        renamed_only: bool,
        span: Span,
    ) {
        let Some((head, written)) = words.split_first() else {
            return;
        };
        let Some(head) = head.literal() else {
            return;
        };
        let Some(namespace) = self.invocation_namespace.for_head(head) else {
            return;
        };
        let own = tcl_syntax::naming::normalise_qualified_name(head);
        for target in self.command_bindings.targets(head, namespace) {
            let same = target.prepended.is_empty()
                && tcl_syntax::naming::normalise_qualified_name(&target.command) == own;
            if !target.registry_backed || (renamed_only && same) {
                continue;
            }
            let args: Vec<CommandWord> = target
                .prepended
                .into_iter()
                .map(CommandWord::braced)
                .chain(written.iter().cloned())
                .collect();
            let texts: Vec<String> = args.iter().map(|word| word.text.clone()).collect();
            let command = target.command.trim_start_matches(':');
            // The link of `dict with` lasts for its script.
            let spellings: Vec<&str> = texts.iter().map(String::as_str).collect();
            if !self
                .registry
                .plain_body_arg_indices(command, &spellings)
                .is_empty()
            {
                continue;
            }
            if crate::var_scoping::is_scope_alias_call(self.registry, command, &texts)
                || !crate::lowering::variable_trace_write_indices(self.registry, command, &texts)
                    .is_empty()
            {
                links.push(link_statement(command, texts, &args, span));
            }
        }
    }
}

/// The command `command args` as a statement that runs nothing.
fn link_statement(
    command: &str,
    texts: Vec<String>,
    args: &[CommandWord],
    span: Span,
) -> Statement {
    // A computed word is one word all the same: `upvar $level x y` links `y`.
    let kinds: Vec<TokenType> = std::iter::once(TokenType::Str)
        .chain(args.iter().map(|word| {
            if word.literal().is_some() {
                TokenType::Str
            } else if word.expanded {
                TokenType::Esc
            } else {
                TokenType::Var
            }
        }))
        .collect();
    let single: Vec<bool> = kinds.iter().map(|kind| *kind != TokenType::Esc).collect();
    let words = std::iter::once(command.to_owned())
        .chain(texts.iter().cloned())
        .collect();
    let expanded = std::iter::once(false)
        .chain(args.iter().map(|word| word.expanded))
        .collect();
    let mut tokens = CommandTokens::from_lossy_parts(
        vec![span; kinds.len()],
        words,
        kinds,
        single,
        Vec::new(),
        Some(expanded),
    );
    tokens.synthetic = Some(SyntheticMarker::FrameLink);
    Statement::Call {
        span,
        command: command.to_owned(),
        canonical_command: None,
        args: texts,
        defs: Vec::new(),
        reads: Vec::new(),
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: Some(tokens),
        foreach_groups: None,
    }
}
