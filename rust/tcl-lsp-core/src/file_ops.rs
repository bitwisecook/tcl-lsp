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

//! Intentional project source-reference rewrites for host file renames.

use std::path::{Path, PathBuf};

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::auto_path_eval::OriginalSourcePathExpression;
use tcl_lexer::Span;

use crate::source_graph::{ProjectSourceAssociation, project_source_association};
use crate::workspace_index::WorkspaceIndex;

/// Actual host paths and the declared project association policy for a user
/// file rename. This authorizes an intentional source rewrite; it establishes
/// neither Tcl's runtime working directory nor an observed file load.
#[derive(Debug)]
pub struct FileRenameSourceAction<'a> {
    old_path: &'a Path,
    new_path: &'a Path,
    workspace_roots: &'a [PathBuf],
}

impl<'a> FileRenameSourceAction<'a> {
    /// Retain rooted Unicode host paths for the explicit project rename policy.
    #[must_use]
    pub fn new(
        old_path: &'a Path,
        new_path: &'a Path,
        workspace_roots: &'a [PathBuf],
    ) -> Option<Self> {
        let admissible = |path: &Path| {
            path.is_absolute() && path.to_str().is_some_and(|text| !text.contains('\0'))
        };
        (admissible(old_path)
            && admissible(new_path)
            && workspace_roots.iter().all(|root| admissible(root)))
        .then_some(Self {
            old_path,
            new_path,
            workspace_roots,
        })
    }
}

/// A proposed edit retaining its original source/index generation. The host
/// must join it to current analysis and document versions before publication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenameEdit {
    /// Indexed document URI retained as its report key.
    pub uri: String,
    /// Exact original source range selected by the source-word owner.
    pub span: Span,
    /// Replacement source prepared under the retained lexer configuration.
    pub new_text: String,
    revision: u64,
    original: OriginalSourcePathExpression,
    literal: String,
    document_path: PathBuf,
    old_path: PathBuf,
    new_path: PathBuf,
    workspace_roots: Vec<PathBuf>,
    association: ProjectSourceAssociation,
}

impl RenameEdit {
    /// Recheck the retained source, index generation and project path association.
    #[must_use]
    pub fn matches_current(
        &self,
        index: &WorkspaceIndex,
        analysis: &AnalysisResult,
        document_path: &Path,
    ) -> bool {
        self.document_path == document_path
            && self.original.file_reference_value().is_some_and(|literal| {
                project_source_association(
                    document_path,
                    &self.workspace_roots,
                    literal,
                    &self.old_path,
                )
                .is_some_and(|association| {
                    association == self.association
                        && association.renamed_literal(&self.new_path).as_deref()
                            == Some(self.literal.as_str())
                })
            })
            && index.source_file_reference_is_current(
                &self.uri,
                self.revision,
                &self.original,
                analysis,
            )
            && self
                .original
                .file_rename_proposal(&self.literal)
                .is_some_and(|proposal| {
                    proposal.span() == self.span && proposal.replacement() == self.new_text
                })
    }
}

/// Apply the explicit script-directory/workspace-root project policy to
/// genuine current FILE-reference source inputs. A unique project association
/// and exact configured literal replacement are required; report path strings,
/// conditional source expressions and guessed ranges are never edit inputs.
#[must_use]
pub fn compute_rename_edits(
    action: &FileRenameSourceAction<'_>,
    index: &WorkspaceIndex,
    document_path: &dyn Fn(&str) -> Option<PathBuf>,
) -> Vec<RenameEdit> {
    let mut edits = Vec::new();
    for source in index.sources() {
        let Some((revision, original)) = index.source_file_reference(source) else {
            continue;
        };
        let Some(path) = document_path(&source.uri) else {
            continue;
        };
        let Some(literal) = original.file_reference_value() else {
            continue;
        };
        let Some(association) =
            project_source_association(&path, action.workspace_roots, literal, action.old_path)
        else {
            continue;
        };
        let Some(literal) = association.renamed_literal(action.new_path) else {
            continue;
        };
        let Some(proposal) = original.file_rename_proposal(&literal) else {
            continue;
        };
        edits.push(RenameEdit {
            uri: source.uri.clone(),
            span: proposal.span(),
            new_text: proposal.replacement().to_owned(),
            revision,
            original: original.clone(),
            literal,
            document_path: path,
            old_path: action.old_path.to_path_buf(),
            new_path: action.new_path.to_path_buf(),
            workspace_roots: action.workspace_roots.to_vec(),
            association,
        });
    }
    edits
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    // Preserve the original URI-facing test ingress through the real protocol
    // provider; production receives paths checked by the server URI owner.
    fn uri_to_path(uri: &str) -> Option<String> {
        let uri: tower_lsp_server::ls_types::Uri = uri.parse().ok()?;
        (uri.scheme().as_str() == "file" && uri.query().is_none() && uri.fragment().is_none())
            .then_some(())?;
        let authority = uri
            .authority()
            .map_or_default(|authority| authority.as_str());
        if !(authority.is_empty() || cfg!(unix) && authority.eq_ignore_ascii_case("localhost")) {
            return None;
        }
        let decoded = uri.path().decode().to_string().ok()?;
        (!decoded.contains('\0')).then_some(())?;
        uri.to_file_path()?.to_str().map(str::to_owned)
    }

    fn normpath(path: &str) -> String {
        crate::source_graph::resolve_under(Path::new(""), path)
            .to_str()
            .unwrap()
            .to_owned()
    }

    fn posix_dirname(path: &str) -> &str {
        Path::new(path)
            .parent()
            .and_then(Path::to_str)
            .unwrap_or("")
    }

    fn relpath(target: &str, base: &str) -> String {
        crate::source_graph::relative_source_path(Path::new(target), Path::new(base))
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    }

    #[test]
    fn path_helpers() {
        assert_eq!(normpath("/a/b/../c"), "/a/c");
        assert_eq!(posix_dirname("/a/b/c.tcl"), "/a/b");
        assert_eq!(relpath("/proj/lib/new.tcl", "/proj"), "lib/new.tcl");
        assert_eq!(relpath("/proj/new.tcl", "/proj/sub"), "../new.tcl");
        assert_eq!(uri_to_path("file:///a/b.tcl").as_deref(), Some("/a/b.tcl"));
        assert_eq!(uri_to_path("untitled:foo"), None);
    }
}
