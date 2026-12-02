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

//! Numeric parsing and formatting through `expr`, `format`, `string is`,
//! `incr`, `tcl_precision` and index arithmetic, each line of `cases.tcl`
//! run at the global level and compared with the code and result tclsh
//! 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 print for it. This is the
//! public observation of the VM's numeric object operations, whose former
//! unit tests (`interp::native_numeric_ops`) checked their private stages.

const CASES: &str = include_str!("../data/native_numeric_oracle/cases.tcl");

fn check(release: &str, captured: &str) {
    crate::install_surfaces();
    let mut vm = crate::fixture::interpreter(tcl_vm::test_support::profile(release));
    let mut lines = 0;
    for (index, (case, row)) in CASES.lines().zip(captured.lines()).enumerate() {
        let mut fields = tcl_test_support::fixture::tsv_fields_with_tail(row, 3);
        assert_eq!(fields.next(), Some(index.to_string().as_str()), "{release}");
        let code: i64 = fields.next().unwrap().parse().unwrap();
        let wanted = fields.next().unwrap();
        let result = vm
            .eval_source(&format!("uplevel #0 {{{case}}}"))
            .expect("the case compiles");
        assert_eq!(
            (result.code.as_int(), result.result.to_str().as_ref()),
            (code, wanted),
            "{release} line {index}: {case}"
        );
        lines += 1;
    }
    assert_eq!(lines, CASES.lines().count(), "{release}");
}

#[test]
fn numeric_results_match_tclsh_8_4() {
    crate::install_surfaces();
    check(
        "tcl8.4",
        include_str!("../data/native_numeric_oracle/tclsh-8.4.20.tsv"),
    );
}

#[test]
fn numeric_results_match_tclsh_8_5() {
    crate::install_surfaces();
    check(
        "tcl8.5",
        include_str!("../data/native_numeric_oracle/tclsh-8.5.19.tsv"),
    );
}

#[test]
fn numeric_results_match_tclsh_8_6() {
    crate::install_surfaces();
    check(
        "tcl8.6",
        include_str!("../data/native_numeric_oracle/tclsh-8.6.18.tsv"),
    );
}

#[test]
fn numeric_results_match_tclsh_9_0() {
    crate::install_surfaces();
    check(
        "tcl9.0",
        include_str!("../data/native_numeric_oracle/tclsh-9.0.4.tsv"),
    );
}

#[test]
fn numeric_results_match_tclsh_9_1() {
    crate::install_surfaces();
    check(
        "tcl9.1",
        include_str!("../data/native_numeric_oracle/tclsh-9.1.0.tsv"),
    );
}
