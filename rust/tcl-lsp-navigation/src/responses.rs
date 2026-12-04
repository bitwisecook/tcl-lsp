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

//! Conversions from navigation results into LSP responses.

use ls_types::{
    CompletionItem, CompletionItemKind, CompletionTextEdit, Documentation, Hover, HoverContents,
    InsertTextFormat, MarkupContent, MarkupKind, ParameterInformation, ParameterLabel, Position,
    Range, SelectionRange, SignatureHelp, SignatureInformation, TextEdit,
};
use tcl_ide_assist::completion::{
    CompletionItem as CoreCompletionItem, CompletionKind as CoreCompletionKind,
};
use tcl_ide_assist::hover::{Hover as CoreHover, HoverKind as CoreHoverKind};
use tcl_ide_assist::signature_help::{
    ParameterInformation as CoreParameterInformation, SignatureHelp as CoreSignatureHelp,
    SignatureInformation as CoreSignatureInformation,
};
use tcl_ide_symbols::selection_range as core_selection_range;
use tcl_lsp_session::positions::lift_lsp_range;

fn lift_completion_kind(k: CoreCompletionKind) -> CompletionItemKind {
    match k {
        CoreCompletionKind::Variable => CompletionItemKind::VARIABLE,
        CoreCompletionKind::Function => CompletionItemKind::FUNCTION,
        CoreCompletionKind::EnumValue => CompletionItemKind::ENUM_MEMBER,
        CoreCompletionKind::Snippet => CompletionItemKind::SNIPPET,
    }
}

/// Convert a completion item, including its single-line replacement edit.
#[must_use]
pub fn lift_completion_item(item: CoreCompletionItem, line: u32) -> CompletionItem {
    // An explicit single-line replacement edit (var / switch / array) — the
    // editor applies it verbatim so the `$`/`-` prefix isn't dropped/duplicated.
    let text_edit = item.text_edit.map(|e| {
        CompletionTextEdit::Edit(TextEdit {
            range: Range {
                start: Position::new(line, e.start_char),
                end: Position::new(line, e.end_char),
            },
            new_text: e.new_text,
        })
    });
    let documentation = item.documentation.map(Documentation::String);
    CompletionItem {
        label: item.label,
        kind: Some(lift_completion_kind(item.kind)),
        insert_text: Some(item.insert_text),
        detail: item.detail,
        documentation,
        sort_text: item.sort_text,
        // Snippet items carry VS Code tabstop syntax and
        // filter on their `tcl-…` prefix.
        insert_text_format: item.is_snippet.then_some(InsertTextFormat::SNIPPET),
        filter_text: item.filter_text,
        text_edit,
        ..CompletionItem::default()
    }
}

/// Materialise the selection provider's flat-vector
/// representation into an `ls_types` `SelectionRange` tree.
///
/// The chain is innermost first, with each link
/// pointing at its parent index; the LSP wire shape recurses
/// outward via `parent: Option<Box<SelectionRange>>`.
///
/// An empty chain or an invalid parent index yields no selection range.
#[must_use]
pub fn materialise_selection_range(
    chain: &[core_selection_range::SelectionRange],
) -> Option<SelectionRange> {
    if chain.is_empty() {
        return None;
    }
    // Build LSP records bottom-up so the parent box for index
    // `i` is already constructed when we wrap index `i-1`.
    let mut wrapped: Vec<Option<SelectionRange>> = chain.iter().map(|_| None).collect();
    // Process in reverse (outermost first) so each link's
    // parent — at a higher index — is already populated.
    for (i, link) in chain.iter().enumerate().rev() {
        let parent = match link.parent_index {
            Some(parent) => Some(Box::new(wrapped.get(parent)?.as_ref()?.clone())),
            None => None,
        };
        wrapped[i] = Some(SelectionRange {
            range: lift_lsp_range(link.range),
            parent,
        });
    }
    wrapped.into_iter().next().flatten()
}

fn lift_parameter_information(p: CoreParameterInformation) -> ParameterInformation {
    ParameterInformation {
        label: ParameterLabel::Simple(p.label),
        documentation: None,
    }
}

fn lift_signature_information(s: CoreSignatureInformation) -> SignatureInformation {
    SignatureInformation {
        label: s.label,
        documentation: s.documentation.map(|d| {
            Documentation::MarkupContent(MarkupContent {
                kind: MarkupKind::Markdown,
                value: d,
            })
        }),
        parameters: Some(
            s.parameters
                .into_iter()
                .map(lift_parameter_information)
                .collect(),
        ),
        active_parameter: None,
    }
}

/// Convert the signatures and active parameter selected by the provider.
#[must_use]
pub fn lift_signature_help(h: CoreSignatureHelp) -> SignatureHelp {
    SignatureHelp {
        signatures: h
            .signatures
            .into_iter()
            .map(lift_signature_information)
            .collect(),
        active_signature: Some(h.active_signature),
        active_parameter: Some(h.active_parameter),
    }
}

/// Convert the Markdown hover produced by the provider.
#[must_use]
pub fn lift_hover(h: CoreHover) -> Hover {
    let kind = match h.kind {
        CoreHoverKind::Markdown => MarkupKind::Markdown,
    };
    Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind,
            value: h.value,
        }),
        range: None,
    }
}
