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
//! The scripts a command such as `if` or `catch` holds after code the analysis
//! did not follow.
//!
//! No structural lowering is proved for that command, so it stays one opaque
//! statement. Spelling it again as a script of its own gives its bodies the
//! same checks as before that code.

use std::fmt::Write as _;
use tcl_binding::command_binding::ir::CommandTokens;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_binding::ir_helpers::structural_body_indices;
use tcl_lexer::Span;
use tcl_registry::ArgRole;
use tcl_registry::facts::FactView;
use tcl_source::words::WordExpr;

/// How deep a script may nest its braces and still be read again. Each reading
/// covers every level inside, and code deeper than this is generated.
const MAX_BRACE_DEPTH: usize = 32;

fn nests_too_deep(tokens: &CommandTokens) -> bool {
    tokens.argv_texts.iter().any(|word| {
        let mut depth = 0_usize;
        word.bytes().any(|byte| {
            match byte {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            depth > MAX_BRACE_DEPTH
        })
    })
}

/// One command, spelt so that its braced words can be traced to the document.
pub(super) struct WithdrawnScript {
    pub(super) text: String,
    /// Each braced word: its start and end in `text`, and its document start.
    words: Vec<(usize, usize, u32)>,
}

impl WithdrawnScript {
    /// The script of a statement whose withdrawn head runs a literal body in
    /// the statement's own frame.
    pub(super) fn of(tokens: &CommandTokens, registry: FactView<'_>) -> Option<Self> {
        let binding = tokens.source_binding().filter(|binding| binding.unknown)?;
        let head =
            tcl_syntax::naming::without_leading_colons(binding.withdrawn_world_head.as_deref()?);
        registry.get(head)?;
        let args = tokens.argv_texts.get(1..)?;
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let structural = structural_body_indices(head, args, Some(tokens), registry);
        registry
            .arg_indices_for_role(head, &words, ArgRole::Body)
            .into_iter()
            .any(|at| {
                !structural.contains(&at)
                    && matches!(
                        tokens.word_exprs.get(at + 1),
                        Some(WordExpr::BracedLiteral { .. } | WordExpr::Literal { .. })
                    )
            })
            .then_some(tokens)
            .filter(|tokens| !nests_too_deep(tokens))
            .and_then(|tokens| Self::spell(head, tokens))
    }

    fn spell(head: &str, tokens: &CommandTokens) -> Option<Self> {
        let mut script = Self {
            text: head.to_owned(),
            words: Vec::new(),
        };
        for (word, text) in tokens.word_exprs.iter().zip(&tokens.argv_texts).skip(1) {
            script.text.push(' ');
            match word {
                WordExpr::BracedLiteral { text, source } => {
                    script.text.push('{');
                    let start = script.text.len();
                    script.text.push_str(text);
                    script
                        .words
                        .push((start, script.text.len(), source.span.start() + 1));
                    script.text.push('}');
                }
                WordExpr::Literal { text, .. } => {
                    script.text.push_str(&tcl_syntax::list::list_element(text));
                }
                WordExpr::Variable { spelling, .. }
                | WordExpr::CommandSubstitution { spelling, .. } => {
                    script.text.push_str(spelling);
                }
                WordExpr::Template { .. } => {
                    let _ = write!(script.text, "\"{text}\"");
                }
                WordExpr::Expand { .. } | WordExpr::Opaque { .. } => return None,
            }
        }
        Some(script)
    }

    /// The document range of a range of `text` that lies in one braced word.
    pub(super) fn document_span(&self, start: usize, end: usize) -> Option<Span> {
        let &(word, _, document) = self
            .words
            .iter()
            .find(|(from, to, _)| *from <= start && end <= *to)?;
        let at = |offset: usize| Some(document + u32::try_from(offset - word).ok()?);
        Some(Span::new(at(start)?, at(end)?))
    }
}
