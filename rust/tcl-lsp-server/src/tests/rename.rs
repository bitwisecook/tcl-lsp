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

//! Rename tiers, workspace edits and file renames.

use super::*;

#[test]
fn a_collision_refusal_names_where_the_cell_already_lives() {
    assert!(describe_variable_collision("::a", "::b", &[]).is_none());

    let one = describe_variable_collision("::a", "::b", &["file:///x.tcl".to_owned()])
        .expect("a collision refuses");
    assert!(one.contains("cannot rename `::a`"), "{one}");
    assert!(
        one.contains("`::b` is already declared in file:///x.tcl"),
        "{one}"
    );
    assert!(!one.contains("more"), "one document needs no tail: {one}");

    let many: Vec<String> = (0..5).map(|i| format!("file:///f{i}.tcl")).collect();
    let listed = describe_variable_collision("::a", "::b", &many).expect("a collision refuses");
    assert!(
        listed.contains("file:///f0.tcl, file:///f1.tcl, file:///f2.tcl"),
        "{listed}"
    );
    assert!(listed.contains("and 2 more"), "{listed}");
    assert!(
        !listed.contains("file:///f3.tcl"),
        "the tail is a count, not a list: {listed}"
    );
}
