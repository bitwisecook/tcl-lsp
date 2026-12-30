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

//! `file` on directories and read-only files, with the steps `tclvm` runs.

#[path = "../../../rust/tcl-vm-cli/tests/shared/file_commands.rs"]
mod file_commands;

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

#[test]
fn directories_and_read_only_files_are_copied_renamed_deleted_and_dated() {
    for release in [
        TclVersion::V8_4,
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let start = std::env::current_dir().expect("a current directory");
        file_commands::check(release.version_string(), |directory, script| {
            std::env::set_current_dir(directory).expect("enters the directory");
            let mut interp = Interp::new();
            interp.set_runtime_version(release);
            let code = interp.eval_str(script.as_bytes());
            let result = String::from_utf8_lossy(&interp.result_bytes()).into_owned();
            // Windows deletes no directory that a process is in.
            std::env::set_current_dir(&start).expect("leaves the directory");
            assert_eq!(code, Code::Ok, "{result}");
            result
        });
    }
}
