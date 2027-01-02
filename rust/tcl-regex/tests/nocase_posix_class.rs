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

//! Under `-nocase`, C Tcl takes the classes `[[:upper:]]` and `[[:lower:]]`
//! as `[[:alnum:]]`, so they match digits too.

use tcl_regex::Regex;
use tcl_regex::defs::{REG_ADVANCED, REG_ICASE};

fn cps(s: &str) -> Vec<u32> {
    s.chars().map(|c| c as u32).collect()
}

fn matches(pattern: &str, subject: &str, nocase: bool) -> bool {
    let flags = if nocase {
        REG_ADVANCED | REG_ICASE
    } else {
        REG_ADVANCED
    };
    let re = Regex::compile_str(pattern, flags).expect("pattern compiles");
    match re.exec(&cps(subject), 0, 0) {
        tcl_regex::ExecOutcome::Matched(_) => true,
        tcl_regex::ExecOutcome::NoMatch => false,
        tcl_regex::ExecOutcome::Stopped(stop) => panic!("the search stopped: {stop:?}"),
    }
}

#[test]
fn nocase_upper_and_lower_match_letters_and_digits() {
    for class in ["upper", "lower"] {
        let member = format!("[[:{class}:]]");
        for subject in ["5", "a", "A", "\u{e9}", "\u{661}"] {
            assert!(matches(&member, subject, true), "{class} {subject}");
            let none = format!("[^[:{class}:]]");
            assert!(!matches(&none, subject, true), "{class} {subject}");
        }
        for subject in ["_", " ", "."] {
            assert!(!matches(&member, subject, true), "{class} {subject}");
        }
    }
    assert!(matches("(?i)[[:upper:]]", "5", false));
}

#[test]
fn nocase_leaves_the_other_classes_alone() {
    assert!(!matches("[[:alpha:]]", "5", true));
    assert!(matches("[[:alnum:]]", "5", true));
    assert!(!matches("[[:digit:]]", "a", true));
}

#[test]
fn upper_and_lower_keep_case_and_digits_apart_without_nocase() {
    assert!(matches("[[:upper:]]", "A", false));
    assert!(!matches("[[:upper:]]", "a", false));
    assert!(!matches("[[:upper:]]", "5", false));
    assert!(!matches("[[:lower:]]", "5", false));
}
