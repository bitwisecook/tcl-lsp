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

use super::sole_command;

#[test]
fn for_cond_parsers() {
    assert_eq!(
        super::parse_simple_for_cond("$i < 10", &tcl_dialect::LexerGrammar::default()),
        Some(("i".into(), "<".into(), 10)),
    );
    assert_eq!(
        super::parse_simple_for_cond("10 > $i", &tcl_dialect::LexerGrammar::default()),
        Some(("i".into(), "<".into(), 10)), // flipped
    );
    assert_eq!(
        super::parse_simple_for_cond("$i < 10 && 0", &tcl_dialect::LexerGrammar::default()),
        None
    );
    // Negative bound: the expression lexer splits `-5` into a unary
    // `-` plus `5`, which the signed-integer folding reassembles.
    assert_eq!(
        super::parse_simple_for_cond("$i > -5", &tcl_dialect::LexerGrammar::default()),
        Some(("i".into(), ">".into(), -5)),
    );
    assert_eq!(
        super::parse_simple_for_cond("-5 < $i", &tcl_dialect::LexerGrammar::default()),
        Some(("i".into(), ">".into(), -5)), // flipped
    );
    // String comparison operators are accepted; braces are stripped.
    assert_eq!(
        super::parse_simple_for_cond("{$i ne 3}", &tcl_dialect::LexerGrammar::default()),
        Some(("i".into(), "ne".into(), 3)),
    );
    // `${i}` braced variable form and `==`.
    assert_eq!(
        super::parse_simple_for_cond("${i} == 7", &tcl_dialect::LexerGrammar::default()),
        Some(("i".into(), "==".into(), 7)),
    );
    // Compound / logical / ternary / non-integer bounds reject.
    assert_eq!(
        super::parse_simple_for_cond("$i < 10 || $j > 0", &tcl_dialect::LexerGrammar::default()),
        None
    );
    assert_eq!(
        super::parse_simple_for_cond("!$done", &tcl_dialect::LexerGrammar::default()),
        None
    );
    assert_eq!(
        super::parse_simple_for_cond("$i ? 1 : 0", &tcl_dialect::LexerGrammar::default()),
        None
    );
    assert_eq!(
        super::parse_simple_for_cond("$i < 10.5", &tcl_dialect::LexerGrammar::default()),
        None
    );
    // The `-?\d+` bound and `\$\{?(\w+)\}?` var shapes mean a leading
    // `+`, an array index, or a namespace qualifier reject.
    assert_eq!(
        super::parse_simple_for_cond("$i < +5", &tcl_dialect::LexerGrammar::default()),
        None
    );
    assert_eq!(
        super::parse_simple_for_cond("$arr(i) < 5", &tcl_dialect::LexerGrammar::default()),
        None
    );
    assert_eq!(
        super::parse_simple_for_cond("$ns::v < 5", &tcl_dialect::LexerGrammar::default()),
        None
    );
}

#[test]
fn pair_slice_empty_logic() {
    assert!(super::pair_slice_empty(5, 7, 3)); // both above
    assert!(super::pair_slice_empty(-3, -1, 3)); // both below
    assert!(super::pair_slice_empty(2, 0, 3)); // clamped first>last
    assert!(super::pair_slice_empty(0, 0, 0)); // empty container
    assert!(!super::pair_slice_empty(0, 1, 3)); // valid
}

#[test]
fn range_slice_empty_logic() {
    assert!(super::range_slice_empty(5, 2, 3)); // `5 end` past the end
    assert!(super::range_slice_empty(3, 2, 3));
    assert!(super::range_slice_empty(-3, -1, 3));
    assert!(super::range_slice_empty(2, 0, 3));
    assert!(super::range_slice_empty(0, 0, 0));
    assert!(!super::range_slice_empty(-5, 0, 3));
    assert!(!super::range_slice_empty(2, 9, 3));
}

#[test]
fn index_helpers() {
    let n = tcl_dialect::NumberSyntax::Tcl85;
    assert_eq!(super::resolve_index("end", 3, n), Some(2));
    assert_eq!(super::resolve_index("end-5", 3, n), Some(-3));
    assert_eq!(super::resolve_index("end+1", 3, n), Some(3));
    assert_eq!(super::resolve_index("2", 3, n), Some(2));
    assert_eq!(super::resolve_index("1+1", 3, n), Some(2));
    assert_eq!(super::resolve_index("0x2", 3, n), Some(2));
    assert_eq!(super::resolve_index("+5", 3, n), Some(5));
    assert_eq!(super::resolve_index("$x", 3, n), None);
    assert!(super::is_literal_index("end-2", n));
    assert!(!super::is_literal_index("end - 2", n));
}

#[test]
fn condition_constant_classifies() {
    assert_eq!(super::condition_constant("0"), Some(false));
    assert_eq!(super::condition_constant("1"), Some(true));
    assert_eq!(super::condition_constant("{true}"), Some(true));
    assert_eq!(super::condition_constant("$x < 10"), None);
}
