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

//! Original operand reads and argument-name inventories under the selected grammar.

use super::*;

#[test]
fn arg_var_names_follows_the_release_close_rule() {
    use tcl_dialect::BracedVarStyle::{FirstClose, Tcl9Nesting};
    assert_eq!(
        arg_var_names("/tmp/${a{b}c}", Tcl9Nesting),
        HashSet::from(["a{b}c".to_owned()])
    );
    assert_eq!(
        arg_var_names("/tmp/${a{b}c}", FirstClose),
        HashSet::from(["a{b".to_owned()])
    );
    // The scan resumes past the reference under either rule, so a second
    // ordinary reference in the same word is still collected.
    assert_eq!(
        arg_var_names("${a{b}c}/$tail", Tcl9Nesting),
        HashSet::from(["a{b}c".to_owned(), "tail".to_owned()])
    );
}
