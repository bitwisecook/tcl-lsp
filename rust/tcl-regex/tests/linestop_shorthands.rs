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

//! C Tcl expands `\W`, `\D` and `\S` to `[^...]` brackets, so they don't
//! match a newline under `-linestop`.

use tcl_regex::defs::{REG_ADVANCED, REG_NLANCH, REG_NLSTOP};
use tcl_regex::{ExecOutcome, Regex};

fn matches_newline(pattern: &str, flags: i32) -> bool {
    let re = Regex::compile_str(pattern, REG_ADVANCED | flags).expect("pattern compiles");
    match re.exec(&[u32::from('\n')], 0, 0) {
        ExecOutcome::Matched(_) => true,
        ExecOutcome::NoMatch => false,
        ExecOutcome::Stopped(stop) => panic!("the search stopped: {stop:?}"),
    }
}

#[test]
fn negated_shorthands_stop_at_a_newline_only_with_linestop() {
    for pattern in [r"\W", r"\D"] {
        assert!(matches_newline(pattern, 0), "{pattern}");
        assert!(matches_newline(pattern, REG_NLANCH), "{pattern}");
        assert!(!matches_newline(pattern, REG_NLSTOP), "{pattern}");
        for option in ["n", "p"] {
            let embedded = format!("(?{option}){pattern}");
            assert!(!matches_newline(&embedded, 0), "{embedded}");
        }
        for option in ["w", "s"] {
            let embedded = format!("(?{option}){pattern}");
            assert!(matches_newline(&embedded, REG_NLSTOP), "{embedded}");
        }
    }
}

#[test]
fn whitespace_shorthands_keep_the_newline_with_linestop() {
    assert!(matches_newline(r"\s", REG_NLSTOP));
    assert!(!matches_newline(r"\S", REG_NLSTOP));
}
