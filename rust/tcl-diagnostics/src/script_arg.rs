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

//! Structural source assistance for scripts built with a list-prefix command.
//!
//! A single command substitution such as `[list upvar 1 a b]` can retain its
//! source word layout for compatibility consumers. The registry selects the
//! builder's `BUILDS_COMMAND_PREFIX` trait; a complete literal bare head and
//! one inner command are required. Dynamic heads and multiple commands decline.
//!
//! This projection supplies source spans and syntax. It does not establish an
//! entered script, an effective Native argument vector, command selection or
//! a frame. Original callback and script-body consumers use their independently
//! selected typed issuers for those questions. The enclosing command's selected
//! argument roles determine whether a value occupies a script position.
//!
//! Builder arguments undergo substitution in the building frame. Their source
//! spans describe the expressions that produce list elements; they do not turn
//! unknown values into literals or move variable reads into a later frame.
//!
//! [`Traits::BUILDS_COMMAND_PREFIX`]: tcl_registry::Traits::BUILDS_COMMAND_PREFIX

use tcl_lexer::{Span, Token, TokenType};
use tcl_registry::facts::FactView;

use tcl_source::segment::SegmentedCommand;

/// Project the source layout of a single literal-head list-built script.
///
/// `tok` and `text` retain the complete command-substitution word. The returned
/// segment drops the builder head and preserves the original producer spans.
/// This compatibility projection supplies neither Native dispatch nor entered
/// script execution; callers retain the enclosing selected argument role.
#[must_use]
pub fn list_quoted_script_command(
    registry: FactView<'_>,
    tok: Token,
    text: &str,
) -> Option<SegmentedCommand> {
    if tok.kind != TokenType::Cmd {
        return None;
    }
    let seg = tcl_binding::signature_scan::command_prefix::list_quoted_command_segment(
        registry, tok, text,
    )?;
    drop_leading_word(&seg)
}

/// Project only the written target geometry from the sealed original builder
/// and its selected source target. Captured alias arguments cannot borrow
/// written spans. This supplies no execution, value object or entered frame.
pub(crate) fn original_list_built_script_command(
    words: &tcl_binding::registry_invocation::source_structure::OriginalRegistryWords,
    producer: &SegmentedCommand,
) -> Option<SegmentedCommand> {
    use tcl_binding::registry_invocation::InvocationWordOrigin;
    use tcl_binding::registry_invocation::source_structure::OriginalRegistrySource;
    let OriginalRegistrySource::ProducedPrefix(prefix) = words.source() else {
        return None;
    };
    let originals = prefix.producer().original_words();
    let head = originals.first()?;
    let image = head.image();
    let config = head.config();
    let tokens = tcl_binding::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::from_image(image),
        config,
        producer,
    );
    let captured = tcl_binding::registry_invocation::original_native_compiler_words(
        image,
        tokens.words(),
        producer.argv.first()?.span.start(),
        config,
    )?;
    if captured != originals
        || words.origins()
            != (1..originals.len())
                .map(InvocationWordOrigin::Written)
                .collect::<Vec<_>>()
    {
        return None;
    }
    drop_leading_word(producer)
}

/// [`list_quoted_script_command`] for a `list HEAD word …` call that is
/// **already segmented** — the shape the semantic-token walker meets, since
/// it recurses into every `[…]` and segments its content before classifying
/// the words.
///
/// The caller owns the "is this position actually a script?" question:
/// `list` only ever returns a value, so `set data [list upvar 1 a b]` builds
/// no command at all.  Answering that needs the *enclosing* argument's role,
/// which this function cannot see.
#[must_use]
pub fn list_build_effective_command(
    registry: FactView<'_>,
    seg: &SegmentedCommand,
) -> Option<SegmentedCommand> {
    tcl_binding::signature_scan::command_prefix::list_build_is_literal(registry, seg)
        .then(|| drop_leading_word(seg))
        .flatten()
}

/// Drop the builder head while retaining the remaining source geometry.
fn drop_leading_word(seg: &SegmentedCommand) -> Option<SegmentedCommand> {
    let head = *seg.argv.get(1)?;
    let start = head.span.start();
    Some(SegmentedCommand {
        span: Span::new(start, seg.span.end().max(start)),
        argv: seg.argv.get(1..)?.to_vec(),
        texts: seg.texts.get(1..)?.to_vec(),
        word_fragments: seg.word_fragments.get(1..)?.to_vec(),
        single_token_word: seg.single_token_word.get(1..)?.to_vec(),
        // Everything from the new head onwards; the dropped `list` word's own
        // tokens must not stay, or a `$`-token walk would credit them twice.
        all_tokens: seg
            .all_tokens
            .iter()
            .filter(|t| t.span.start() >= start)
            .copied()
            .collect(),
        is_partial: seg.is_partial,
        partial_delimiter: seg.partial_delimiter,
        // `{*}` markers are per-word and the leading word is gone; a list
        // build never carries one anyway (it would make the word count
        // unknowable, and `list_quoted_command_segment` requires a literal
        // head).
        expand_word: None,
        preceding_comment: None,
    })
}
