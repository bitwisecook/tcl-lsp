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

use std::path::{Path, PathBuf};

use tcl_registry::dialects::{is_skipped_scan_dir, is_tcl_source};
use tcl_source_store::SourceStore;

/// Iteratively walk `root`, appending the paths of Tcl source
/// files to `out` until `out` reaches `cap` entries.  Skips the
/// directories [`is_skipped_scan_dir`] rejects. Unreadable directories are
/// omitted from the collected paths and make the returned completeness false,
/// so absence-sensitive consumers cannot treat a partial walk as exhaustive.
/// Iterative (explicit stack) to avoid unbounded recursion on deep trees.
pub fn collect_tcl_files(
    store: &dyn SourceStore,
    root: &Path,
    cap: usize,
    out: &mut Vec<PathBuf>,
) -> bool {
    let mut complete = true;
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if out.len() >= cap {
            return false;
        }
        let Ok(entries) = store.read_dir(&dir) else {
            complete = false;
            continue;
        };
        for entry in entries {
            if entry.is_dir {
                if !is_skipped_scan_dir(&entry.path) {
                    stack.push(entry.path);
                }
            } else if entry.is_file && is_tcl_source(&entry.path) {
                if out.len() >= cap {
                    return false;
                }
                out.push(entry.path);
            }
        }
    }
    complete
}
