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

//! Component tables for `regsub` substitutions and regular expressions.

use super::format_specifiers::embedded_hover;

fn c_regex_hover(pattern: &str) -> String {
    embedded_hover(&format!("regexp {{{pattern}}} foo"), pattern, "tcl8.6")
        .expect("regular expression hover")
}

fn regsub_card(spec: &str) -> Option<String> {
    embedded_hover(&format!("regsub foo bar {{{spec}}} out"), spec, "tcl8.6")
}

#[test]
fn regex_hover_escapes_table_pipes() {
    // A `|` inside a code-span table cell must be `\|` or it splits the GFM
    // row (issue 187).
    let rx = c_regex_hover("foo|bar");
    assert!(
        rx.lines().all(|l| !l.starts_with("| `|`")),
        "raw pipe token would break the row: {rx}"
    );
    assert!(
        rx.contains("\\|"),
        "alternation `|` should be escaped: {rx}"
    );
    // A bracketed pipe is escaped in a character class as well; a
    // char-class-style pattern with `|` escapes too.
    let rxcc = c_regex_hover("[a|b]");
    assert!(rxcc.contains("\\|"));
    // Every non-separator row keeps a balanced cell count (3 pipes → 2
    // cells) after escaping.
    for line in rx.lines().filter(|l| l.starts_with("| ")) {
        let unescaped = line.replace("\\|", "");
        assert_eq!(
            unescaped.matches('|').count(),
            3,
            "row must have exactly two cells: {line}"
        );
    }
}

// regsub substitution-spec hover

#[test]
fn scan_regsub_backrefs_finds_each_backref() {
    let spec = r"é & \1 \& \\1 \0";
    let text = regsub_card(spec).expect("replacement hover");
    let refs: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("| `"))
        .collect();
    assert_eq!(
        refs,
        [
            "| `&` | Entire matched string |",
            r"| `\1` | First capture group |",
            r"| `\0` | Entire matched string |",
        ]
    );
}

#[test]
fn regsub_hover_renders_backref_table() {
    let text = regsub_card(r"prefix \1 suffix").expect("replacement hover");
    assert!(text.contains("**Substitution spec**"), "{text}");
    assert!(text.contains("First capture group"), "{text}");
}

#[test]
fn regsub_hover_handles_no_backrefs() {
    assert!(regsub_card("plain text").is_none());
}

// regex pattern hover

#[test]
fn regex_hover_renders_table() {
    let text = c_regex_hover("^foo$");
    assert!(text.contains("**Regex pattern**"), "{text}");
    assert!(text.contains("| `^` |"), "{text}");
}
