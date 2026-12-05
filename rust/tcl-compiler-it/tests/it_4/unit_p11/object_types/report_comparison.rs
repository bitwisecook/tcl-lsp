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

//! Moved from `tcl-compiler/src/object_types/report_comparison.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_diagnostics::analyser::state::Analyser;

#[test]
fn independent_analyses_of_a_class_with_an_unretained_definition_script_compare_equal() {
    crate::install_surfaces();
    // Each analysis issues its own process-unique module identity; the
    // class body `K` is a definition script without a retained source
    // coordinate, so its owner compares by ordinal within the module.
    let source = "oo::class create K {\n  method m {a} { set n $a }\n}\nproc p {} { set q 1 }\n";
    let first = Analyser::new().analyse(source, "tcl8.6");
    let second = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        std::cmp::PartialEq::eq(&first, &second),
        "{}",
        "two analyses"
    );
}

#[test]
fn current_native_alias_report_capture_control() {
    crate::install_surfaces();
    let source = include_str!("../../../../../tcl-compiler/tests/data/name-consumers/aliases.tcl");
    let first = Analyser::new().analyse(source, "tcl8.6");
    let second = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        first == second,
        "unchanged complete AnalysisResult equality: aliases"
    );
}

#[test]
fn independent_logical_reports_match_original_coordinates_without_equal_runtime_owners() {
    crate::install_surfaces();
    let source = "oo::class create C {variable {$literal}; method m {} {return VALUE}; method n {} {return OTHER}}";
    let a = Analyser::new().analyse(source, tcl_dialect::DialectProfile::plain_tcl().name);
    let b = Analyser::new().analyse(source, tcl_dialect::DialectProfile::plain_tcl().name);
    assert_ne!(a.object_handle_facts, b.object_handle_facts);
    assert!(std::cmp::PartialEq::eq(&a, &b), "{}", "report equality");
    let incremental =
        Analyser::new().analyse_per_item(source, tcl_dialect::DialectProfile::plain_tcl().name);
    assert!(
        std::cmp::PartialEq::eq(&incremental, &a),
        "{}",
        "incremental report equality"
    );

    let changed = Analyser::new().analyse(
        "oo::class create C {variable {$literal}; method m {} {return DIFFERENT}; method n {} {return OTHER}}", tcl_dialect::DialectProfile::plain_tcl().name);
    assert!(
        !std::cmp::PartialEq::eq(&changed, &a),
        "expected distinct analysis results"
    );
    let mut donated = b.clone();
    donated.object_handle_facts = a.object_handle_facts.clone();
    assert!(
        std::cmp::PartialEq::eq(&donated, &b),
        "{}",
        "donated report equality"
    );
    assert!(
        std::cmp::PartialEq::eq(&donated, &a),
        "{}",
        "donated report equality"
    );
    assert!(
        std::cmp::PartialEq::eq(&donated, &donated.clone()),
        "{}",
        "donated report self equality"
    );
    assert!(
        std::cmp::PartialEq::eq(&a, &a.clone()),
        "{}",
        "report self equality"
    );
    assert!(std::cmp::PartialEq::eq(&b, &a) && std::cmp::PartialEq::eq(&a, &b));
    assert!(
        std::cmp::PartialEq::eq(&a, &b)
            && std::cmp::PartialEq::eq(&b, &donated)
            && std::cmp::PartialEq::eq(&a, &donated)
    );
}

#[test]
fn report_coordinate_mapping_refuses_missing_duplicate_and_changed_body_owners() {
    crate::install_surfaces();
    let source = "oo::class create C {method m {} {return VALUE}; method n {} {return OTHER}}";
    let a = Analyser::new().analyse(source, tcl_dialect::DialectProfile::plain_tcl().name);
    let b = Analyser::new().analyse(source, tcl_dialect::DialectProfile::plain_tcl().name);
    assert!(std::cmp::PartialEq::eq(&a, &b), "{}", "report equality");
    let mut changed_facts = b.clone();
    changed_facts.object_handle_facts.owner_spans[0]
        .unit
        .push_str("changed");
    assert!(
        !std::cmp::PartialEq::eq(&changed_facts, &a),
        "expected distinct analysis results"
    );
    assert!(
        std::cmp::PartialEq::eq(&changed_facts, &changed_facts.clone()),
        "{}",
        "changed report self equality"
    );
    assert!(
        !std::cmp::PartialEq::eq(&a, &changed_facts),
        "expected distinct analysis results"
    );
}

#[test]
fn versioned_source_reports_compare_coordinates_without_logical_or_native_admission() {
    crate::install_surfaces();
    let source = "oo::class create C {method m {} {return VALUE}}";
    let a = Analyser::new().analyse(source, "tcl8.6");
    let b = Analyser::new().analyse(source, "tcl8.6");
    assert!(
        !a.resolved_input
            .as_ref()
            .unwrap()
            .has_logical_source_name_context()
    );
    assert!(!a.allows_retained_logical_declaration_advice());
    assert_ne!(a.object_handle_facts, b.object_handle_facts);
    assert!(std::cmp::PartialEq::eq(&a, &b), "{}", "report equality");
    assert!(std::cmp::PartialEq::eq(&b, &a), "{}", "report equality");
    let mut copied = b.clone();
    copied.object_handle_facts = a.object_handle_facts.clone();
    assert!(std::cmp::PartialEq::eq(&copied, &a) && std::cmp::PartialEq::eq(&copied, &b));
    assert!(
        std::cmp::PartialEq::eq(&a, &a.clone()),
        "{}",
        "report self equality"
    );
    assert!(
        std::cmp::PartialEq::eq(&copied, &copied.clone()),
        "{}",
        "copied report self equality"
    );
}
