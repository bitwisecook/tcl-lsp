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

//! `cmd_file::tests`, through the VM's public API.

#[allow(unused_imports)]
use crate::prelude::*;
#[allow(unused_imports)]
use crate::unit_prelude::*;

use tcl_dialect::TclVersion;
use tcl_runtime_api::Code;

use tcl_vm::Value;

/// `file` on names the releases read apart, as tclsh 8.4.20, 8.5.19,
/// 8.6.18 and 9.0.4 (9.1.0 as 9.0.4) answer: a leading `//` (#2420), a
/// `~` (#2421), the zipfs volume and 8.5's as-given `join`. An error
/// reads `ERR: message`.
const RELEASE_PATHS: &[(&str, [&str; 4])] = &[
    ("split //a", ["/ a", "/ a", "/ a", "//a"]),
    ("dirname //a", ["/", "/", "/", "//a"]),
    ("tail //a", ["a", "a", "a", ""]),
    ("join //h b", ["/h/b", "/h/b", "/h/b", "//h/b"]),
    ("join a //b", ["/b", "//b", "/b", "//b"]),
    ("split a/~b", ["a ./~b", "a ./~b", "a ./~b", "a ~b"]),
    ("join a ~b", ["~b", "~b", "~b", "a/~b"]),
    ("tail a/~b", ["./~b", "./~b", "./~b", "~b"]),
    ("dirname ~b/c", ["~b", "~b", "~b", "~b"]),
    (
        "pathtype ~b",
        ["absolute", "absolute", "absolute", "relative"],
    ),
    ("join /./~b", ["/~b", "/./~b", "/./~b", "/./~b"]),
    (
        "split //zipfs:/x/y",
        [
            "/ zipfs: x y",
            "/ zipfs: x y",
            "/ zipfs: x y",
            "//zipfs:/ x y",
        ],
    ),
    (
        "pathtype //zipfsxy",
        ["absolute", "absolute", "absolute", "volumerelative"],
    ),
    (
        "nativename //zipfsxy",
        ["/zipfsxy", "//zipfsxy", "/zipfsxy", "//zipfs:y"],
    ),
    (
        "normalize /./no_such_dir_x",
        [
            "/no_such_dir_x",
            "//no_such_dir_x",
            "//no_such_dir_x",
            "//no_such_dir_x",
        ],
    ),
    (
        "normalize //no_such_dir_x/b/..",
        [
            "/no_such_dir_x",
            "//no_such_dir_x",
            "/no_such_dir_x",
            "//no_such_dir_x",
        ],
    ),
    (
        "dirname ~no_such_user_x",
        [
            "ERR: user \"no_such_user_x\" doesn't exist",
            "ERR: user \"no_such_user_x\" doesn't exist",
            "ERR: user \"no_such_user_x\" doesn't exist",
            ".",
        ],
    ),
];

#[test]
fn path_names_read_as_the_emulated_release_reads_them() {
    crate::install_surfaces();
    for (column, release) in TclVersion::ALL.into_iter().enumerate() {
        let column = column.min(3);
        let mut vm = tcl_vm::test_support::native_vm();
        vm.set_runtime_version(release);
        for &(call, answers) in RELEASE_PATHS {
            let words: Vec<Value> = call.split(' ').map(Value::string).collect();
            let done = crate::fixture::call(&mut vm, "file", &words);
            let got = match done.code {
                Code::Ok => done.result.to_str().to_string(),
                _ => format!("ERR: {}", done.result.to_str()),
            };
            assert_eq!(got, answers[column], "{release:?} file {call}");
        }
    }
}
