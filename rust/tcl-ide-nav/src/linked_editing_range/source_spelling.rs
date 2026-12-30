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

//! Intentional mirrored source spelling, independently of semantic rename.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;
use tcl_ide_names::declarations::OriginalDeclarationDocument;
use tcl_lexer::{SourceImage, Span};

/// One current declaration and its observed direct self-call source components.
/// A future name is not supplied by linked editing. The permitted operation is
/// intentional source spelling authoring; prospective collisions, observers and
/// complete rename equivalence remain unproved and require the rename planner.
pub(super) struct OriginalLinkedSourceSpelling<'a> {
    spans: Vec<Span>,
    text: &'a str,
}

impl<'a> OriginalLinkedSourceSpelling<'a> {
    pub(super) fn capture(
        source: &'a str,
        analysis: &AnalysisResult,
        line: u32,
        character: u32,
        admits_native: impl Fn(
            OriginalDeclarationDocument<'_>,
            &OriginalDeclarationIdentity,
            u32,
        ) -> bool,
    ) -> Option<Self> {
        // naming.consumer.original-linked-editing
        // docs/design/analysis/name-resolution-proofs/original-linked-editing.md
        let position = tcl_ide_model::original_context::CurrentSourcePosition::capture(
            source, analysis, line, character,
        )?;
        let cursor = position.offset();
        let image = SourceImage::document(source);
        if analysis
            .original_variable_root_in_source(&image, position.context().config(), cursor)
            .is_some()
        {
            return None;
        }
        let mut candidates = Vec::new();
        if analysis.allows_lexical_declaration_advice() {
            let input = analysis.resolved_input.as_ref()?;
            for declaration in analysis.logical_source_procedure_declarations() {
                if !declaration.matches_source(&image, input) {
                    continue;
                }
                let word = declaration.original_name_word()?;
                let Some(extent) =
                    tcl_ide_names::original_name_edit::original_plain_source_command_tail(
                        source, analysis, word,
                    )
                else {
                    continue;
                };
                let text = source.get(extent.as_range())?;
                if !plain_component(text) {
                    continue;
                }
                let mut spans = vec![extent];
                for call in tcl_binding::registry_invocation::source_structure::source_logical_procedure_calls(source, analysis)? {
                    let Some(head) = call.original_words().first() else {
                        continue;
                    };
                    if !contains(declaration.metadata().body_span, head.span().start()) {
                        continue;
                    }
                    // This intentional spelling group retains a conditional source
                    // link; runtime applicability belongs to semantic rename.
                    if call.declaration(analysis) != Some(declaration)
                        || !call.lineage().is_empty()
                        || call.captured_argument_count() != 0
                    {
                        continue;
                    }
                    let Some(head) = call.original_words().first() else {
                        continue;
                    };
                    if let Some(span) =
                        tcl_ide_names::original_name_edit::original_plain_source_command_tail(
                            source, analysis, head,
                        )
                        && source.get(span.as_range()) == Some(text)
                    {
                        spans.push(span);
                    }
                }
                if spans.len() > 1 && spans.iter().any(|span| contains(*span, cursor)) {
                    candidates.push(Self { spans, text });
                }
            }
        } else {
            Self::append_native_candidates(
                source,
                analysis,
                cursor,
                &admits_native,
                &mut candidates,
            )?;
        }
        if candidates.len() != 1 {
            return None;
        }
        candidates.pop()
    }

    fn append_native_candidates(
        source: &'a str,
        analysis: &AnalysisResult,
        cursor: u32,
        admits_native: &impl Fn(
            OriginalDeclarationDocument<'_>,
            &OriginalDeclarationIdentity,
            u32,
        ) -> bool,
        candidates: &mut Vec<Self>,
    ) -> Option<()> {
        // This local owner is request-scoped; it is never a wire locator or
        // evidence that another equal-byte document has the same identity.
        let document = OriginalDeclarationDocument {
            uri: "",
            source,
            analysis,
        };
        for declaration in analysis.original_procedure_declarations() {
            let identity = OriginalDeclarationIdentity::for_procedure(
                document.uri,
                source,
                analysis,
                declaration,
            )?;
            let input = identity.input()?;
            let extent = tcl_ide_names::original_name_edit::original_static_name_value_span(
                input,
                input.policy().recipe().command_tail_extent(input.bytes())?,
            )?;
            let text = source.get(extent.as_range())?;
            if !plain_component(text) {
                continue;
            }
            let mut spans = vec![extent];
            for invocation in &analysis.command_invocations {
                if invocation.indirect
                    || !invocation.lookup.is_execution_site()
                    || !contains(declaration.metadata().body_span, invocation.range.start())
                    || !tcl_ide_names::declarations::invocation_targets_declaration(
                        source,
                        analysis,
                        invocation,
                        declaration,
                        false,
                    )
                {
                    continue;
                }
                let Some(input) = &invocation.original_name_input else {
                    continue;
                };
                let Some(component) = input.policy().recipe().command_tail_extent(input.bytes())
                else {
                    continue;
                };
                let Some(span) = tcl_ide_names::original_name_edit::original_static_name_value_span(
                    input, component,
                ) else {
                    continue;
                };
                if source.get(span.as_range()) == Some(text) {
                    spans.push(span);
                }
            }
            if spans.len() > 1 && spans.iter().any(|span| contains(*span, cursor)) {
                // Existing atomic preparation independently closes current
                // publication, source coverage and observer/link obligations.
                // Its current-tail proposal proves no future-name collision.
                // Where that proof stops, a name that is written nowhere else
                // leaves no other observer in this source.
                (admits_native(document, &identity, cursor)
                    || written_only_at(source, text, &spans))
                .then_some(())?;
                candidates.push(Self { spans, text });
            }
        }
        Some(())
    }

    pub(super) fn spans(&self) -> &[Span] {
        &self.spans
    }

    pub(super) fn text(&self) -> &str {
        self.text
    }
}

/// Whether every whole-word `text` of `source` is one of `spans`.
fn written_only_at(source: &str, text: &str, spans: &[Span]) -> bool {
    let is_word = |byte: Option<&u8>| {
        byte.is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_' || !byte.is_ascii())
    };
    let bytes = source.as_bytes();
    source.match_indices(text).all(|(start, _)| {
        let end = start + text.len();
        is_word(start.checked_sub(1).and_then(|before| bytes.get(before)))
            || is_word(bytes.get(end))
            || spans.iter().any(|span| span.as_range() == (start..end))
    })
}

fn contains(span: Span, offset: u32) -> bool {
    span.start() <= offset && offset < span.end()
}

fn plain_component(text: &str) -> bool {
    !text.is_empty()
        && !text.chars().any(|character| {
            character.is_whitespace()
                || character.is_control()
                || matches!(
                    character,
                    '\\' | '{' | '}' | '[' | ']' | ';' | '$' | '"' | ':' | '#'
                )
        })
        && (!text.is_ascii()
            || text
                .as_bytes()
                .first()
                .is_some_and(|first| first.is_ascii_alphabetic() || *first == b'_')
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'))
}
