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

//! The scratch workspace the pack-driven tests run in.

use std::path::PathBuf;

/// A scratch workspace named `name` whose `.tcl-lsp/` directory holds
/// `pack`, the one pack the CLI then discovers from its working directory,
/// or nothing.
pub fn scratch_workspace(name: &str, pack: Option<&str>) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("value-transfers-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(".tcl-lsp")).expect("a scratch workspace");
    if let Some(pack) = pack {
        std::fs::write(root.join(".tcl-lsp").join("tenant.tclspec"), pack).expect("the pack");
    }
    root
}
