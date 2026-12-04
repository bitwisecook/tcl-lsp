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

//! Existing W311 advice from original selected channel-configuration syntax.

use crate::analyser::diagnostic_registry::{
    OriginalDiagnosticInvocation, RegistrySourceDiagnosticKind,
};
use crate::analyser::state::Analyser;
use crate::analyser::types::{Diagnostic, Severity};
use tcl_core_types::DiagCode;

fn original_static_literal(
    original: &OriginalDiagnosticInvocation,
    argument: usize,
) -> Option<String> {
    let bytes =
        tcl_syntax::word_rules::original_static_word_source_bytes(original.word(argument)?)?;
    String::from_utf8(bytes).ok()
}

fn channel_diagnostic(original: &OriginalDiagnosticInvocation) -> Option<Diagnostic> {
    let layout = original.with_schema(
        tcl_binding::registry_invocation::source_schema_queries::channel_configuration,
    )??;
    let encoding = original_static_literal(original, layout.encoding)?;
    let translation = original_static_literal(original, layout.translation)?;
    if encoding != layout.binary_value || translation == layout.binary_value {
        return None;
    }
    let subject = original.subject(
        RegistrySourceDiagnosticKind::ChannelConfiguration,
        Some(layout.translation),
    )?;
    Some(
        Diagnostic::new(
            DiagCode::W311,
            original.word(layout.translation)?.span(),
            "Channel configured with -encoding binary and a non-binary \
                              -translation. Binary encoding implies no translation; the \
                              conflicting -translation may silently corrupt data or enable \
                              encoding-differential attacks."
                .to_owned(),
            Severity::Warning,
        )
        .with_subject(subject),
    )
}

impl Analyser {
    /// Selected source relationship advice supplies no channel configuration,
    /// runtime option value, completion or edit permission.
    pub(in crate::analyser) fn emit_w311_encoding_mismatch(
        &mut self,
        original: Option<&OriginalDiagnosticInvocation>,
    ) {
        if let Some(diagnostic) = original
            .filter(|original| original.matches_analysis(&self.result, &self.source))
            .and_then(channel_diagnostic)
        {
            self.result.diagnostics.push(diagnostic);
        }
    }
}
