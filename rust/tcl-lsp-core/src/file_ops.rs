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

//! File-reference input and compatibility ingress for the workspace index.

use std::path::PathBuf;

use tcl_compiler::analyser::AnalysisResult;
use tcl_ide_edit::file_ops::{self, FileReferenceIndex, IndexedFileReference};
pub use tcl_ide_edit::file_ops::{FileRenameSourceAction, RenameEdit};

use crate::workspace_index::WorkspaceIndex;

impl FileReferenceIndex for WorkspaceIndex {
    fn file_references(&self) -> impl Iterator<Item = IndexedFileReference<'_>> {
        self.sources().filter_map(|source| {
            let (revision, original) = self.source_file_reference(source)?;
            Some(IndexedFileReference {
                uri: &source.uri,
                revision,
                original,
            })
        })
    }

    fn file_reference_is_current(
        &self,
        reference: IndexedFileReference<'_>,
        analysis: &AnalysisResult,
    ) -> bool {
        self.source_file_reference_is_current(
            reference.uri,
            reference.revision,
            reference.original,
            analysis,
        )
    }
}

/// Apply the explicit file rename to current FILE operands from the index.
#[must_use]
pub fn compute_rename_edits(
    action: &FileRenameSourceAction<'_>,
    index: &WorkspaceIndex,
    document_path: &dyn Fn(&str) -> Option<PathBuf>,
) -> Vec<RenameEdit> {
    file_ops::compute_rename_edits(action, index, document_path)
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
