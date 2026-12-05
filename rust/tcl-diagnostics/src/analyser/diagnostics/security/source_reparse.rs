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

//! Source reparse advice over original selected outer and nested calls.

use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;
use tcl_registry::Traits;

impl Analyser {
    /// The single child retains its original lookup horizon and selected
    /// return descriptor. This source idiom supplies no measured result value.
    pub(super) fn original_canonical_list_substitution(
        &self,
        word: &tcl_lexer::NativeWord,
    ) -> bool {
        self.original_substitution_call(word).is_some_and(|child| {
            child.with_schema(|schema| schema.return_type() == Some(tcl_registry::TclType::List))
                == Some(true)
        })
    }

    /// The selected descriptor owns concatenation; the original word arena
    /// owns lexical substitutions, including quoted braces and captured words.
    pub(in crate::analyser) fn emit_w101_eval_string_concat(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source)
            || original.with_schema(|schema| {
                schema
                    .semantics
                    .traits
                    .contains(Traits::SCRIPT_CONCATENATES_ARGS | Traits::TAINT_SINK)
                    && !schema
                        .semantics
                        .traits
                        .contains(Traits::EVALUATES_IN_SHIFTED_FRAME)
                    && !schema
                        .authored_source_descriptors()
                        .subcommand
                        .is_some_and(|selected| {
                            schema
                                .authored_source_descriptors()
                                .command
                                .taint_interp_eval_subcommands
                                .contains(&selected.name)
                        })
            }) != Some(true)
        {
            return;
        }
        let count = original.words().arguments().len();
        if count == 1
            && original
                .word(0)
                .is_some_and(|word| self.original_canonical_list_substitution(word))
        {
            return;
        }
        let Some((argument, word)) = (0..count).find_map(|argument| {
            let word = original.word(argument)?;
            super::super::usage::original_word_has_substitution(word).then_some((argument, word))
        }) else {
            return;
        };
        let Some(subject) =
            original.subject(RegistrySourceDiagnosticKind::ScriptReparse, Some(argument))
        else {
            return;
        };
        let command = original.command();
        let fixes = self.original_eval_list_fix(original, argument);
        self.result.diagnostics.push(Diagnostic::new(
            DiagCode::W101,
            word.span(),
            format!("{command} with substituted arguments risks code injection. Prefer direct invocation or {{*}}$cmdList to preserve argument boundaries."),
            Severity::Warning,
        ).with_subject(subject).with_fixes(fixes));
    }

    /// A new list command is unwritten source. Its binding and intended change
    /// in reparsing require review independently of the original word geometry.
    fn original_eval_list_fix(
        &self,
        original: &OriginalDiagnosticInvocation,
        argument: usize,
    ) -> Vec<tcl_model::diagnostic::CodeFix> {
        let Some(word) = original.word(argument) else {
            return Vec::new();
        };
        if original.written_index(argument).is_none()
            || word.group().kind != tcl_lexer::WordKind::Quoted
            || word.image().bytes() != self.source.as_bytes()
        {
            return Vec::new();
        }
        let Some(inner) = word
            .content_span()
            .ok()
            .and_then(|span| self.source.get(span.as_range()))
        else {
            return Vec::new();
        };
        let arena = word.executable_parts();
        let changes_literal_quoting = arena.list(arena.root()).iter().any(|part| {
            arena
                .text(part)
                .is_some_and(|text| text.iter().any(|byte| matches!(byte, b'{' | b'}' | b'"')))
        });
        if inner.is_empty()
            || inner.contains('\n')
            || inner.contains('\\')
            || changes_literal_quoting
        {
            return Vec::new();
        }
        vec![tcl_model::diagnostic::CodeFix {
            span: word.span(),
            new_text: format!("[list {inner}]"),
            description: "Rewrite as a list; review the list command binding and intended argument boundaries".to_owned(),
            safety: tcl_model::diagnostic::FixSafety::RequiresReview,
        }]
    }

    /// Both reparse and substitution behavior come from actual selected source
    /// descriptors. Raw bracket text and reporting heads cannot choose either.
    pub(in crate::analyser) fn emit_w309_eval_subst_double_decode(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        let Some(original) = original else { return };
        if !original.matches_analysis(&self.result, &self.source)
            || original.with_schema(|schema| {
                schema
                    .semantics
                    .traits
                    .contains(Traits::EVALUATES_CODE | Traits::TAINT_SINK)
            }) != Some(true)
        {
            return;
        }
        for argument in 0..original.words().arguments().len() {
            let Some(word) = original.word(argument) else {
                continue;
            };
            let Some(child) = self.original_substitution_call(word) else {
                continue;
            };
            if child.with_schema(|schema| schema.substitutions_performed().is_some()) != Some(true)
            {
                continue;
            }
            let Some(subject) =
                original.subject(RegistrySourceDiagnosticKind::ScriptReparse, Some(argument))
            else {
                continue;
            };
            let command = original.command();
            let inner = child.command();
            self.result.diagnostics.push(Diagnostic::new(
                DiagCode::W309,
                word.span(),
                format!("{command} with [{inner}] creates double substitution: {inner} expands $var and [cmd], then {command} re-parses the result as Tcl. This is a code-injection risk. Use [format] or [string map] for safe templating."),
                Severity::Error,
            ).with_subject(subject));
            break;
        }
    }
}
