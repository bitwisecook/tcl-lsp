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

//! Readonly source-registry captures.
//!
//! The analyser selects the realm a fresh source would be bound in, without
//! walking it, and hands binding the realm and the sealed input. Binding never
//! runs the analyser itself.

use tcl_registry::facts::FactView;

use super::Analyser;
use tcl_binding::registry_invocation::source_structure::{
    OriginalPackageIndexSourceSurvey, OriginalSourceRegistryContext,
};

/// Capture an independently selected fresh source context. This never
/// analyses a detached body as a fresh source or invokes diagnostics.
#[must_use]
pub fn capture(
    source: &str,
    input: tcl_model::input::ResolvedAnalysisInput,
) -> OriginalSourceRegistryContext {
    let (realm, input) = Analyser::readonly_source_registry_realm(source, input);
    OriginalSourceRegistryContext::from_readonly_realm(source, input, realm)
}

/// Capture the ordinary standalone structural consumer's exact pre-walk
/// input, settings and immutable realm, without producing an `AnalysisResult`.
#[must_use]
pub fn capture_standalone_structure(
    source: &str,
    input: tcl_model::input::ResolvedAnalysisInput,
) -> OriginalSourceRegistryContext {
    let (realm, input) = Analyser::readonly_standalone_structure_realm(source, input);
    let declares_directives = document_declares_directives(source, &input);
    OriginalSourceRegistryContext::standalone_structure_from_readonly_realm(
        source,
        input,
        realm,
        declares_directives,
    )
}

/// Capture an explicit fixed package-index survey, preserving the actual
/// whole grammar and supplied Registry generation. A detached body is not a
/// fresh root.
#[must_use]
pub fn capture_package_index_survey(
    source: &str,
    registry: FactView<'_>,
    config: tcl_lexer::LexerConfig,
) -> OriginalPackageIndexSourceSurvey {
    let input = OriginalPackageIndexSourceSurvey::survey_input(registry, config);
    let (realm, input) = Analyser::readonly_package_index_survey_realm(source, input);
    OriginalPackageIndexSourceSurvey::from_source(
        OriginalSourceRegistryContext::package_index_survey_from_readonly_realm(
            source, input, realm,
        ),
    )
}

/// Whether `source` holds stub declarations or `supports`/`provides`
/// directives under `input`'s analyser dialect.
fn document_declares_directives(
    source: &str,
    input: &tcl_model::input::ResolvedAnalysisInput,
) -> bool {
    let (commands, expressions) =
        tcl_binding::stubs::document_stub_declarations(source, None, input.analyser_profile().name);
    !commands.is_empty()
        || !expressions.is_empty()
        || !super::utils::parse_supports_directives(source).is_empty()
        || !super::utils::parse_provides_directives(source).is_empty()
}
