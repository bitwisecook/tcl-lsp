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

//! Moved from `tcl-compiler/src/command_binding/logical_definition.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::ResolvedAnalysisInput;

fn formal_source_input() -> ResolvedAnalysisInput {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = ResolvedAnalysisInput::new(
        profile,
        profile,
        tcl_registry::model::ingress::context_for_profile(profile),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    assert!(input.has_logical_source_name_context());
    assert!(
        tcl_native_model::InvocationDialect::of_profile(profile)
            .authored_name_policy()
            .is_some()
    );
    input
}

#[test]
fn logical_formal_source_geometry_survives_same_labels_and_missing_reports() {
    crate::install_surfaces();
    let input = formal_source_input();
    let context = input.context_registry();
    let registry = context.commands();
    let source = r#"proc p {first {"as" ""} {third value}} {return FIRST}
proc p "other {last default}" {return SECOND}"#;
    let mut analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.analyser_profile().name);
    let declarations = analysis
        .original_procedure_declarations()
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(declarations.len(), 2);
    analysis.all_procs.clear();
    analysis.superseded_procs.clear();
    for (declaration, expected) in declarations
        .iter()
        .zip([vec!["first", "as", "third"], vec!["other", "last"]])
    {
        assert!(
            analysis
                .original_procedure_formals(declaration, registry.facts())
                .is_none()
        );
        let fields = analysis
            .original_procedure_formal_name_sources(declaration, registry.facts())
            .expect("independent actual Logical source recipe");
        assert_eq!(
            fields
                .iter()
                .map(
                    tcl_compiler::signature_scan::formal_parameters::OriginalSourceFormalName::name
                )
                .collect::<Vec<_>>(),
            expected
                .iter()
                .map(|name| name.as_bytes())
                .collect::<Vec<_>>()
        );
        for (field, name) in fields.iter().zip(expected) {
            assert_eq!(&source[field.source_span().unwrap().as_range()], name);
            assert_eq!(field.quoted_marker(), name == "as");
        }
    }
    let mut foreign = tcl_registry::CommandRegistry::build_default();
    let mut added = foreign.get("set").unwrap().clone();
    added.name = "foreign_formal_probe";
    foreign.insert(added);
    assert!(
        analysis
            .original_procedure_formal_name_sources(&declarations[0], foreign.facts())
            .is_none()
    );
    analysis.resolved_input = None;
    assert!(
        analysis
            .original_procedure_formal_name_sources(&declarations[0], registry.facts())
            .is_none()
    );
}

#[test]
fn escaped_logical_formal_parent_keeps_names_without_fabricating_spans() {
    crate::install_surfaces();
    let input = formal_source_input();
    let context = input.context_registry();
    let registry = context.commands();
    let source = r#"proc p "first\x20second" {return VALUE}"#;
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input.clone())
        .analyse(source, input.analyser_profile().name);
    let declaration = analysis.original_procedure_declarations().next().unwrap();
    let fields = analysis
        .original_procedure_formal_name_sources(declaration, registry.facts())
        .unwrap();
    assert_eq!(
        fields
            .iter()
            .map(tcl_compiler::signature_scan::formal_parameters::OriginalSourceFormalName::name)
            .collect::<Vec<_>>(),
        [b"first".as_slice(), b"second".as_slice()]
    );
    assert!(fields.iter().all(|field| field.source_span().is_none()));
    assert!(
        analysis
            .original_procedure_formals(declaration, registry.facts())
            .is_none()
    );
}
