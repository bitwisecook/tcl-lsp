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

//! Moved from `tcl-compiler/src/analyser/diagnostics/proven.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use super::support::code_spans;
use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::DiagnosticSubject;

#[test]
fn index_checks_emit_one_report_for_written_and_proven_same_access() {
    crate::install_surfaces();
    // The written index `9` and the proven value of the final `$tail` name the
    // same out-of-range access: one finding, owned by the registry source.
    let result =
        crate::unit_support::builders::analyse("set tail 0; lindex {a b} 9 $tail", "tcl9.0");
    assert!(result.analysis_context_unavailable.is_none());
    let indices: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W230)
        .collect();
    assert_eq!(indices.len(), 1);
    assert!(indices[0].registry_source().is_some());
}

#[test]
fn supplemental_values_preserve_original_alias_operands_and_source_subjects() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    // Source/API correspondence only: no native argv or completion follows.
    // A value proven for the written operand `$kind` of an alias to
    // `string is` is checked against the original command's schema, and the
    // finding stays on that written operand.
    let source = "set kind integerx; interp alias {} classify {} string is; classify $kind value";
    let result = crate::unit_support::builders::analyse(source, "tcl");
    assert!(result.analysis_context_unavailable.is_none());
    let found: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::W127)
        .collect();
    let [finding] = found.as_slice() else {
        panic!("one invalid class finding: {:?}", result.diagnostics);
    };
    assert_eq!(&source[finding.span.as_range()], "$kind");
    assert!(finding.message.contains("integerx"));
    let Some(DiagnosticSubject::RegistrySource(subject)) = finding.subject() else {
        panic!("a structured registry source subject");
    };
    assert_eq!(subject.written_argument(), Some(0));
    assert_eq!(subject.span(), finding.span);
    // Without a proven value the written operand carries nothing to check.
    assert_eq!(
        code_spans(
            "interp alias {} classify {} string is; classify $kind value",
            "tcl",
            DiagCode::W127
        ),
        [] as [&str; 0]
    );
}

#[test]
fn supplemental_values_cannot_resurrect_a_source_replaced_command() {
    crate::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let source = "proc string args {return CUSTOM}; string is $kind value";
    assert_eq!(code_spans(source, "tcl", DiagCode::W127), [] as [&str; 0]);
    let with_value = "set kind integerx; proc string args {return CUSTOM}; string is $kind value";
    assert_eq!(
        code_spans(with_value, "tcl", DiagCode::W127),
        [] as [&str; 0]
    );
}
