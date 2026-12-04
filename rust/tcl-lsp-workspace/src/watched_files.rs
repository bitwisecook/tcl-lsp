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

//! Classification of watched-file events.

use std::collections::HashMap;

use ls_types::{FileChangeType, FileEvent, Uri};
use tcl_lsp_session::document_path::DocumentPath as _;
use tcl_registry::dialects::is_tcl_source;

/// `true` when `uri` names a `.tclspec` `SpecTcl` pack.
fn is_spec_pack_file(uri: &Uri) -> bool {
    uri.document_path()
        .is_some_and(|path| tcl_spectcl::discovery::is_pack_file(&path))
}

/// `true` when `uri` names a package manifest or lockfile: the files a pack's
/// dependency tier is read from at discovery, so a change to one changes what
/// the packs beside a manifest may declare without any pack file moving.
fn is_package_metadata_file(uri: &Uri) -> bool {
    uri.document_path()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .is_some_and(|name| {
            name.eq_ignore_ascii_case(tcl_spectcl::discovery::PACKAGE_MANIFEST)
                || name.eq_ignore_ascii_case(tcl_spectcl::discovery::PACKAGE_LOCKFILE)
        })
}

/// Whether `uri` names a tcl-lsp config file (`.tcl-lsp.ini` project config or
/// the user `config.ini`) — a watched-file change to one triggers a config
/// re-apply.
fn is_config_file(uri: &Uri) -> bool {
    let s = uri.as_str();
    s.ends_with("/.tcl-lsp.ini")
        || s.ends_with("\\.tcl-lsp.ini")
        || s.ends_with("/tcl-lsp/config.ini")
        || s.ends_with("\\tcl-lsp\\config.ini")
}

/// Whether `uri` is a workspace sidecar declaration bundle. It is purposely
/// kept outside [`is_tcl_source`]: a `.tcl.stubs` file controls analysis but is
/// never itself indexed or diagnosed as Tcl source.
fn is_sidecar_stubs_file(uri: &Uri) -> bool {
    uri.document_path()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .is_some_and(|name| {
            let name = name.to_ascii_lowercase();
            name.ends_with(".tcl.stubs") && name.len() > ".tcl.stubs".len()
        })
}

/// Split watched events into config / sidecar flags and the final event for
/// each Tcl source.  A batch may contain a path more than once, so the last
/// event wins.
#[must_use]
pub fn partition_watched_file_changes(changes: Vec<FileEvent>) -> WatchedFileChanges {
    let mut partition = WatchedFileChanges::default();
    for change in changes {
        // A manifest also goes on as the Tcl source it is; the lockfile is
        // no source at all. Either moving can change a pack's tier.
        if is_package_metadata_file(&change.uri) {
            partition.spec_pack_changed = true;
        }
        if is_config_file(&change.uri) {
            partition.config_changed = true;
        } else if is_sidecar_stubs_file(&change.uri) {
            partition.sidecar_changed = true;
        } else if is_spec_pack_file(&change.uri) {
            // A `.tclspec` is an analysis *input*, never an indexed document:
            // it declares commands, it does not contain any. Routing it here
            // rather than into `last_kind` is what keeps the workspace index
            // from trying to analyse a spec pack as Tcl source.
            partition.spec_pack_changed = true;
        } else if change
            .uri
            .document_path()
            .is_none_or(|path| is_tcl_source(&path))
        {
            partition.last_kind.insert(change.uri, change.typ);
        }
    }
    partition
}

/// One `workspace/didChangeWatchedFiles` batch, split by what each path *is*.
///
/// Deduplicated to one event per URI (`last_kind`) so the disk-backed work runs
/// once per file per batch: without it a 500-file branch switch runs 500
/// sequential full analyses.
#[derive(Debug, Default)]
pub struct WatchedFileChanges {
    /// A layered-settings file moved.
    pub config_changed: bool,
    /// A `.tcl.stubs` sidecar moved.
    pub sidecar_changed: bool,
    /// A `.tclspec` `SpecTcl` pack moved, or a `tclpkg.tcl` / `tclpkg.lock`
    /// did, which is where the tier of the package shipping a pack is read from.
    pub spec_pack_changed: bool,
    /// The Tcl source files, one entry per URI, with its last event kind.
    pub last_kind: HashMap<Uri, FileChangeType>,
}
