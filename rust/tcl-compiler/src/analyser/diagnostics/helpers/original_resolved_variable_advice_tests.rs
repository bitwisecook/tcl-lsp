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
fn authored_startup_advice_preserves_literal_dollars_and_exact_global_aliases() {
    // naming.diagnostics.original-resolved-variable-name-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-resolved-variable-name-advice.md
    // Authored reporting advice only. These names grant no Native cell,
    // startup value, trace, completed getter or entered frame.
    let empty = HashSet::new();
    for (name, expected) in [
        ("argv", "argv"),
        ("::argv", "argv"),
        ("$argv", "$argv"),
        ("::$argv", "$argv"),
        ("${argv}", "${argv}"),
        ("argv(open", "argv(open"),
        ("$argv(k)", "$argv"),
        ("é(k)", "é"),
    ] {
        let cell = tcl_names::variable::VariableCellKey::Authored(name.to_owned());
        assert_eq!(startup_cell_binding(&cell, true, &empty), (expected, true));
    }
    assert!(!has_global_startup_binding("$::argv", false, &empty));
    assert!(!has_global_startup_binding(
        "$argv",
        false,
        &HashSet::from(["argv".to_owned()])
    ));
    assert!(has_global_startup_binding(
        "$argv",
        false,
        &HashSet::from(["::$argv".to_owned()])
    ));
    assert!(!has_global_startup_binding(
        "argv",
        false,
        &HashSet::from(["::$argv".to_owned()])
    ));
}
