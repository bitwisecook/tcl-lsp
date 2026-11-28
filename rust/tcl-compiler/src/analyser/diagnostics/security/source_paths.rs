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

//! Existing channel/file advice from selected original path operands.

use crate::analyser::DiagnosticSubject;
use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;
use tcl_registry::Traits;

/// Declared post-head sink ordinals retain the command descriptor's coordinate,
/// including captured prefixes. Access/permission operands do not influence
/// pipeline classification. No current channel is established.
fn channel_path_arguments(schema: &tcl_registry::ResolvedInvocation<'_, '_>) -> Option<Vec<usize>> {
    if !schema.semantics.traits.contains(Traits::OPENS_CHANNEL)
        || schema.semantics.traits.contains(Traits::TAINT_SOURCE)
    {
        return None;
    }
    let count = schema.words.arguments().exact_argv_len()?;
    let selected = schema.authored_source_descriptors();
    Some(
        selected
            .command
            .taint_code_sink_args?
            .iter()
            .map(|&index| usize::from(index))
            .filter(|&index| index < count)
            .collect(),
    )
}

fn source_file_argument(schema: &tcl_registry::ResolvedInvocation<'_, '_>) -> Option<usize> {
    schema.authored_source_file_argument()
}

fn path_arguments(
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
) -> Vec<(DiagCode, RegistrySourceDiagnosticKind, usize)> {
    let mut positions = channel_path_arguments(schema)
        .unwrap_or_default()
        .into_iter()
        .map(|argument| {
            (
                DiagCode::W103,
                RegistrySourceDiagnosticKind::ChannelPath,
                argument,
            )
        })
        .collect::<Vec<_>>();
    if let Some(argument) = source_file_argument(schema) {
        positions.push((
            DiagCode::W300,
            RegistrySourceDiagnosticKind::SourceFilePath,
            argument,
        ));
    }
    positions
}

fn pipeline_prefix(word: &tcl_lexer::NativeWord) -> bool {
    let arena = word.executable_parts();
    arena
        .list(arena.root())
        .first()
        .and_then(|part| arena.text(part))
        .is_some_and(|text| tcl_syntax::pipeline::open_pipeline_script(text).is_some())
}

/// A proven value is an independent advisory facet; the original source word
/// and captured producer ordinal stay unchanged. Unknown dynamic words keep
/// the existing warning. These findings establish no native channel/file entry.
fn path_diagnostic(
    original: &OriginalDiagnosticInvocation,
    argument: usize,
    kind: RegistrySourceDiagnosticKind,
) -> Option<Diagnostic> {
    let word = original.word(argument)?;
    let command = original.command();
    let value = original.literal(argument);
    let dynamic = super::super::usage::original_word_has_substitution(word);
    let (code, severity, message) = match kind {
        RegistrySourceDiagnosticKind::ChannelPath => {
            if let Some(value) = value {
                tcl_syntax::pipeline::open_pipeline_script(value.as_bytes())?;
                (
                    DiagCode::W103,
                    Severity::Hint,
                    format!(
                        "{command} with a pipeline (\"|\") executes an external command. Ensure the command is not influenced by untrusted input."
                    ),
                )
            } else if dynamic && pipeline_prefix(word) {
                (
                    DiagCode::W103,
                    Severity::Warning,
                    format!(
                        "{command} with a pipeline containing variable/command substitution risks command injection. Validate and sanitize the command before passing to {command}."
                    ),
                )
            } else if dynamic {
                (
                    DiagCode::W103,
                    Severity::Warning,
                    format!(
                        "{command} with a dynamic argument (variable or command substitution): if the value starts with \"|\", it will execute a command pipeline. Validate input or use explicit I/O commands."
                    ),
                )
            } else {
                return None;
            }
        }
        RegistrySourceDiagnosticKind::SourceFilePath if value.is_none() && dynamic => (
            DiagCode::W300,
            Severity::Warning,
            format!(
                "{command} with a dynamic path (variable or command substitution) executes arbitrary Tcl code. Ensure the path is not influenced by untrusted input."
            ),
        ),
        _ => return None,
    };
    let subject = original.subject(kind, Some(argument))?;
    Some(Diagnostic::new(code, word.span(), message, severity).with_subject(subject))
}

impl Analyser {
    pub(in crate::analyser) fn emit_w103_open_pipeline(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let Some(arguments) = original.with_schema(channel_path_arguments).flatten() else {
            return;
        };
        self.result
            .diagnostics
            .extend(arguments.into_iter().filter_map(|argument| {
                path_diagnostic(
                    original,
                    argument,
                    RegistrySourceDiagnosticKind::ChannelPath,
                )
            }));
    }

    pub(in crate::analyser) fn emit_w300_source_variable(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source) {
            return;
        }
        let Some(argument) = original.with_schema(source_file_argument).flatten() else {
            return;
        };
        self.result.diagnostics.extend(path_diagnostic(
            original,
            argument,
            RegistrySourceDiagnosticKind::SourceFilePath,
        ));
    }

    /// Called after the whole-CU `WordIndex` proves an original written value at
    /// its authentic source point. Missing/stale CUs retain the old warning;
    /// captures never borrow the calling site's value proof.
    pub(in crate::analyser) fn refine_original_path_arguments(
        &mut self,
        written: &OriginalDiagnosticInvocation,
        projected: &OriginalDiagnosticInvocation,
    ) {
        if written.words() != projected.words()
            || !projected.matches_analysis(&self.result, &self.source)
        {
            return;
        }
        let (Some(written_positions), Some(positions)) = (
            written.with_schema(path_arguments),
            projected.with_schema(path_arguments),
        ) else {
            return;
        };
        for (code, kind, argument) in positions {
            let value_proven = projected
                .supplemental_literals()
                .iter()
                .any(|(ordinal, _)| *ordinal == argument);
            if !value_proven && written_positions.contains(&(code, kind, argument)) {
                continue;
            }

            self.result.diagnostics.retain(|diagnostic| !(diagnostic.code == code
                && matches!(diagnostic.subject(), Some(DiagnosticSubject::RegistrySource(subject))
                    if subject.kind() == kind && subject.words() == written.words()
                        && subject.argument() == Some(argument))));
            self.result
                .diagnostics
                .extend(path_diagnostic(projected, argument, kind));
        }
    }
}
