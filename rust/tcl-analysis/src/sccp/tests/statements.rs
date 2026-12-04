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

//! What a statement leaves in the values: opaque `switch` arms, callback writes, nested writes, a raise in the middle and unseen calls.

use super::*;

#[test]
fn typed_element_base_keeps_literal_name_data_and_distinct_root_symbols() {
    let mut ssa = bare_ssa();
    let ordinary = ssa.intern_var("array");
    let sigil = ssa.intern_var("$array");
    let braced_sigil = ssa.intern_var("${array}");
    let empty = ssa.intern_var("");
    let nul = ssa.intern_var("array\0tail");
    let statement = |name: &str, name_braced| Statement::AssignConst {
        span: Span::new(0, 0),
        name: name.to_owned(),
        name_braced,
        value: "VALUE".into(),
        value_span: None,
    };
    for (name, root) in [
        ("array(key)", ordinary),
        ("array()", ordinary),
        ("$array(key)", sigil),
        ("${array}()", braced_sigil),
        ("(key)", empty),
        ("()", empty),
        ("array\0tail(key)", nul),
    ] {
        assert_eq!(
            typed_element_write_base(&statement(name, true), &ssa),
            Some(root),
            "{name:?}"
        );
    }
    for name in [
        "array",
        "$array",
        "",
        "array(key",
        "array(key)tail",
        ")",
        "array\0tail",
    ] {
        assert_eq!(
            typed_element_write_base(&statement(name, true), &ssa),
            None,
            "{name:?}"
        );
    }
    assert_eq!(
        typed_element_write_base(&statement("$array(key)", false), &ssa),
        None
    );
    assert_ne!(ordinary, sigil);
    assert_ne!(ordinary, braced_sigil);
}
