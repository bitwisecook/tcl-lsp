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

use tcl_diagnostics::analyser::Analyser;
use tcl_dialect::DialectProfile;
use tcl_ide_nav::document_links::{DocumentLink, LinkContext, document_links_from_analysis};
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::ingress::context_for_profile;

/// Compute document links for a document.
///
/// `workspace_root`, when `Some`, is the directory used to
/// resolve relative paths.  Typically the document's enclosing
/// directory.  When `None`, only absolute paths produce links.
///
/// `~/...` paths expand against `$HOME`.
pub(super) fn document_links(
    source: &str,
    dialect: &'static DialectProfile,
    workspace_root: Option<&str>,
) -> Vec<DocumentLink> {
    let home = std::env::var("HOME").ok();
    document_links_with_home(source, dialect, workspace_root, home.as_deref())
}

/// Supply a home directory explicitly for deterministic path resolution.
pub(super) fn document_links_with_home(
    source: &str,
    dialect: &'static DialectProfile,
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

pub(super) fn document_links_in_context(
    source: &str,
    dialect: &'static DialectProfile,
    ctx: &LinkContext<'_>,
) -> Vec<DocumentLink> {
    let input = ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context_for_profile(dialect),
        LexerConfig::for_file_grammar(dialect.grammar),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, dialect.name);
    document_links_from_analysis(source, &analysis, ctx)
}
