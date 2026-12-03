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

//! Method words of object receivers, with the table of `TclOO` dispatch patterns that must resolve or abstain.

use super::*;

#[test]
fn object_handle_name_shapes() {
    assert_eq!(object_handle_name("${x}", None), Some("x"));
    assert_eq!(object_handle_name("$x", None), Some("x"));
    assert_eq!(object_handle_name("$arr(idx)", None), Some("arr(idx)"));
    assert_eq!(object_handle_name("$::a:::b", None), Some("::a:::b"));
    assert_eq!(object_handle_name("$foo:::", None), Some("foo:::"));
    assert_eq!(object_handle_name("${x", None), Some("{x"));
}
