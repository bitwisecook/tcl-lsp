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

//! Spec-pack reloads, overlay epochs and what a document reads from the packs.

use super::*;

/// A pack's dependency tier is read from the manifest and lockfile beside
/// it, so either moving reloads the packs although no `.tclspec` did. The
/// lockfile is no Tcl source and has a watcher of its own
/// ([`PACKAGE_LOCKFILE_GLOB`]); the manifest is reported by the source
/// watcher and stays an indexed Tcl source as well.
#[test]
fn a_manifest_or_lockfile_change_reloads_the_packs() {
    let changed = |uri: &Uri| {
        partition_watched_file_changes(vec![FileEvent {
            uri: uri.clone(),
            typ: FileChangeType::CHANGED,
        }])
    };
    let lockfile: Uri = "file:///w/tclpkg.lock".parse().unwrap();
    let manifest: Uri = "file:///w/lib/json-1.0.0/tclpkg.tcl".parse().unwrap();
    assert!(is_package_metadata_file(&lockfile));
    assert!(is_package_metadata_file(&manifest));

    let partition = changed(&lockfile);
    assert!(partition.spec_pack_changed);
    assert!(
        partition.last_kind.is_empty(),
        "a lockfile is no Tcl source"
    );
    let partition = changed(&manifest);
    assert!(partition.spec_pack_changed);
    assert!(partition.last_kind.contains_key(&manifest));

    // Negative: other lockfiles and other Tcl files move no pack.
    for other in ["file:///w/other.lock", "file:///w/lib/x.tcl"] {
        let other: Uri = other.parse().unwrap();
        assert!(!is_package_metadata_file(&other), "{other:?}");
        assert!(!changed(&other).spec_pack_changed, "{other:?}");
    }
    assert_eq!(PACKAGE_LOCKFILE_GLOB, "**/tclpkg.lock");
}
