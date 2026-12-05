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

//! Moved from `tcl-compiler/src/analyser/diagnostics/validity/logical_class_family_tests.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::types::AnalysisResult;
use tcl_model::class_def::MetaclassProvenance;

const SOURCE: &str = "oo::class create Dog { method bark {} { return woof } }\n[Dog new]\n";

fn analysis(dialect: &str) -> AnalysisResult {
    crate::unit_support::builders::analyse(SOURCE, dialect)
}

#[test]
fn logical_class_family_uses_observed_definer_without_borrowing_native_formals() {
    crate::install_surfaces();
    // naming.diagnostics.retained-logical-class-family
    // docs/design/analysis/name-resolution-proofs/diagnostic-retained-logical-class-family.md
    // The bare `[Dog new]` is reported as a TclOO dispatch with no method
    // (E001) only because the class family is the observed TclOO metaclass.
    let result = analysis("tcl");
    assert!(result.allows_retained_logical_declaration_advice());
    let class = result.all_classes.get("::Dog").unwrap();
    assert_eq!(class.metaclass_provenance, MetaclassProvenance::Observed);
    assert!(class.source_name.is_none());
    let dialect = tcl_native_model::InvocationDialect::of_profile(
        result.resolved_input.as_ref().unwrap().unit_profile(),
    );
    assert!(dialect.native_name_protocol().is_none());
    assert!(dialect.parameter_grammar().is_none());
    assert!(result.diagnostics.iter().any(|d| d.code == DiagCode::E001));
}

#[test]
fn native_and_hosted_family_classification_cannot_fall_back_to_logical_reports() {
    crate::install_surfaces();
    // naming.diagnostics.retained-logical-class-family
    // docs/design/analysis/name-resolution-proofs/diagnostic-retained-logical-class-family.md
    for dialect in [
        "tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl", "irules", "tmsh",
    ] {
        assert!(
            !analysis(dialect).allows_retained_logical_declaration_advice(),
            "{dialect}"
        );
    }
}
