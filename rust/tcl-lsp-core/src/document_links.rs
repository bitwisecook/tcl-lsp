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

//! Standalone document-link requests with an explicit analysis owner.

pub use tcl_ide_nav::document_links::{DocumentLink, LinkContext, document_links_from_analysis};

/// Compute document links for a document.
///
/// `workspace_root`, when `Some`, is the directory used to
/// resolve relative paths.  Typically the document's enclosing
/// directory.  When `None`, only absolute paths produce links.
///
/// `~/...` paths expand against `$HOME`; the helper reads
/// the env var at call-time so server tests can stub it (see
/// `document_links_with_home`).
#[must_use]
pub fn document_links(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    workspace_root: Option<&str>,
) -> Vec<DocumentLink> {
    let home = std::env::var("HOME").ok();
    document_links_with_home(source, dialect, workspace_root, home.as_deref())
}

/// Same as [`document_links`] but lets callers pass an
/// explicit `home` directory string (for testability under
/// `#![forbid(unsafe_code)]`, where we can't mutate
/// `std::env`).  Production callers should use the
/// zero-argument [`document_links`].
#[must_use]
pub fn document_links_with_home(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    workspace_root: Option<&str>,
    home: Option<&str>,
) -> Vec<DocumentLink> {
    document_links_in_context(
        source,
        dialect,
        &LinkContext {
            imported_constants: None,
            workspace_root,
            home,
            script_path: None,
        },
    )
}

/// Fresh-source compatibility entry point. Retain the supplied profile and
/// its actual Registry context before delegating to the analysis-based owner.
#[must_use]
pub fn document_links_in_context(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    ctx: &LinkContext<'_>,
) -> Vec<DocumentLink> {
    let mut analyser = tcl_compiler::analyser::Analyser::new();
    let generation = tcl_registry::model::ingress::context_for_profile(dialect);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        dialect,
        dialect,
        generation,
        tcl_lexer::LexerConfig::for_file_grammar(dialect.grammar),
    );
    analyser = analyser.with_resolved_input(input);
    let analysis = analyser.analyse(source, dialect.name);
    document_links_from_analysis(source, &analysis, ctx)
}
