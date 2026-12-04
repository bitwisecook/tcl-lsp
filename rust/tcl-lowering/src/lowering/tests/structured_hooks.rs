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

//! Registry-driven structured hooks: dispatch by hook ID, arity and shape preconditions, and the barrier on argument expansion.

use super::*;

#[test]
fn static_bool_accepts_unique_prefix_booleans() {
    // A condition folds boolean words by unique prefix, like Tcl
    // (`if {tr}` runs, `if {of}` does not — verified against tclsh).
    assert_eq!(static_bool("tr"), Some(true));
    assert_eq!(static_bool(" ye "), Some(true));
    assert_eq!(static_bool("on"), Some(true));
    assert_eq!(static_bool("of"), Some(false));
    assert_eq!(static_bool("n"), Some(false));
    assert_eq!(static_bool("0"), Some(false));
    assert_eq!(static_bool("1"), Some(true));
    // Ambiguous `o` (on/off) is not a static boolean.
    assert_eq!(static_bool("o"), None);
    assert_eq!(static_bool("$x"), None);
}
