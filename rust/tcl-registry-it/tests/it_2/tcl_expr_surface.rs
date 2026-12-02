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

use tcl_dialect::TclVersion;
use tcl_registry::expr_surface::{MathFunctionCallTarget, RuntimeExprSurface};

#[test]
fn tip521_math_functions_are_registry_backed_and_versioned() {
    super::install_surfaces();
    let fixed = RuntimeExprSurface::for_tcl_version(TclVersion::V8_4);
    let old = RuntimeExprSurface::for_tcl_version(TclVersion::V8_6);
    let modern = RuntimeExprSurface::for_tcl_version(TclVersion::V9_0);

    // TP: a 9.0 builtin has its command spec at its floor.
    assert!(modern.builtin_math_function("isfinite").is_some());
    // FN: the same builtin is absent before its floor.
    assert!(old.builtin_math_function("isfinite").is_none());
    // TN: an arbitrary function name is never claimed as a builtin.
    assert!(modern.builtin_math_function("user_supplied").is_none());
    // FP guard: older functions remain present rather than applying a
    // blanket 9.0 gate to the namespace.
    assert!(old.builtin_math_function("sqrt").is_some());

    // TP/TN: Tcl 8.4's pre-TIP-232 function table is closed, while its
    // recognised builtins still use the registry spec rather than a
    // consumer-local function list.
    assert!(matches!(
        fixed.math_function_call_target("sqrt"),
        MathFunctionCallTarget::FixedBuiltin(spec) if spec.name == "::tcl::mathfunc::sqrt"
    ));
    assert!(matches!(
        fixed.math_function_call_target("user_supplied"),
        MathFunctionCallTarget::FixedTableMiss
    ));
    assert!(matches!(
        old.math_function_call_target("user_supplied"),
        MathFunctionCallTarget::CommandTable
    ));
    assert!(!fixed.has_math_function_command_table());
    assert!(old.has_math_function_command_table());

    assert_eq!(
        fixed.builtin_math_function_command_visible("tcl::mathfunc::sqrt"),
        Some(false)
    );
    assert_eq!(
        old.builtin_math_function_command_visible("tcl::mathfunc::isfinite"),
        Some(false)
    );
    assert_eq!(
        modern.builtin_math_function_command_visible("::tcl::mathfunc::isfinite"),
        Some(true)
    );
    assert_eq!(
        old.builtin_math_function_command_visible("tcl::mathfunc::custom"),
        None
    );
    // TP/FN/TN/FP: consumers may ask one registry question when filtering
    // an enumeration without hiding a user-provided replacement.
    assert!(modern.permits_builtin_math_function_command("::tcl::mathfunc::isfinite"));
    assert!(!old.permits_builtin_math_function_command("::tcl::mathfunc::isfinite"));
    assert!(old.permits_builtin_math_function_command("::tcl::mathfunc::sqrt"));
    assert!(old.permits_builtin_math_function_command("::tcl::mathfunc::custom"));
}
#[test]
fn actual_release_policy_separates_helpers_math_state_and_prefix_decoys() {
    super::install_surfaces();
    let current = RuntimeExprSurface::for_tcl_version(TclVersion::V9_0);
    for name in [
        "::tcl::dict::get",
        "tcl::string::length",
        "tcl::array::get",
        "tcl::namespace::eval",
        "tcl::prefix",
        "tcl::build-info",
        "tcl::mathfunc::sqrt",
    ] {
        assert_eq!(
            current.pack_source_sandbox_helper(name),
            Some(true),
            "{name}"
        );
    }
    for name in ["::tcl::mathfunc::rand", "tcl::mathfunc::srand"] {
        assert_eq!(
            current.pack_source_sandbox_helper(name),
            Some(false),
            "{name}"
        );
    }
    for name in [
        "tcl::dictish::get",
        "tcl::dict",
        "foreign::tcl::dict::get",
        "tcl::mathfunc::foreign",
        "tcl::prefix-foreign",
    ] {
        assert_eq!(current.pack_source_sandbox_helper(name), None, "{name}");
    }
    let old = RuntimeExprSurface::for_tcl_version(TclVersion::V8_4);
    assert_eq!(old.pack_source_sandbox_helper("tcl::dict::get"), None);
    assert_eq!(old.pack_source_sandbox_helper("tcl::mathfunc::sqrt"), None);
}
