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

//! The package resolver and the `auto_path` documents contribute.

use tcl_lsp_session::workspace_state::PackageResolver;
use tcl_lsp_workspace::package_database::effective_auto_path;

use super::*;

#[test]
fn effective_auto_path_layers_editor_project_and_discovery() {
    // TCLLIBPATH → editor libraryPaths → global → project .tcl-lsp.ini →
    // discovered, deduped and in priority order.
    let ws = TmpWs::new("ap");
    ws.write(".tcl-lsp.ini", "[project]\nlibraryPaths = /proj/lib\n");
    let editor = vec!["/editor/lib".to_owned()];
    let discovered = vec![core_tcl_install::TclInstallation {
        version: "8.6".to_owned(),
        tcl_library: PathBuf::from("/sys/lib/tcl8.6"),
        auto_path: vec![PathBuf::from("/sys/lib"), PathBuf::from("/sys/lib/tcl8.6")],
    }];
    let ap = effective_auto_path(
        &vfs::NativeStore,
        std::slice::from_ref(&ws.0),
        &editor,
        &discovered,
        vec![PathBuf::from("/env/lib"), PathBuf::from("/sys/lib")],
    );
    assert_eq!(ap[0], PathBuf::from("/env/lib"));
    assert_eq!(ap[1], PathBuf::from("/sys/lib"));
    assert_eq!(
        ap.iter()
            .filter(|path| *path == Path::new("/sys/lib"))
            .count(),
        1
    );
    assert!(ap.contains(&PathBuf::from("/editor/lib")));
    assert!(ap.contains(&PathBuf::from("/proj/lib")));
    assert!(ap.contains(&PathBuf::from("/sys/lib")));
    let pos = |p: &str| ap.iter().position(|x| x == &PathBuf::from(p)).unwrap();
    assert!(pos("/editor/lib") < pos("/proj/lib"));
    assert!(pos("/proj/lib") < pos("/sys/lib/tcl8.6"));
}

/// A `PackageResolver` mutation must move its revision, and an unmutated
/// resolver must keep it — the signal the recovery memo keys on for the
/// package half of the widened set.
#[test]
fn package_resolver_revision_tracks_mutations() {
    let mut resolver = PackageResolver::new();
    let start = resolver.revision();
    assert_eq!(
        start,
        resolver.revision(),
        "a read must not move the revision"
    );
    resolver.add_tcl_index(Vec::new());
    assert_ne!(
        start,
        resolver.revision(),
        "recording an index must move the revision",
    );
    assert_ne!(
        PackageResolver::new().revision(),
        PackageResolver::new().revision(),
        "two distinct resolvers must never share a revision",
    );
}
