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

//! Canonical document URI projection for external pack watchers.

use std::path::Path;

use tcl_lsp_documents::path_admission::canonical_file_uri;
use tcl_lsp_workspace::pack_registrations::relative_pack_file_watcher;
use tower_lsp_server::ls_types::FileSystemWatcher;
#[cfg(test)]
use tower_lsp_server::ls_types::{GlobPattern, OneOf, RelativePattern, Uri};

pub(super) fn external_pack_file_watcher(base: &Path, pattern: &str) -> Option<FileSystemWatcher> {
    Some(relative_pack_file_watcher(
        canonical_file_uri(base)?,
        pattern,
    ))
}

#[cfg(test)]
#[test]
fn windows_pack_uri_spelling_matches_did_open_document_key() {
    use crate::uri_norm::{canonical_uri_string, normalise_uris_in_params};
    use tcl_source_store::file_uri::vscode_document_spelling;
    let pattern = "**/*.tclspec";

    for (base, editor_uri) in [
        (
            r"C:\workspace\private pack",
            "file:///c%3A/workspace/private%20pack",
        ),
        (
            r"\\?\C:\workspace\private pack",
            "file:///C%3a/workspace/private%20pack",
        ),
        (
            r"\\?\UNC\server\share\private pack",
            "file://server/share/private%20pack",
        ),
    ] {
        let projected = vscode_document_spelling(base, true).unwrap();
        let pack_uri = canonical_uri_string(&projected).parse().unwrap();
        let watcher = relative_pack_file_watcher(pack_uri, pattern);
        let mut opened = serde_json::json!({ "textDocument": { "uri": editor_uri } });
        normalise_uris_in_params(&mut opened);
        let document_uri: Uri = opened["textDocument"]["uri"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            watcher.glob_pattern,
            GlobPattern::Relative(RelativePattern {
                base_uri: OneOf::Right(document_uri),
                pattern: pattern.to_owned(),
            }),
            "{base}",
        );
    }
}

#[cfg(all(test, windows))]
#[test]
fn pack_watch_and_open_document_use_the_same_windows_uri() {
    let base = Path::new(r"C:\workspace\private pack");
    let watcher = external_pack_file_watcher(base, "**/*.tclspec").unwrap();
    let GlobPattern::Relative(RelativePattern {
        base_uri: OneOf::Right(uri),
        ..
    }) = watcher.glob_pattern
    else {
        panic!("expected a rooted relative watch pattern");
    };
    let mut opened = serde_json::json!({ "uri": "file:///c%3A/workspace/private%20pack" });
    crate::uri_norm::normalise_uris_in_params(&mut opened);
    assert_eq!(uri.as_str(), opened["uri"].as_str().unwrap());
}
