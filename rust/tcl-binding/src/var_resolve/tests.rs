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

use super::*;

#[test]
fn namespace_presence_join_preserves_identical_definite_cells() {
    let mut cells = NamespaceCellPresence {
        present: VariableCellSet::from(["::x".to_owned()]),
        possible: VariableCellSet::default(),
        closed_namespaces: VariableNamespaceSet::default(),
        closed: true,
    };
    let original = cells.clone();
    assert!(!cells.join(&original));
    assert_eq!(cells, original);
    assert!(cells.absent("::y"));
}

#[test]
fn namespace_presence_join_retains_all_may_cells_and_reports_real_changes() {
    let mut left = NamespaceCellPresence {
        present: VariableCellSet::from(["::common".to_owned(), "::left".to_owned()]),
        possible: VariableCellSet::from(["::prior".to_owned()]),
        closed_namespaces: VariableNamespaceSet::default(),
        closed: true,
    };
    let right = NamespaceCellPresence {
        present: VariableCellSet::from(["::common".to_owned(), "::right".to_owned()]),
        possible: VariableCellSet::from(["::other".to_owned()]),
        closed_namespaces: VariableNamespaceSet::default(),
        closed: false,
    };
    assert!(left.join(&right));
    assert_eq!(left.present, VariableCellSet::from(["::common".to_owned()]));
    assert_eq!(
        left.possible,
        VariableCellSet::from([
            "::left".to_owned(),
            "::right".to_owned(),
            "::prior".to_owned(),
            "::other".to_owned(),
        ])
    );
    assert!(!left.closed);
    let fixed = left.clone();
    assert!(!left.join(&right));
    assert_eq!(left, fixed);
}

#[test]
fn namespace_presence_join_is_independent_of_predecessor_grouping() {
    let a = NamespaceCellPresence {
        present: VariableCellSet::from(["::x".to_owned(), "::y".to_owned()]),
        possible: VariableCellSet::default(),
        closed_namespaces: VariableNamespaceSet::default(),
        closed: true,
    };
    let b = NamespaceCellPresence {
        present: VariableCellSet::from(["::y".to_owned()]),
        possible: VariableCellSet::from(["::z".to_owned()]),
        closed_namespaces: VariableNamespaceSet::default(),
        closed: true,
    };
    let c = NamespaceCellPresence {
        present: VariableCellSet::from(["::x".to_owned()]),
        possible: VariableCellSet::from(["::x".to_owned()]),
        closed_namespaces: VariableNamespaceSet::default(),
        closed: false,
    };
    let mut left = a.clone();
    left.join(&b);
    left.join(&c);
    let mut tail = b.clone();
    tail.join(&c);
    let mut right = a.clone();
    right.join(&tail);
    assert_eq!(left, right);
    let mut reverse = c;
    reverse.join(&b);
    reverse.join(&a);
    assert_eq!(left, reverse);
}
