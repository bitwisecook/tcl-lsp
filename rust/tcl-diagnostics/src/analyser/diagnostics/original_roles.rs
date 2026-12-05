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

//! Diagnostic operands selected by their retained original source owners.

use std::sync::Arc;

use crate::analyser::diagnostic_registry::{
    DeclaredSourceDiagnosticKind, DeclaredSourceDiagnosticSubject, OriginalDiagnosticInvocation,
    RegistrySourceDiagnosticKind,
};

pub(super) struct OriginalChannelArgument {
    pub word: tcl_lexer::NativeWord,
    pub literal: Option<Vec<u8>>,
    pub subject: crate::analyser::DiagnosticSubject,
}

/// Complete roles and genuine written operands are independent requirements.
/// Captured prefix values without a call-site word cannot acquire an anchor.
pub(super) fn channel_arguments(
    source: &str,
    analysis: &crate::analyser::AnalysisResult,
    tokens: &tcl_binding::command_binding::ir::CommandTokens,
    context: Arc<tcl_registry::model::ContextRegistry>,
) -> Vec<OriginalChannelArgument> {
    use tcl_binding::registry_invocation::source_structure::{
        original_declared_words_for_tokens, original_registry_words_for_tokens,
    };
    if let Some(original) = original_registry_words_for_tokens(source, analysis, tokens)
        .and_then(|words| OriginalDiagnosticInvocation::new(words, context))
    {
        return original
            .words()
            .roles()
            .into_iter()
            .flatten()
            .filter(|(_, role)| *role == tcl_registry::ArgRole::Channel)
            .filter_map(|&(argument, _)| {
                Some(OriginalChannelArgument {
                    word: original.word(argument)?.clone(),
                    literal: original
                        .words()
                        .arguments()
                        .get(argument)?
                        .literal_bytes()
                        .map(<[u8]>::to_vec),
                    subject: original.subject(
                        RegistrySourceDiagnosticKind::ChannelArgument,
                        Some(argument),
                    )?,
                })
            })
            .collect();
    }
    let Some(words) = original_declared_words_for_tokens(source, analysis, tokens) else {
        return Vec::new();
    };
    let Some(roles) = words.supplied_argument_roles() else {
        return Vec::new();
    };
    let words = Arc::new(words);
    roles
        .into_iter()
        .filter(|(_, role)| *role == tcl_registry::ArgRole::Channel)
        .filter_map(|(argument, _)| {
            let word = words.argument_word(argument)?;
            if word.group().expand {
                return None;
            }
            Some(OriginalChannelArgument {
                word: word.clone(),
                literal: words
                    .arguments()
                    .get(argument)?
                    .literal_bytes()
                    .map(<[u8]>::to_vec),
                subject: DeclaredSourceDiagnosticSubject::at_extent(
                    Arc::clone(&words),
                    DeclaredSourceDiagnosticKind::ChannelArgument,
                    word.span(),
                )?,
            })
        })
        .collect()
}

/// Whole scalar substitution, as decomposed by the original word scanner.
/// Interpolation, array indices and braced literal dollars do not qualify.
pub(super) fn scalar_variable_reference(
    word: &tcl_lexer::NativeWord,
) -> Option<(String, tcl_lexer::Span)> {
    let parts = word.parts().ok()?;
    let [part] = parts.as_slice() else {
        return None;
    };
    let tcl_lexer::WordPart::Variable(variable) = &part.part else {
        return None;
    };
    if variable.index.is_some() {
        return None;
    }
    Some((
        std::str::from_utf8(variable.name).ok()?.to_owned(),
        tcl_lexer::Span::new(
            u32::try_from(part.start).ok()?,
            u32::try_from(part.end).ok()?,
        ),
    ))
}
