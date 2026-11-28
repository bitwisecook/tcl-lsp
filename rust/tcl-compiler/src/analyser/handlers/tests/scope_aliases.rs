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

//! `global`, `variable`, `namespace upvar` and `upvar` links.

use super::*;

#[test]
fn declaration_aliases_use_selected_native_name_owner() {
    for version in tcl_dialect::TclVersion::ALL {
        let mut analyser = Analyser::new();
        analyser.source_analysis_entry = Some(std::sync::Arc::new(
            crate::command_binding::SourceAnalysisEntry {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::for_version(version)),
                ..Default::default()
            },
        ));
        analyser.handle_global_command(&["ns:::v".to_owned()], &[esc_tok(span(0, 6))], &[]);
        assert!(analyser.result.global_scope.variables.contains_key("v"));
        assert!(!analyser.result.global_scope.variables.contains_key(":v"));
        assert_eq!(
            analyser.result.global_scope.variables["v"]
                .link_target
                .as_deref(),
            Some("::ns::v"),
        );
    }
    let mut analyser = Analyser::new();
    analyser.source_analysis_entry = Some(std::sync::Arc::new(
        crate::command_binding::SourceAnalysisEntry {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
            )),
            ..Default::default()
        },
    ));
    analyser.handle_global_command(&["::ns::v".to_owned()], &[esc_tok(span(0, 7))], &[]);
    assert!(!analyser.result.global_scope.variables.contains_key("v"));
    analyser.handle_variable_command(&["::ns:::v".to_owned()], &[esc_tok(span(0, 8))], &[]);
    assert!(analyser.result.global_scope.variables.contains_key("v"));
}

// `upvar` — the `otherVar` link

/// The link target of `local` in the first procedure body of `src`,
/// analysed under Tcl 8.6.
fn proc_alias_link(src: &str, local: &str) -> Option<String> {
    let a = analysed(src);
    a.result
        .global_scope
        .children
        .iter()
        .find(|scope| scope.kind == crate::analyser::types::ScopeKind::Proc)
        .and_then(|scope| scope.variables.get(local))
        .and_then(|v| v.link_target.clone())
}

#[test]
fn logical_alias_source_declarations_keep_typed_targets_and_unknown_obligations() {
    let source = "upvar #0 shared local; puts $local";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert_eq!(
        analysis.global_scope.variables["local"]
            .link_target
            .as_deref(),
        Some("::shared")
    );
    let span = tcl_lexer::Span::new(9, 15);
    let target = analysis
        .original_variable_symbols
        .iter()
        .find(|site| site.span() == span)
        .expect("actual original target occurrence");
    assert!(target.is_declaration());
    assert_eq!(target.original_name_input().bytes(), b"shared");
    assert_eq!(
        target.symbol().checked_c_namespace_key().as_deref(),
        Some("::shared")
    );
    assert_eq!(
        analysis.original_variable_alias_receipts,
        [] as [crate::signature_scan::variable_symbol::OriginalVariableAliasReceipt; 0]
    );
    assert_eq!(
        analysis.original_variable_alias_operands,
        [] as [(
            u32,
            tcl_lexer::Span,
            tcl_lexer::Span,
            crate::registry_invocation::DeclarationVariableAliasPurpose
        ); 0]
    );

    let source = "upvar #0 $unknown local";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert!(
        analysis
            .global_scope
            .variables
            .get("local")
            .is_none_or(|variable| variable.link_target.is_none())
    );
    assert_ne!(
        analysis.original_variable_name_unknowns,
        [] as [tcl_lexer::Span; 0]
    );
    assert_eq!(
        analysis.original_variable_alias_receipts,
        [] as [crate::signature_scan::variable_symbol::OriginalVariableAliasReceipt; 0]
    );
}
