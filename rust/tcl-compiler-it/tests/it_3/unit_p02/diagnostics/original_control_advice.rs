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

//! Moved from `tcl-compiler/src/analyser/diagnostics/original_control_advice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

//! Observable source advice under the genuinely selected control descriptor.

use tcl_core_types::DiagCode;
use tcl_diagnostics::analyser::{DiagnosticSubject, RegistrySourceDiagnosticKind};

#[test]
fn original_control_shape_keeps_unknown_payload_and_selected_alias() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    for source in [
        "if {$unknown}",
        "rename if branch; branch {$unknown}",
        "interp alias {} branch {} if; branch {$unknown}",
    ] {
        let result = tcl_irules::analyser().analyse(source, "tcl8.6");
        let diagnostic = result
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == DiagCode::E004)
            .unwrap();
        assert!(
            matches!(&diagnostic.evidence.subject, Some(DiagnosticSubject::RegistrySource(subject)) if subject.kind() == RegistrySourceDiagnosticKind::ClauseShape)
        );
    }
}

#[test]
fn original_control_shape_refuses_replaced_heads_and_unknown_keywords() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    for source in ["proc if args {}; if {$unknown}", "if 1 {puts ok} $keyword"] {
        let result = tcl_irules::analyser().analyse(source, "tcl8.6");
        assert!(
            !result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == DiagCode::E004)
        );
    }
}

#[test]
fn original_control_capture_keeps_alias_body_and_whole_edit_extent() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    let source = "interp alias {} capture {} catch; capture {\nerror oops\n}";
    let result = tcl_irules::analyser().analyse(source, "tcl8.6");
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagCode::W302)
        .unwrap();
    assert!(
        matches!(&diagnostic.evidence.subject, Some(DiagnosticSubject::RegistrySource(subject)) if subject.kind() == RegistrySourceDiagnosticKind::ErrorCapture)
    );
    assert_ne!(diagnostic.fixes, [] as [tcl_model::diagnostic::CodeFix; 0]);
    for fix in &diagnostic.fixes {
        assert_eq!(fix.span.start() as usize, source.len());
        assert_eq!(fix.span.start(), fix.span.end());
    }
}

#[test]
fn original_control_capture_does_not_donate_teardown_to_namespace_tail() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    let source = "namespace eval application {proc close args {error actual}}; catch {application::close value}";
    let result = tcl_irules::analyser().analyse(source, "tcl8.6");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::W302)
    );
    let replaced =
        tcl_irules::analyser().analyse("proc catch args {}; catch {error actual}", "tcl8.6");
    assert!(
        !replaced
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::W302)
    );
}

#[test]
fn original_control_context_uses_count_without_guessing_operand_values() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    let result =
        tcl_irules::analyser().analyse("when CLIENT_ACCEPTED {return $unknown}", "f5-irules");
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == DiagCode::W142)
        .unwrap();
    assert!(
        matches!(&diagnostic.evidence.subject, Some(DiagnosticSubject::RegistrySource(subject)) if subject.kind() == RegistrySourceDiagnosticKind::ContextGate)
    );
    let procedure = tcl_irules::analyser().analyse("proc f {} {return $unknown}", "f5-irules");
    assert!(
        !procedure
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == DiagCode::W142)
    );
}

#[test]
fn original_control_captured_prefix_does_not_mint_a_written_clause_edit() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    // tclsh8.4.20/8.6.18/9.0.4: branch raises wrong # args: no script
    // following "1" argument. The finding stays on the captured condition
    // where the alias definition writes it; with no call-site word there is
    // no clause edit.
    let source = "interp alias {} branch {} if 1; branch";
    let result = tcl_irules::analyser().analyse(source, "tcl8.6");
    let found = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code == DiagCode::E004)
        .collect::<Vec<_>>();
    assert_eq!(found.len(), 1, "{:?}", result.diagnostics);
    assert_eq!(found[0].span.start(), 29);
    assert_eq!(&source[found[0].span.as_range()], "1");
    assert_eq!(found[0].fixes.len(), 0);
    assert!(
        found[0]
            .message
            .contains("reached through the call at line 1")
    );
}

#[test]
fn original_control_clause_edit_keeps_the_last_compound_word_complete() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    let source = "if 1 {puts ok} else body trailing[command]";
    let result = tcl_irules::analyser().analyse(source, "tcl8.6");
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|row| row.code == DiagCode::E004)
        .unwrap();
    let [fix] = diagnostic.fixes.as_slice() else {
        panic!("one complete proposal")
    };
    assert_eq!(&source[fix.span.as_range()], "body trailing[command]");
    assert_eq!(fix.new_text, "{body trailing[command]}");
    let mut fixed = source.to_owned();
    fixed.replace_range(fix.span.as_range(), &fix.new_text);
    assert_eq!(fixed, "if 1 {puts ok} else {body trailing[command]}");
    assert!(
        !tcl_irules::analyser()
            .analyse(&fixed, "tcl8.6")
            .diagnostics
            .iter()
            .any(|row| row.code == DiagCode::E004)
    );
}

#[test]
fn original_control_clause_edit_uses_the_grammar_keyword_not_a_condition_name() {
    crate::install_surfaces();
    // naming.diagnostic.original-control-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-control-advice.md
    let source = "if 1 {puts ok} elseif elseif";
    let result = tcl_irules::analyser().analyse(source, "tcl8.6");
    let diagnostic = result
        .diagnostics
        .iter()
        .find(|row| row.code == DiagCode::E004)
        .unwrap();
    let [fix] = diagnostic.fixes.as_slice() else {
        panic!("one grammar-owned proposal")
    };
    assert_eq!(&source[fix.span.as_range()], "elseif elseif");
    assert_eq!(fix.new_text, "");
    let mut fixed = source.to_owned();
    fixed.replace_range(fix.span.as_range(), &fix.new_text);
    assert_eq!(fixed, "if 1 {puts ok} ");
    assert!(
        !tcl_irules::analyser()
            .analyse(&fixed, "tcl8.6")
            .diagnostics
            .iter()
            .any(|row| row.code == DiagCode::E004)
    );
}
