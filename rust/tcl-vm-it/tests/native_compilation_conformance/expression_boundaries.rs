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

//! Native expression boundary tests.

use super::*;

#[test]
fn jim_expression_comparisons_and_conversion_errors_preserve_original_byte_objects() {
    crate::install_surfaces();
    let reference = require_jimsh().expect("required current Jim expression oracle");
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    let mut failures = Vec::new();
    for &source in tcl_test_support::expressions::JIM_RAW_EXPRESSION_VALUE_SCRIPTS
        .iter()
        .chain(tcl_test_support::expressions::JIM_RAW_EXPRESSION_ERROR_SCRIPTS)
    {
        if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn expression_numeric_nul_inputs_follow_each_actual_native_scalar_getter() {
    crate::install_surfaces();
    let mut failures = Vec::new();
    for reference in available_tclshs() {
        let profile = DialectProfile::find(reference.version.dialect_profile_name()).unwrap();
        for &source in tcl_test_support::expressions::NUMERIC_NUL_EXPRESSION_OBSERVATION_SCRIPTS {
            if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
                failures.push(error);
            }
        }
    }
    let reference = require_jimsh().expect("required current Jim numeric NUL oracle");
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    for &source in tcl_test_support::expressions::NUMERIC_NUL_EXPRESSION_OBSERVATION_SCRIPTS {
        if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn expression_ordering_retains_actual_native_character_units() {
    crate::install_surfaces();
    let source = "set a 😀; set b \u{e000}; list [string length $a] [expr {$a < $b}] [expr {$a == $b}] [expr {$a eq $b}]";
    let mut failures = Vec::new();
    for reference in available_tclshs() {
        let profile = DialectProfile::find(reference.version.dialect_profile_name()).unwrap();
        if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
            failures.push(error);
        }
    }
    let reference = require_jimsh().expect("required current Jim character unit oracle");
    let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
    if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
        failures.push(error);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
