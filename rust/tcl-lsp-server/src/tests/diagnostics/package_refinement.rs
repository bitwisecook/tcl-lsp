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

//! W120 against packages, declared provides and the `source` graph.

use super::*;

fn w120_diag(pkg: &str) -> tcl_compiler::analyser::Diagnostic {
    use tcl_compiler::analyser::types::Severity;
    use tcl_model::diagnostic::CodeFix;
    tcl_compiler::analyser::Diagnostic {
        signed_data_group_comparison: None,
        subject: Some(tcl_compiler::analyser::DiagnosticSubject::RequiredPackage(
            tcl_registry::native_package::NativePackageNameKey::from_native_units(
                pkg.as_bytes(),
                tcl_syntax::naming::NamePolicyProtocol::authored_tcl(tcl_dialect::TclVersion::V8_6),
            ),
        )),
        code: DiagCode::W120,
        span: tcl_lexer::Span::new(0, 1),
        message: format!("\"cmd\" requires `package require {pkg}`"),
        severity: Severity::Warning,
        fixes: vec![CodeFix {
            span: tcl_lexer::Span::new(0, 0),
            new_text: format!("package require {pkg}\n"),
            description: format!("Add 'package require {pkg}'"),
            safety: tcl_model::diagnostic::FixSafety::BehaviourHardening,
        }],
    }
}

fn has_w120(diags: &[tcl_compiler::analyser::Diagnostic]) -> bool {
    diags.iter().any(|d| d.code == DiagCode::W120)
}

#[test]
fn refine_w120_keeps_unrelated_diagnostic_for_an_unknown_package() {
    let resolver = PackageResolver::new();
    let out = refine_w120_diagnostics(
        vec![w120_diag("Tk")],
        &["myTkPackage".to_owned()],
        &resolver,
        &vfs::NativeStore,
    );
    assert!(
        has_w120(&out),
        "an unknown named requirement leaves an unrelated W120: {out:?}"
    );
}

/// A `source`d file's `package require` is available *after* the statement
/// and not before it — the C Tcl 9.0.4 behaviour recorded on
/// `source_graph::descendant_requires`.
#[test]
fn placed_requires_are_only_available_after_the_source_statement() {
    let inheritance = SourceInheritance {
        original: None,
        ambient: Vec::new(),
        placed: vec![tcl_lsp_core::source_graph::PlacedRequire {
            name: "Tk".to_owned(),
            at: 20,
            enclosing_body: None,
        }],
        unresolvable_source: false,
    };
    assert!(
        inheritance.available_at(5, None).is_empty(),
        "a call above the `source` runs before it",
    );
    assert_eq!(
        inheritance.available_at(40, None),
        vec!["Tk".to_owned()],
        "a call below the `source` runs after it",
    );
}

/// A load-level `source` counts for a call written inside *any* proc body,
/// wherever that body sits — the whole file loads before any body runs.
#[test]
fn a_load_level_source_covers_a_call_inside_a_proc_body() {
    let inheritance = SourceInheritance {
        original: None,
        ambient: Vec::new(),
        placed: vec![tcl_lsp_core::source_graph::PlacedRequire {
            name: "Tk".to_owned(),
            at: 90,
            enclosing_body: None,
        }],
        unresolvable_source: false,
    };
    // A call at offset 40 inside a body spanning 30..60 — textually above
    // the `source` at 90, but it cannot run until the body is invoked.
    let body = tcl_lexer::Span::new(30, 60);
    assert_eq!(
        inheritance.available_at(40, Some(body)),
        vec!["Tk".to_owned()],
    );
}
