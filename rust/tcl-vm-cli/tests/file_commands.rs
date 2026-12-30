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

//! `file` on directories and read-only files, through `tclvm`.

#[path = "shared/file_commands.rs"]
mod file_commands;

use std::process::Command;

#[test]
fn directories_and_read_only_files_are_copied_renamed_deleted_and_dated() {
    for release in ["8.4", "8.5", "8.6", "9.0", "9.1"] {
        file_commands::check(release, |directory, script| {
            let output = Command::new(env!("CARGO_BIN_EXE_tclvm"))
                .args(["--tcl-version", release, "-c"])
                .arg(format!("puts -nonewline [eval {{{script}}}]"))
                .current_dir(directory)
                .output()
                .expect("run tclvm");
            assert!(output.status.success(), "{release}: {output:?}");
            // Windows' standard output ends its lines with a carriage return.
            String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")
        });
    }
}
