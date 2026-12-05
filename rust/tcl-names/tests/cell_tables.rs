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

//! Shared variable-cell tables: map behaviour at every size, and a write to a
//! large clone that leaves the rest shared.

use std::collections::BTreeMap;
use tcl_names::variable::{VariableCellKey, VariableCellTable, cell_table_work};

fn table(range: std::ops::Range<usize>) -> VariableCellTable<usize> {
    range.map(|index| (format!("v{index}"), index)).collect()
}

fn contents(table: &VariableCellTable<usize>) -> BTreeMap<String, usize> {
    table
        .iter()
        .map(|(key, value)| (key.to_string(), *value))
        .collect()
}

#[test]
fn a_large_table_reads_writes_and_compares_like_a_map() {
    let mut cells = table(0..1000);
    assert_eq!(cells.len(), 1000);
    assert_eq!(cells.get("v731"), Some(&731));
    assert_eq!(cells.insert("v731", 7), Some(731));
    assert_eq!(cells.remove("v5"), Some(5));
    assert_eq!(cells.remove("v5"), None);
    *cells.entry("v6").or_insert(0) += 1;
    cells.retain_where(|_, value| value % 2 == 1);
    let expected: BTreeMap<_, _> = (0..1000)
        .filter_map(|index| {
            let value = match index {
                5 => return None,
                6 | 731 => 7,
                _ => index,
            };
            (value % 2 == 1).then(|| (format!("v{index}"), value))
        })
        .collect();
    assert_eq!(contents(&cells), expected);
    assert_eq!(cells.len(), expected.len());

    let rebuilt: VariableCellTable<usize> = expected
        .iter()
        .rev()
        .map(|(key, value)| (key.clone(), *value))
        .collect();
    assert_eq!(cells, rebuilt);
    assert_ne!(cells, table(0..1000));
}

#[test]
fn a_table_that_shrank_equals_a_small_one_with_its_cells() {
    let mut shrunk = table(0..500);
    shrunk.retain_where(|_, value| *value < 3);
    assert_eq!(shrunk, table(0..3));
    assert_eq!(table(0..3), shrunk);
    shrunk.clear();
    assert!(shrunk.is_empty());
    assert_eq!(shrunk, VariableCellTable::default());
}

#[test]
fn a_write_to_a_large_clone_leaves_the_rest_shared() {
    let original = table(0..4000);
    let mut written = original.clone();
    let before = cell_table_work();
    written.insert("v17", 0);
    let copied = cell_table_work() - before;
    assert!(copied < 400, "one write copied {copied} cells of 4000");

    let unshared: Vec<_> = written.unshared_entries(&original).collect();
    assert!(unshared.len() < 400);
    assert!(unshared.contains(&(&VariableCellKey::from("v17"), &0)));
    assert!(
        original
            .unshared_entries(&original.clone())
            .next()
            .is_none()
    );
    assert_eq!(original.get("v17"), Some(&17));
}

#[test]
fn retain_unshared_asks_only_about_unshared_cells() {
    let original = table(0..4000);
    let mut written = original.clone();
    written.insert("v17", 0);
    let mut asked = 0;
    written.retain_unshared(&original, |_, value| {
        asked += 1;
        *value != 0
    });
    assert!(asked < 400, "asked about {asked} cells");
    assert_eq!(written.get("v17"), None);
    assert_eq!(written.len(), 3999);

    let mut small = table(0..3);
    let mut seen = Vec::new();
    small.retain_unshared(&table(0..3), |key, _| {
        seen.push(key.to_string());
        key.to_string() != "v1"
    });
    seen.sort();
    assert_eq!(seen, ["v0", "v1", "v2"]);
    assert_eq!(
        contents(&small).into_keys().collect::<Vec<_>>(),
        ["v0", "v2"]
    );
}
