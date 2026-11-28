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

//! Property option candidates from original declarations and their selected
//! accessor protocol. This does not establish property installation or lookup.

use super::{CompletionEdit, CompletionItem, CompletionKind};
use tcl_compiler::analyser::types::MemberSide;
use tcl_compiler::analyser::{AnalysisResult, ClassDef};
use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
use tcl_core_types::NameBytes;
use tcl_lexer::{SourceImage, Span};
use tcl_names::word::SignatureSourceNameKey;
use tcl_registry::commands::tcl::TclOoPropertyKind;
use tcl_registry::definer::SourcePropertyCompletionRole;

pub(super) fn items(
    source: &str,
    cursor: u32,
    line: u32,
    analysis: &AnalysisResult,
    partial: &str,
) -> Option<Vec<CompletionItem>> {
    let config = analysis.body_lexer_config?;
    let image = SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return None;
    }
    let receiver = crate::original_oo::instance_completion_source(analysis, source, cursor)?;
    let root = receiver.class;
    let selector_word = receiver.argument_word(0)?;
    if receiver.is_written_argument(0) && selector_word.word_span().end() >= cursor {
        return None;
    }
    let selector = receiver.argument_input(0)?;
    let arguments = receiver.argument_count()?.checked_sub(1)?;
    let current = (1..=arguments).find_map(|ordinal| {
        let word = receiver.argument_word(ordinal)?;
        (receiver.is_written_argument(ordinal)
            && word.word_span().start() <= cursor
            && cursor <= word.word_span().end())
        .then_some((ordinal - 1, word))
    });
    let (ordinal, replacement) = if let Some((ordinal, word)) = current {
        let key = SignatureSourceNameKey::from_original_native_word(
            word,
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
            selector.policy(),
        )?;
        (ordinal, Some(SignatureSourceNameInput::OriginalWord(key)))
    } else {
        let end = receiver.original_words().last()?.word_span().end();
        if !crate::original_oo::instance_completion::completion_gap(source, end, cursor, config) {
            return None;
        }
        (arguments, None)
    };
    candidate_items(
        source,
        analysis,
        root,
        &selector,
        (cursor, line),
        (ordinal, arguments),
        (replacement.as_ref(), partial),
    )
}

fn candidate_items(
    source: &str,
    analysis: &AnalysisResult,
    root: &SourceDeclarationMetadata<ClassDef>,
    selector: &SignatureSourceNameInput,
    (cursor, line): (u32, u32),
    (ordinal, arguments): (usize, usize),
    (replacement, partial): (Option<&SignatureSourceNameInput>, &str),
) -> Option<Vec<CompletionItem>> {
    let config = analysis.body_lexer_config?;
    let image = SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return Some(Vec::new());
    }
    let providers = tcl_compiler::analyser::class_hierarchy::original_metadata::original_instance_metadata_order(analysis, root)?;
    if providers.iter().any(|provider| {
        !provider
            .metadata()
            .original_properties
            .side_matches_producer_input(MemberSide::Instance, analysis)
    }) {
        return Some(Vec::new());
    }
    let mut seen_names = Vec::new();
    let mut seen_options = Vec::new();
    let mut items = Vec::new();
    let mut recognised = false;
    for provider in providers {
        let ledger = &provider.metadata().original_properties;
        let properties = ledger.properties(MemberSide::Instance)?;
        for property in properties {
            let input = property.original_name_input();
            let name = (NameBytes::from(input.bytes()), input.policy());
            if seen_names.contains(&name) {
                continue;
            }
            seen_names.push(name);
            let Some(role) = property.accessor_completion_role(selector, ordinal, arguments) else {
                continue;
            };
            recognised = true;
            let allowed = match role {
                SourcePropertyCompletionRole::Readable => matches!(
                    property.kind(),
                    TclOoPropertyKind::Readable | TclOoPropertyKind::ReadWrite
                ),
                SourcePropertyCompletionRole::Writable => matches!(
                    property.kind(),
                    TclOoPropertyKind::Writable | TclOoPropertyKind::ReadWrite
                ),
                SourcePropertyCompletionRole::ReadOrWrite => true,
            };
            if !allowed {
                continue;
            }
            if !property.matches_original_declaration_source(source, analysis, provider) {
                continue;
            }
            let option = property.option_name()?;
            let bytes = option.selected();
            let identity = (NameBytes::from(bytes), input.policy());
            if seen_options.contains(&identity) {
                continue;
            }
            let spelling = tcl_syntax::backslash::native_literal_source_word(
                bytes,
                image.channel(),
                config,
                input.policy().string_protocol(),
            )?;
            let label = std::str::from_utf8(bytes).map_or_else(|_| spelling.clone(), str::to_owned);
            if !label.starts_with(partial) && !spelling.starts_with(partial) {
                continue;
            }
            let (span, text) = if let Some(replacement) = replacement {
                let edits = crate::original_name_edit::original_name_input_edits(
                    &image,
                    &[(replacement.clone(), NameBytes::from(bytes))],
                )?;
                let [edit] = edits.as_slice() else {
                    return Some(Vec::new());
                };
                (edit.span(), edit.text().to_owned())
            } else {
                (Span::empty(cursor), spelling.clone())
            };
            let index = tcl_lexer::LineIndex::new(source);
            let begin = index.position_at_utf16(span.start(), source);
            let end = index.position_at_utf16(span.end(), source);
            if begin.line != line || end.line != line {
                continue;
            }
            seen_options.push(identity);
            items.push(CompletionItem {
                label,
                insert_text: spelling,
                kind: CompletionKind::EnumValue,
                detail: Some("property option — source declaration candidate".to_owned()),
                text_edit: Some(CompletionEdit {
                    start_char: begin.character.get(),
                    end_char: end.character.get(),
                    new_text: text,
                }),
                ..CompletionItem::default()
            });
        }
    }
    items.sort_by(|left, right| left.label.cmp(&right.label));
    recognised.then_some(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn original_property_option_bytes(
        item: &CompletionItem,
        config: tcl_lexer::LexerConfig,
        policy: tcl_syntax::naming::NamePolicyProtocol,
    ) -> Vec<u8> {
        let image = SourceImage::document(&item.insert_text);
        let plan = tcl_lexer::native_script_words_in(
            image.clone(),
            Span::new(0, u32::try_from(image.len()).unwrap()),
            config,
        )
        .unwrap();
        SignatureSourceNameKey::from_original_native_word(
            &plan.commands[0].words[0],
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
            policy,
        )
        .unwrap()
        .bytes()
        .to_vec()
    }

    fn assert_original_property_option_spellings<'a>(
        items: impl Iterator<Item = &'a CompletionItem>,
        config: tcl_lexer::LexerConfig,
        policy: tcl_syntax::naming::NamePolicyProtocol,
    ) {
        for item in items {
            let rendered = SourceImage::document(&item.insert_text);
            let plan = tcl_lexer::native_script_words_in(
                rendered.clone(),
                Span::new(0, u32::try_from(rendered.len()).unwrap()),
                config,
            )
            .unwrap();
            let key = SignatureSourceNameKey::from_original_native_word(
                &plan.commands[0].words[0],
                tcl_syntax::word_rules::WordValueRules::from_config(&config),
                policy,
            )
            .unwrap();
            assert!(
                [b"-p\xed\xa0\x80".as_slice(), b"-p\xed\xa0\x81", b"-shared"]
                    .contains(&key.bytes()),
                "{:?}",
                key.bytes()
            );
        }
    }

    fn assert_original_property_option_refusals(
        source: &str,
        analysis: &AnalysisResult,
        root: &SourceDeclarationMetadata<ClassDef>,
        selector: &SignatureSourceNameInput,
    ) {
        assert!(
            candidate_items(source, analysis, root, selector, (0, 0), (1, 2), (None, "")).is_none()
        );
        assert_eq!(
            candidate_items(
                &format!("#{source}"),
                analysis,
                root,
                selector,
                (0, 0),
                (0, 1),
                (None, "")
            )
            .unwrap(),
            [] as [crate::completion::CompletionItem; 0]
        );
    }

    fn assert_foreign_property_context_is_terminal(
        source: &str,
        analysis: &AnalysisResult,
        selector: &SignatureSourceNameInput,
    ) {
        let mut mixed = analysis.clone();
        mixed.original_class_metadata = Analyser::new()
            .analyse(source, "tcl9.1")
            .original_class_metadata;
        let foreign_root = mixed.original_class_declarations().next().unwrap();
        assert!(
            foreign_root
                .metadata()
                .original_properties
                .declarations()
                .next()
                .is_some()
        );
        assert_eq!(
            candidate_items(
                source,
                &mixed,
                foreign_root,
                selector,
                (0, 0),
                (0, 1),
                (None, "")
            )
            .expect("foreign property context must remain terminal"),
            [] as [crate::completion::CompletionItem; 0]
        );
    }
}
