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

//! Navigation to `next` and `nextto` targets.

#[cfg(test)]
use super::utf16_col_to_char_col;
use crate::original_context::CurrentSourcePosition;
use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_names::method_receivers::canonicalise_class;
use tcl_lexer::LineIndex;

/// Resolve `TclOO` `next` / `nextto` at the cursor to the super-method's
/// `name_span`.
///
/// `next` inside `method m` of class `C` dispatches `m` one step further
/// down the object's MRO, resolved in `C`'s own MRO (the sound
/// single-dispatch approximation): the next class after `C` that provides
/// `m`.  `nextto Base` restarts the search at `Base`.  The enclosing class
/// and method are found from the cursor's byte offset.
pub(super) fn next_dispatch_target(
    analysis: &AnalysisResult,
    source: &str,
    _line_index: &LineIndex,
    line: u32,
    character: u32,
) -> Option<tcl_lexer::Span> {
    let cursor = CurrentSourcePosition::capture(source, analysis, line, character)?.offset();
    let input = analysis.resolved_input.as_ref()?;
    let (class_q, method, body) =
        tcl_compiler::analyser::class_hierarchy::original_source_member_at(
            analysis,
            &tcl_lexer::SourceImage::document(source),
            input.lexer_config(),
            cursor,
        )?;
    let (_, target) =
        crate::references::scan_next_dispatch_sites_with_target(source, analysis, body)
            .into_iter()
            .find(|(head, _)| head.start() <= cursor && cursor < head.end())?;
    let start_from = match target {
        Some(target) => Some(canonicalise_class(analysis, cursor, &target)?),
        None => None,
    };
    let hierarchy = analysis.class_hierarchy();
    let next_class = hierarchy.member_next_provider(
        &class_q,
        &method,
        &class_q,
        start_from.as_deref(),
        source,
    )?;
    let cd = analysis.all_classes.get(next_class)?;
    tcl_compiler::analyser::class_hierarchy::class_member_def(cd, &method).map(|md| md.name_span)
}

#[cfg(test)]
pub(crate) fn instance_method_at_cursor(
    source: &str,
    line: u32,
    character: u32,
    config: tcl_lexer::LexerConfig,
) -> Option<(String, String, bool)> {
    let line_text = source.split('\n').nth(line as usize)?;
    let chars: Vec<char> = line_text.chars().collect();
    let col = utf16_col_to_char_col(line_text, character).min(chars.len());

    // Method-name word bounds around the cursor.
    let (wstart, wend) = crate::hover::word_char_bounds(&chars, col)?;
    let method: String = chars[wstart..wend].iter().collect();
    if !method.chars().any(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }

    // A complete variable at this line's head already has canonical geometry.
    // FirstClose names may contain a literal `{`; it is not an enclosing script.
    let line_prefix: String = chars[..wstart].iter().collect();
    let line_head = line_prefix.trim();
    let sole_line_head = tcl_lexer::word_parts::whole_var_ref(line_head.as_bytes(), config)
        .ok()
        .flatten()
        .map(|_| line_head);

    // Command-segment start: nearest *unmatched* `;` / `[` / `{` to the
    // left, else the line start. Depth-tracked — a `]`/`}`
    // seen first means the following `[`/`{` closes a balanced
    // substitution that is itself part of the head (`[self] m`'s own
    // brackets), not a boundary to stop at; only a `[`/`{` with no
    // pending closer is a genuine enclosing scope.
    let mut seg_start = 0;
    let mut depth: i32 = 0;
    for i in (0..wstart).rev() {
        match chars[i] {
            ']' | '}' => depth += 1,
            '[' | '{' if depth > 0 => depth -= 1,
            '[' | '{' => {
                seg_start = i + 1;
                break;
            }
            ';' if depth == 0 => {
                seg_start = i + 1;
                break;
            }
            _ => {}
        }
    }
    // The head must be exactly one whitespace-delimited token (the
    // receiver), so the method is word-index 1 — *except* a command
    // substitution, which is one token by Tcl's own quoting rules even
    // though it can contain internal whitespace (`[self object]`):
    // checked as a whole before falling back to
    // `split_whitespace`, which would otherwise split it in two.
    let prefix: String = chars[seg_start..wstart].iter().collect();
    let trimmed = prefix.trim();
    let head = if let Some(head) = sole_line_head {
        head
    } else if tcl_compiler::value_shapes::parse_command_substitution_with_config(trimmed, config)
        .is_some()
    {
        trimmed
    } else {
        let head_tokens: Vec<&str> = prefix.split_whitespace().collect();
        if head_tokens.len() != 1 {
            return None;
        }
        head_tokens[0]
    };
    if head.starts_with('$') {
        // A complete sole substitution is source geometry, not receiver identity.
        // Its configured closer must consume the whole head before a reporting
        // name can reach the independent method/source owner below.
        tcl_lexer::word_parts::whole_var_ref(head.as_bytes(), config).ok()??;
        let inst = tcl_syntax::naming::var_reference_for_style(head, config.braced_var);
        if inst.is_empty() {
            return None;
        }
        Some((inst.to_string(), method, true))
    } else if tcl_compiler::value_shapes::parse_command_substitution_with_config(head, config)
        .is_some()
    {
        // A well-formed single command substitution (`[cmd ?args?]`) — e.g.
        // `TclOO`'s `[self]`/`[self object]`, a receiver the registry
        // resolves at compile time regardless of the object's runtime name
        // This function only extracts the receiver text;
        // whether `head` names anything real is answered downstream by the
        // original selected descriptor (`original_internal_dispatch`)
        // exactly as for a bareword receiver below — most substitutions
        // resolve to nothing there, which is the correct outcome, not a
        // reason to reject the shape here.
        Some((head.to_string(), method, false))
    } else {
        // Bare `objcmd` receiver — a plain word naming an object command.
        // Any other decorated head (`{…}`, quoted, an ill-formed `[…]`) is
        // not a bare object command; `logical_receiver_candidate_at` further
        // gates this on `created_instance_commands`.
        if head.is_empty() || head.contains(['[', ']', '{', '}', '"', '(', ')', '$']) {
            return None;
        }
        Some((head.to_string(), method, false))
    }
}
