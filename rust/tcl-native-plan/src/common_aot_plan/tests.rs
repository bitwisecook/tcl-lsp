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

#[test]
fn direct_formals_consume_native_activation_plan() {
    use tcl_dialect::ParameterGrammar;
    for grammar in [ParameterGrammar::Tcl, ParameterGrammar::Jim] {
        assert!(super::direct_formal_bindings("x y", 2, grammar).is_ok());
        assert_eq!(
            super::direct_formal_bindings("x x", 2, grammar),
            Err(super::DirectProcDecline::SharedFormalSlotUnsupported)
        );
        assert_eq!(
            super::direct_formal_bindings("x y", 1, grammar),
            Err(super::DirectProcDecline::ArityMismatch {
                expected: 2,
                actual: 1
            })
        );
        assert_eq!(
            super::direct_formal_bindings("x args", 2, grammar),
            Err(super::DirectProcDecline::VariadicUnsupported)
        );
    }
    assert!(super::direct_formal_bindings("args x", 2, ParameterGrammar::Tcl).is_ok());
    assert_eq!(
        super::direct_formal_bindings("args x", 2, ParameterGrammar::Jim),
        Err(super::DirectProcDecline::VariadicUnsupported)
    );
    assert_eq!(
        super::direct_formal_bindings("&x", 1, ParameterGrammar::Jim),
        Err(super::DirectProcDecline::ReferenceArgumentUnsupported)
    );
    assert!(super::direct_formal_bindings("&x", 1, ParameterGrammar::Tcl).is_ok());
}
