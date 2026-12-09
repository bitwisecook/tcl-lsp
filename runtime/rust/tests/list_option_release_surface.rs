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

//! `lsort` and `lsearch` take the option table of the release the engine
//! runs (#2125): `-nocase` arrives in 8.5, so tclsh 8.4.20 rejects it and
//! enumerates its own options, and an abbreviation resolves among the
//! release's names only (8.4 reads `lsearch -no` as `-not`).

use tcl_dialect::TclVersion;
use tcl_runtime::interp::{Code, Interp};

fn run(version: TclVersion, src: &str) -> (Code, String) {
    let mut interp = Interp::new();
    interp.set_runtime_version(version);
    let code = interp.eval_str(src.as_bytes());
    (
        code,
        String::from_utf8_lossy(&interp.result_bytes()).into_owned(),
    )
}

const LSORT_8_4: &str = "-ascii, -command, -decreasing, -dictionary, -increasing, \
                         -index, -integer, -real, or -unique";
const LSEARCH_8_4: &str = "-all, -ascii, -decreasing, -dictionary, -exact, -glob, \
                           -increasing, -inline, -integer, -not, -real, -regexp, \
                           -sorted, or -start";

#[test]
fn tcl_8_4_rejects_nocase_with_its_own_option_list() {
    assert_eq!(
        run(TclVersion::V8_4, "lsort -nocase {b A}"),
        (
            Code::Error,
            format!("bad option \"-nocase\": must be {LSORT_8_4}")
        )
    );
    assert_eq!(
        run(TclVersion::V8_4, "lsearch -nocase {b A} a"),
        (
            Code::Error,
            format!("bad option \"-nocase\": must be {LSEARCH_8_4}")
        )
    );
    assert_eq!(
        run(TclVersion::V8_4, "lsearch -no {b a} a"),
        (Code::Ok, "0".to_owned())
    );
}

#[test]
fn later_releases_fold_case_and_extend_the_tables() {
    for version in [TclVersion::V8_5, TclVersion::V8_6, TclVersion::V9_0] {
        assert_eq!(
            run(version, "lsort -nocase {b A}"),
            (Code::Ok, "A b".to_owned()),
            "{version:?}"
        );
        assert_eq!(
            run(version, "lsearch -nocase {b A} a"),
            (Code::Ok, "1".to_owned()),
            "{version:?}"
        );
    }
    assert_eq!(
        run(TclVersion::V8_5, "lsearch -bisect {a b} a").0,
        Code::Error
    );
    assert_eq!(
        run(TclVersion::V8_6, "lsearch -bisect {a b} a"),
        (Code::Ok, "0".to_owned())
    );
    assert_eq!(
        run(TclVersion::V8_6, "lsearch -stride 2 {b 1 a 2} a").0,
        Code::Error
    );
    assert_eq!(
        run(TclVersion::V9_0, "lsearch -stride 2 {b 1 a 2} a"),
        (Code::Ok, "2".to_owned())
    );
}
