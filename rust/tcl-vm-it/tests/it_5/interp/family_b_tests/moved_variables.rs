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

//! The variable store by frame, `tcl_precision`, native variable names and variable links.

use super::*;

#[test]
fn varstore_array_elements() {
    crate::install_surfaces();
    let mut vm = tcl_vm::test_support::native_vm();
    assert!(!vm.exists_elem(GLOBAL_FRAME, "a", "k"));
    vm.set_elem(GLOBAL_FRAME, "a", "k", Value::string("v"));
    assert!(vm.exists_elem(GLOBAL_FRAME, "a", "k"));
    assert_eq!(
        vm.get_elem(GLOBAL_FRAME, "a", "k")
            .map(|v| v.to_str().to_string()),
        Some("v".to_string())
    );
    assert!(!vm.exists_elem(GLOBAL_FRAME, "a", "nope"));
    assert!(vm.unset_elem(GLOBAL_FRAME, "a", "k"));
    assert!(!vm.exists_elem(GLOBAL_FRAME, "a", "k"));

    // The pair is never recomposed and reparsed: every parenthesis shape is
    // a valid array base when the caller already supplied it separately.
    for base in ["z(b", "z)b", "z(b)c"] {
        vm.set_elem(GLOBAL_FRAME, base, "a", Value::string(base));
        assert_eq!(
            vm.get_elem(GLOBAL_FRAME, base, "a")
                .map(|value| value.to_str().to_string()),
            Some(base.to_owned())
        );
        assert!(vm.exists_elem(GLOBAL_FRAME, base, "a"));
        assert!(vm.unset_elem(GLOBAL_FRAME, base, "a"));
    }
}
