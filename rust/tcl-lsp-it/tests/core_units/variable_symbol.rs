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

#[path = "variable_symbol/rename_tests.rs"]
mod rename_tests;

mod editor_selection_tests {
    use std::ops::ControlFlow;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_names::variable_symbol::{declaration_spans, hover_text, reference_spans, select};
    #[test]
    fn original_variable_editor_selection_uses_bytes_and_complete_source_currency() {
        super::super::install_surfaces();
        // Implementation contract: naming.editor.original-variable-symbol-selection
        // docs/design/analysis/name-resolution-proofs/editor-original-variable-symbol-selection.md
        let source = r"set ::N::v\uD800 1
set ::N::v\uD801 2
info exists ::N::v\uD800";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let ControlFlow::Break(Some(selected)) = select(source, &analysis, 2, 14) else {
            panic!("an authentic original variable operand is selected");
        };
        assert_eq!(declaration_spans(&analysis, selected.symbol()).len(), 1);
        assert_eq!(
            reference_spans(&analysis, selected.symbol(), false).len(),
            1
        );
        assert_eq!(reference_spans(&analysis, selected.symbol(), true).len(), 2);
        assert!(
            hover_text(&analysis, selected)
                .unwrap()
                .contains("1 declaration(s) and 1 reference(s)")
        );
        assert!(matches!(
            select(&source.replace("exists", "unset "), &analysis, 2, 14),
            ControlFlow::Break(None)
        ));
    }
}

mod navigation_tests {
    use std::ops::ControlFlow;
    use tcl_diagnostics::analyser::Analyser;
    use tcl_ide_names::call_resolution::CallResolution;
    use tcl_ide_names::variable_symbol::{navigation_reference_spans, select};
    use tcl_ide_nav::definition::definition;

    #[test]
    fn logical_navigation_uses_the_current_source_table_without_writable_symbol_permission() {
        super::super::install_surfaces();
        let source = "namespace eval $unknown {set local OWN; puts $local}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.rfind("$local").unwrap() + 1).unwrap();
        assert!(matches!(
            select(source, &analysis, 0, offset),
            ControlFlow::Break(None)
        ));
        assert_eq!(definition(source, 0, offset, &analysis).len(), 1);
        assert!(matches!(
            navigation_reference_spans(
                &(source.to_owned() + " "),
                &analysis,
                (0, offset),
                CallResolution::document_only(),
                true
            ),
            ControlFlow::Break(None)
        ));
    }

    #[test]
    fn logical_root_registry_documentation_supplies_no_navigation_identity() {
        super::super::install_surfaces();
        let source = "puts $auto_path";
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let context = tcl_registry::model::ingress::resolve_known_environment("tcl8.6")
            .unwrap()
            .default_context_registry();
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, "reporting label");
        let cursor = u32::try_from(source.find("auto_path").unwrap() + 1).unwrap();
        assert_eq!(
            definition(source, 0, cursor, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert!(
            matches!(navigation_reference_spans(source, &analysis, (0, cursor), CallResolution::document_only(), true), ControlFlow::Break(Some(spans)) if spans.is_empty())
        );
    }

    #[test]
    fn native_root_registry_documentation_requires_the_original_read_context() {
        super::super::install_surfaces();
        for (source, expected) in [
            ("puts $auto_path", true),
            ("puts $::auto_path", true),
            ("proc p {} {puts $auto_path}", false),
            ("namespace eval ::foo {puts $auto_path}", false),
            ("proc p {} {puts $::auto_path}", true),
            ("namespace eval ::foo {puts $::auto_path}", true),
            ("proc p {} {uplevel $level {puts $auto_path}}", false),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            let cursor = u32::try_from(source.rfind("auto_path").unwrap() + 1).unwrap();
            let card = tcl_ide_assist::hover::hover(source, 0, cursor, &analysis, None);
            assert_eq!(
                card.is_some_and(|card| card.value.contains("special variable")),
                expected,
                "{source}"
            );
        }
    }

    #[test]
    fn logical_navigation_refuses_a_source_reference_without_a_declaration() {
        super::super::install_surfaces();
        let source = "puts $missing";
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.find("$missing").unwrap() + 1).unwrap();
        assert_eq!(
            definition(source, 0, offset, &analysis),
            [] as [tcl_ide_model::positions::LspRange; 0]
        );
        assert!(matches!(
            navigation_reference_spans(
                source,
                &analysis,
                (0, offset),
                CallResolution::document_only(),
                true
            ),
            ControlFlow::Break(None)
        ));
    }

    #[test]
    fn original_alias_navigation_joins_name_templates_without_original_cell_selection() {
        super::super::install_surfaces();
        let source = "proc p {i} {upvar ::n::a($i) data; lappend data value; puts $data}; proc sibling {} {puts $data}";
        for version in tcl_dialect::TclVersion::ALL {
            let analysis = Analyser::new().analyse(source, version.dialect_profile_name());
            let registry = analysis.resolved_input.as_ref().unwrap().context_registry();
            let expected = [
                source.find("::n::a").unwrap(),
                source.find(" data;").unwrap() + 1,
                source.find("data value").unwrap(),
                source.find("$data").unwrap(),
            ];
            for offset in expected.iter().copied().skip(1) {
                let cursor =
                    u32::try_from(offset + usize::from(source.as_bytes()[offset] == b'$')).unwrap();
                let ControlFlow::Break(Some(spans)) = navigation_reference_spans(
                    source,
                    &analysis,
                    (0, cursor),
                    CallResolution::document_only().with_registry(registry.commands().facts()),
                    true,
                ) else {
                    panic!("{}: {offset}", version.dialect_profile_name());
                };
                assert_eq!(
                    spans
                        .iter()
                        .map(|span| usize::try_from(span.start()).unwrap())
                        .collect::<Vec<_>>(),
                    expected
                );
            }
        }
    }

    #[test]
    fn original_navigation_keeps_caller_templates_separate_from_unbound_symbols() {
        super::super::install_surfaces();
        let source = "proc make {n} {upvar 1 $n target; set target 1}\nproc caller {} {make shared; puts $shared}\n";
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        let position =
            u32::try_from(source.lines().nth(1).unwrap().find("$shared").unwrap() + 2).unwrap();
        for (include, expected) in [(true, 2), (false, 1)] {
            let ControlFlow::Break(Some(spans)) = navigation_reference_spans(
                source,
                &analysis,
                (1, position),
                CallResolution::document_only(),
                include,
            ) else {
                panic!("caller reference");
            };
            assert_eq!(spans.len(), expected);
        }
        assert!(matches!(
            navigation_reference_spans(
                &source.replace("target 1", "target 2"),
                &analysis,
                (1, position),
                CallResolution::document_only(),
                true
            ),
            ControlFlow::Break(None)
        ));
    }

    #[test]
    fn logical_navigation_reuses_declared_formal_scope_and_exact_reads() {
        super::super::install_surfaces();
        let source = "proc general {longleft longright} {list $longleft $longright $longleft}";
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::context_for_profile(profile),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        let offset = u32::try_from(source.find("$longleft").unwrap() + 1).unwrap();
        for (include, count) in [(false, 2), (true, 3)] {
            let ControlFlow::Break(Some(spans)) = navigation_reference_spans(
                source,
                &analysis,
                (0, offset),
                CallResolution::document_only(),
                include,
            ) else {
                panic!("formal references");
            };
            assert_eq!(spans.len(), count);
            assert!(
                spans
                    .iter()
                    .all(|span| source.get(span.as_range()) == Some("longleft"))
            );
        }
    }

    #[test]
    fn declaration_navigation_requires_the_original_cursor_symbol_and_current_source() {
        super::super::install_surfaces();
        let source = "set actual 1; set other 2; puts $actual; puts $other";
        let analysis = Analyser::new().analyse(source, "tcl");
        let cursor = u32::try_from(source.find("$actual").unwrap() + 1).unwrap();
        let target = definition(source, 0, cursor, &analysis);
        assert_eq!(target.len(), 1);
        assert_eq!(target[0].start_character, 4);
    }
}
