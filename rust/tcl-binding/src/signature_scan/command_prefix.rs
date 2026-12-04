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

//! Structural list-build compatibility for script-argument source assistance.
//! Callback inventory uses `OriginalCallbackPrefix` and its original issuer.

use tcl_lexer::{Token, TokenType};
use tcl_registry::facts::FactView;
use tcl_source::segment::SegmentedCommand;
use tcl_source::segment::segment_commands_with_offset_and_config;

/// Legacy structural list-build assistance for the explicit script-argument
/// compatibility path. Original callback consumers use their typed issuer.
#[must_use]
pub fn list_quoted_command_segment(
    registry: FactView<'_>,
    tok: Token,
    text: &str,
) -> Option<SegmentedCommand> {
    let inner = text.strip_prefix('[')?.strip_suffix(']')?;
    let content_start = tok.span.start() + u32::from(tok.content_offset);
    let mut segs = segment_commands_with_offset_and_config(
        inner,
        content_start,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    );
    if segs.len() != 1 {
        return None;
    }
    let seg = segs.pop()?;
    list_build_is_literal(registry, &seg).then_some(seg)
}

/// Whether an already-segmented command is a call to a
/// [`tcl_registry::Traits::BUILDS_COMMAND_PREFIX`] command (`list`) whose own
/// first argument is a literal, resolvable bareword.
///
/// Split out of [`list_quoted_command_segment`] so
/// [`crate::script_arg::list_build_effective_command`] applies exactly the
/// same guard to a segment it already holds, rather than re-deriving one.
#[must_use]
pub fn list_build_is_literal(registry: FactView<'_>, seg: &SegmentedCommand) -> bool {
    if seg.texts.len() < 2 {
        return false;
    }
    if !registry.get(&seg.texts[0]).is_some_and(|s| {
        s.traits
            .contains(tcl_registry::Traits::BUILDS_COMMAND_PREFIX)
    }) {
        return false;
    }
    let Some(head_tok) = seg.argv.get(1) else {
        return false;
    };
    if head_tok.kind != TokenType::Esc
        || head_tok.in_quote
        || seg.single_token_word.get(1) != Some(&true)
    {
        return false;
    }
    // The whole-word token guard owns the absence of substitutions. Decoded
    // name characters do not replace that syntax fact with a spelling test.
    seg.texts.get(1).is_some_and(|text| !text.is_empty())
}
