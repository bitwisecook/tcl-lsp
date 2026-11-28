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

//! Lowering contract tests: each pins one decision the native tier takes on a
//! T0/T1 shape, through the real front end.

#[test]
fn definition_policy_comparison_retains_canonical_release_and_all_other_axes() {
    use tcl_native_model::InvocationDialect;
    for version in tcl_dialect::TclVersion::ALL {
        let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
        let declared = InvocationDialect::of_profile(profile);
        let retained =
            InvocationDialect::of_point(tcl_dialect::model::DialectPoint::for_tcl_version(version));
        assert_ne!(
            declared, retained,
            "static profile stores its explicit release without a core_point"
        );
        assert!(retained.has_same_execution_policy(declared));
        assert!(
            !retained.has_same_execution_policy(InvocationDialect::of_profile(
                tcl_dialect::DialectProfile::irules()
            ))
        );
        for other in tcl_dialect::TclVersion::ALL {
            if other != version {
                assert!(!retained.has_same_execution_policy(InvocationDialect::for_version(other)));
            }
        }
    }
}
