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

//! Existing credential advice from selected metadata or separate lexical policy.

use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_binding::command_binding::SourceOriginLexical;
use tcl_core_types::DiagCode;
use tcl_registry::AuthoredSourceCredentialPosition;

fn selected_credential(original: &OriginalDiagnosticInvocation) -> Option<Diagnostic> {
    let arguments = original.with_schema(
        tcl_binding::registry_invocation::source_schema_queries::credential_arguments,
    )?;
    for argument in arguments {
        let Some(word) = original.word(argument.argument) else {
            continue;
        };
        // Only an original static spelling is hardcoded here. A separate CU
        // value premise cannot turn a dynamic word into a literal in this file.
        let Some(value) = tcl_syntax::word_rules::original_static_word_source_bytes(word) else {
            continue;
        };
        if std::str::from_utf8(&value).is_err() {
            continue;
        }
        let message = match argument.position {
            AuthoredSourceCredentialPosition::Option(option) => format!(
                "Hardcoded credential in {option} argument. Store secrets in \
environment variables or a vault, not in source code."
            ),
            AuthoredSourceCredentialPosition::Header(header) => {
                let Some(name) = original.literal(header) else {
                    continue;
                };
                format!(
                    "Hardcoded credential in {} header value. \
Store secrets in environment variables or a vault, not in source code.",
                    name.to_ascii_lowercase()
                )
            }
        };
        let subject = original.subject(
            RegistrySourceDiagnosticKind::CredentialLiteral,
            Some(argument.argument),
        )?;
        return Some(
            Diagnostic::new(DiagCode::W310, word.span(), message, Severity::Warning)
                .with_subject(subject),
        );
    }
    None
}

/// Command-independent written option spellings are lexical advice. They do
/// not select a command descriptor, alias target or captured operand geometry.
fn lexical_credential(words: &[tcl_lexer::NativeWord]) -> Option<Diagnostic> {
    for pair in words.windows(2) {
        let [option, value] = pair else { continue };
        if option.group().expand || value.group().expand {
            continue;
        }
        let Some(spelling) = tcl_syntax::word_rules::original_static_word_source_bytes(option)
        else {
            continue;
        };
        let Ok(spelling) = std::str::from_utf8(&spelling) else {
            continue;
        };
        if !tcl_registry::spec::DEFAULT_CREDENTIAL_OPTION_NAMES
            .iter()
            .any(|name| spelling.eq_ignore_ascii_case(name))
            || tcl_syntax::word_rules::original_static_word_source_bytes(value).is_none()
        {
            continue;
        }
        return Some(Diagnostic::new(
            DiagCode::W310,
            value.span(),
            format!(
                "Hardcoded credential in {spelling} argument. Store secrets in \
environment variables or a vault, not in source code."
            ),
            Severity::Warning,
        ));
    }
    None
}

impl Analyser {
    /// W310 uses selected credential metadata without borrowing a nominal
    /// command table. Default written flags retain their independent policy.
    pub(in crate::analyser) fn emit_w310_hardcoded_credentials(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
        args: &[String],
        arg_tokens: &[tcl_lexer::Token],
        written_offset: Option<u32>,
    ) {
        let selected = original
            .filter(|original| original.matches_analysis(&self.result, &self.source))
            .and_then(selected_credential);
        let lexical = || {
            let offset = written_offset?;
            // A literal default option has a matching spelling or an escape
            // that can decode to one. Only the original words decide the result.
            if !args.iter().any(|arg| {
                arg.contains('\\')
                    || tcl_registry::spec::DEFAULT_CREDENTIAL_OPTION_NAMES
                        .iter()
                        .any(|name| arg.eq_ignore_ascii_case(name))
            }) {
                return None;
            }
            let tokens = self.retained_invocation_tokens(offset, arg_tokens)?;
            let origin = self.head_identities.source_bindings_ref().source_origin()?;
            let command = origin.original_lexical_command(
                tokens.words(),
                offset,
                self.file_lexer_config(),
            )?;
            lexical_credential(command.native_words().get(1..)?)
        };
        if let Some(diagnostic) = selected.or_else(lexical) {
            self.result.diagnostics.push(diagnostic);
        }
    }
}
