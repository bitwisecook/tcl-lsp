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

//! Go-to-definition on the class names of a `TclOO` relation member —
//! `superclass` / `mixin` — in the body, `oo::define` and `oo::objdefine`
//! spellings (#2601).  Each snippet runs under tclsh 8.6.18 and 9.0.4.

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lsp_core::definition::definition;

fn analyse(source: &str, dialect: &str) -> AnalysisResult {
    let mut a = Analyser::new();
    a.analyse(source, dialect).clone()
}

/// `(line, column)` of byte `offset` in `src` (0-based, ASCII fixtures).
fn position(src: &str, offset: usize) -> (u32, u32) {
    let before = &src[..offset];
    let line = before.matches('\n').count();
    let col = before.len() - before.rfind('\n').map_or(0, |i| i + 1);
    (u32::try_from(line).unwrap(), u32::try_from(col).unwrap())
}

/// Definition starts for the `nth` (1-based) occurrence of `needle`, with the
/// cursor `into` characters inside it.
fn defs(src: &str, dialect: &str, needle: &str, nth: usize, into: usize) -> Vec<(u32, u32)> {
    let offset = src
        .match_indices(needle)
        .nth(nth - 1)
        .unwrap_or_else(|| panic!("no occurrence {nth} of {needle:?}"))
        .0
        + into;
    let (line, col) = position(src, offset);
    let analysis = analyse(src, dialect);
    definition(src, line, col, &analysis)
        .iter()
        .map(|r| (r.start_line, r.start_character))
        .collect()
}

/// The position of the `nth` occurrence of `needle`, `into` characters in.
fn at(src: &str, needle: &str, nth: usize, into: usize) -> (u32, u32) {
    let offset = src.match_indices(needle).nth(nth - 1).unwrap().0 + into;
    position(src, offset)
}

const MIXIN_BODY: &str = "oo::class create M {\n    method mm {} { return 1 }\n}\noo::class create C {\n    mixin M\n    method go {} { my mm }\n}\n";

#[test]
fn mixin_class_name_in_a_class_body_resolves_2601() {
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            defs(MIXIN_BODY, dialect, "mixin M", 1, 6),
            vec![at(MIXIN_BODY, "create M", 1, 7)],
            "{dialect}"
        );
    }
}

#[test]
fn superclass_class_name_in_a_class_body_still_resolves_2601() {
    let src = "oo::class create Base {}\noo::class create C {\n    superclass Base\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            defs(src, dialect, "superclass Base", 1, 12),
            vec![at(src, "create Base", 1, 7)],
            "{dialect}"
        );
    }
}

#[test]
fn spread_oo_define_relation_words_resolve_2601() {
    let src = "oo::class create M {}\noo::class create B {}\noo::class create C {}\noo::define C mixin M\noo::define C superclass B\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        assert_eq!(
            defs(src, dialect, "mixin M", 1, 6),
            vec![at(src, "create M", 1, 7)],
            "{dialect} mixin"
        );
        assert_eq!(
            defs(src, dialect, "superclass B", 1, 11),
            vec![at(src, "create B", 1, 7)],
            "{dialect} superclass"
        );
    }
}

#[test]
fn every_name_in_a_multi_class_list_resolves_2601() {
    let src = "oo::class create A {}\noo::class create B {}\noo::class create C {\n    mixin A B\n}\noo::define C mixin A B\noo::class create D {\n    superclass A\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let (a, b) = (at(src, "create A", 1, 7), at(src, "create B", 1, 7));
        assert_eq!(defs(src, dialect, "mixin A B", 1, 6), vec![a], "{dialect}");
        assert_eq!(defs(src, dialect, "mixin A B", 1, 8), vec![b], "{dialect}");
        assert_eq!(defs(src, dialect, "mixin A B", 2, 6), vec![a], "{dialect}");
        assert_eq!(defs(src, dialect, "mixin A B", 2, 8), vec![b], "{dialect}");
    }
}

#[test]
fn objdefine_mixin_names_resolve_2601() {
    let src = "oo::class create M {}\nset o [oo::object new]\noo::objdefine $o mixin M\noo::objdefine $o {\n    mixin M\n}\n";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let m = at(src, "create M", 1, 7);
        assert_eq!(
            defs(src, dialect, "mixin M", 1, 6),
            vec![m],
            "{dialect} spread"
        );
        assert_eq!(
            defs(src, dialect, "mixin M", 2, 6),
            vec![m],
            "{dialect} block"
        );
    }
}

/// Guards: a name that is not a declared class resolves to nothing, and the
/// `mixin` keyword itself is not a class reference.
#[test]
fn unknown_names_and_the_keyword_resolve_to_nothing_2601() {
    let src = "oo::class create C {\n    mixin Nope\n}\n";
    assert!(defs(src, "tcl9.0", "mixin Nope", 1, 7).is_empty());
    assert!(defs(MIXIN_BODY, "tcl9.0", "mixin M", 1, 2).is_empty());
}
