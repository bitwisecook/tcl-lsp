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

//! Retirement of a renamed URI's per-URI state.

use super::*;

/// One `workspace/didRenameFiles` notification for `pairs`.
fn rename_params(pairs: &[(&Uri, &Uri)]) -> RenameFilesParams {
    RenameFilesParams {
        files: pairs
            .iter()
            .map(|(old, new)| tower_lsp_server::ls_types::FileRename {
                old_uri: old.to_string(),
                new_uri: new.to_string(),
            })
            .collect(),
    }
}

/// `retire_renamed_uri` is the *sole* cleanup for a renamed-away path, so
/// it must drop the `rehomed_source_seeds` record along with every other
/// per-URI map — which every other retirement path (`did_close`, the
/// watched-file DELETED branch, the folder drop, the batch reindex, the
/// workspace scan) does.
///
/// The rename arrives on its own here, with **no** `didChangeWatchedFiles`
/// alongside it: a racing watch event masks the leak, so a test that sends
/// both proves nothing about this path.
#[tokio::test]
async fn did_rename_forgets_every_per_uri_cache_1298() {
    let backend = test_backend();
    let old = Uri::from_str("file:///forget-all/old.tcl").unwrap();
    let new = Uri::from_str("file:///forget-all/new.tcl").unwrap();
    let bystander = Uri::from_str("file:///forget-all/other.tcl").unwrap();
    seed_per_uri_caches(&backend, &old).await;
    seed_per_uri_caches(&backend, &bystander).await;

    backend
        .did_rename_files(rename_params(&[(&old, &new)]))
        .await;

    assert_eq!(
        per_uri_cache_hits(&backend, &old).await,
        [false; 5],
        "every per-URI cache keyed on the dead path must be forgotten",
    );
    assert_eq!(
        per_uri_cache_hits(&backend, &bystander).await,
        [true; 5],
        "no other document's state may be touched",
    );
}
