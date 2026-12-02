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
fn increment_amount_grammar_and_phase_match_actual_engines() {
    crate::install_surfaces();
    let sources = [
        "set x 10; incr x {1+2}",
        "set x 10; incr x {1/2}",
        "set x 10; incr x {int(2.5)}",
        "set x 10; incr x 3.0",
        "set x 10; incr x {[set ::seen 4]}",
        "set x 9223372036854775806; incr x 1",
        "set ::seen 0; set x 10; incr x [set ::seen [expr {$::seen+1}]]; list $x $::seen",
        "set x LEFT; incr x RIGHT",
    ];
    let mut failures = Vec::new();
    for reference in available_tclshs() {
        let profile = DialectProfile::find(reference.version.dialect_profile_name()).unwrap();
        for source in sources {
            if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
                failures.push(error);
            }
        }
    }
    if let Some(reference) = locate_jimsh().expect("Jim increment amount oracle") {
        let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
        for source in sources {
            if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
                failures.push(error);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn increment_alias_preserves_a_previously_retired_namespace_owner() {
    crate::install_surfaces();
    let source = "namespace eval N {variable x 10}; proc p {} {upvar #0 N::x x; namespace delete N; catch {incr x} r; list $r}; p";
    let mut failures = Vec::new();
    for reference in available_tclshs() {
        let profile = DialectProfile::find(reference.version.dialect_profile_name()).unwrap();
        if let Err(error) = try_compare_namespace_usage(&reference.path, profile, source) {
            failures.push(error);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn original_variable_operands_preserve_native_index_evaluation_and_lexical_axes() {
    use tcl_syntax::execution_conformance::{ExecutionDomain, vectors};
    crate::install_surfaces();
    let cases: Vec<_> = vectors(ExecutionDomain::CommandBinding)
        .into_iter()
        .filter(|case| case.id.starts_with("variable_word_"))
        .collect();
    assert_eq!(cases.len(), 12, "retain every original variable control");
    let mut failures = Vec::new();
    for reference in available_tclshs() {
        let profile = DialectProfile::find(reference.version.dialect_profile_name()).unwrap();
        for case in &cases {
            if let Err(error) = try_compare_namespace_usage(&reference.path, profile, &case.source)
            {
                failures.push(error);
            }
        }
    }
    let jim = if std::env::var_os("TCL_LSP_REQUIRE_JIM_ORACLE").is_some() {
        Some(require_jimsh().expect("required current Jim variable-word oracle"))
    } else {
        locate_jimsh().expect("Jim variable-word oracle")
    };
    if let Some(reference) = jim {
        let profile = tcl_registry::model::ingress::resolve_environment("jim").unit_profile();
        for case in &cases {
            if let Err(error) = try_compare_namespace_usage(&reference.path, profile, &case.source)
            {
                failures.push(error);
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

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
