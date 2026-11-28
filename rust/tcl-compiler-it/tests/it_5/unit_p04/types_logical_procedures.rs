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

//! Moved from `tcl-compiler/src/analyser/types/logical_procedures.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::*;
mod tests {
    use std::sync::Arc;
    use tcl_compiler::analyser::ResolvedAnalysisInput;
    use tcl_compiler::analyser::types::AnalysisResult;
    use tcl_compiler::analyser::types::ProcDef;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::logical_procedures::*;
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::command_binding::OriginalLogicalProcedureBody;
    use tcl_lexer::LexerConfig;
    use tcl_lexer::SourceImage;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    #[test]
    fn logical_procedure_catalogue_keeps_superseded_original_allocations() {
        crate::install_surfaces();
        let source = "proc p {first} {return $first}; proc p {second} {return $second}; namespace eval N {proc p {third} {return $third}}";
        let mut analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(analysis.all_procs.len(), 2);
        let declarations: Vec<_> = analysis.logical_source_procedure_declarations().collect();
        assert_eq!(declarations.len(), 3);
        assert_eq!(
            declarations
                .iter()
                .map(|row| row.metadata().params[0].name.as_str())
                .collect::<Vec<_>>(),
            ["first", "second", "third"]
        );
        assert!(!Arc::ptr_eq(&declarations[0].body, &declarations[1].body));
        assert_eq!(
            declarations[0].source_candidate_coordinate(),
            declarations[1].source_candidate_coordinate()
        );
        assert_ne!(
            declarations[1].source_candidate_coordinate(),
            declarations[2].source_candidate_coordinate()
        );
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = SourceImage::document(source);
        for (row, body) in
            declarations
                .iter()
                .zip(["return $first", "return $second", "return $third"])
        {
            assert_eq!(
                row.original_body_word(&image, input)
                    .unwrap()
                    .content_span()
                    .ok()
                    .and_then(|span| source.get(span.as_range())),
                Some(body)
            );
            assert!(std::ptr::eq(
                analysis
                    .logical_source_procedure_declaration(row.metadata())
                    .unwrap(),
                *row,
            ));
            assert!(
                analysis
                    .logical_source_procedure_declaration(&row.metadata().clone())
                    .is_none()
            );
        }
        let foreign = Analyser::new().analyse(source, "tcl");
        let foreign_row = foreign
            .logical_source_procedure_declarations()
            .next()
            .unwrap();
        assert!(
            analysis
                .logical_source_procedure_declaration(foreign_row.metadata())
                .is_none()
        );
        analysis.all_procs.clear();
        analysis.original_procedure_metadata.clear();
        let retained: Vec<_> = analysis.logical_source_procedure_declarations().collect();
        assert_eq!(retained.len(), 3);
        for row in retained {
            assert!(
                analysis
                    .logical_source_procedure_declaration(row.metadata())
                    .is_some()
            );
        }
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn logical_procedure_catalogue_withdraws_stale_or_conflicting_headers() {
        crate::install_surfaces();
        let source = "proc p {first} {return $first}; proc p {second} {return $second}";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(analysis.logical_source_procedure_declarations().count(), 2);
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = SourceImage::document(source);
        let row = analysis
            .logical_source_procedure_declarations()
            .next()
            .unwrap();
        assert!(!row.matches_source(&SourceImage::document(&format!("{source} ")), input));
        let mut changed = analysis.clone();
        changed.logical_procedure_declarations[0].metadata.params[0].name = "changed".into();
        assert_eq!(changed.logical_source_procedure_declarations().count(), 1);
        assert_eq!(
            changed
                .logical_source_procedure_declarations()
                .next()
                .unwrap()
                .metadata()
                .params[0]
                .name,
            "second"
        );
        let mut conflict = analysis.clone();
        let mut competing = conflict.logical_procedure_declarations[0].clone();
        competing.metadata.doc = "competing retained metadata".into();
        conflict.logical_procedure_declarations.push(competing);
        assert_eq!(conflict.logical_source_procedure_declarations().count(), 1);
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert_eq!(missing.logical_source_procedure_declarations().count(), 0);
        let mut config = input.lexer_config();
        config.strict_quoting = !config.strict_quoting;
        for changed_input in [
            ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                input.context_registry(),
                config,
            ),
            ResolvedAnalysisInput::new(
                input.analyser_profile(),
                input.unit_profile(),
                tcl_registry::model::ingress::resolve_environment("tcl8.6")
                    .default_context_registry(),
                input.lexer_config(),
            ),
        ] {
            assert!(!row.matches_source(&image, &changed_input));
            let mut stale = analysis.clone();
            stale.resolved_input = Some(changed_input);
            assert_eq!(stale.logical_source_procedure_declarations().count(), 0);
        }
        let mut stale_source = analysis.clone();
        stale_source.command_realm = Analyser::new()
            .analyse(&format!("{source} "), "tcl")
            .retained_command_realm_arc()
            .cloned();
        assert_eq!(
            stale_source.logical_source_procedure_declarations().count(),
            0
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(native.logical_source_procedure_declarations().count(), 0);
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn logical_procedure_card_signature_is_independent_of_presentation_metadata() {
        crate::install_surfaces();
        let source = "proc helper {value} {}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let body = Arc::clone(&analysis.logical_procedure_declarations[0].body);
        assert!(
            analysis
                .logical_source_procedure_declaration_for_body(&body)
                .is_some()
        );
        let mut reporting = analysis.clone();
        reporting
            .all_procs
            .get_mut("::helper")
            .unwrap()
            .params
            .clear();
        assert_eq!(
            reporting
                .logical_source_procedure_declaration_for_body(&body)
                .unwrap()
                .metadata()
                .params[0]
                .name,
            "value"
        );
        let mut changed = analysis.clone();
        changed.logical_procedure_declarations[0].metadata.params[0].name = "other".into();
        assert!(
            changed
                .logical_source_procedure_declaration_for_body(&body)
                .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            missing
                .logical_source_procedure_declaration_for_body(&body)
                .is_none()
        );
    }

    #[test]
    fn logical_procedure_body_geometry_keeps_actual_input_and_original_word() {
        crate::install_surfaces();
        let source = "proc helper {value} {puts \"literal \\} ${value}\"}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let procedure = &analysis.all_procs["::helper"];
        let declaration = analysis
            .logical_source_procedure_declaration(procedure)
            .unwrap();
        let input = analysis.resolved_input.as_ref().unwrap();
        let image = SourceImage::document(source);
        let word = declaration.original_body_word(&image, input).unwrap();
        assert_eq!(
            source.get(word.content_span().unwrap().as_range()),
            Some("puts \"literal \\} ${value}\"")
        );
        assert!(
            declaration
                .original_body_word(&SourceImage::document("changed"), input)
                .is_none()
        );
        let mut config = input.lexer_config();
        config.strict_quoting = !config.strict_quoting;
        let different = ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            input.context_registry(),
            config,
        );
        assert!(declaration.original_body_word(&image, &different).is_none());
    }

    #[test]
    fn logical_procedure_insertions_keep_original_namespace_and_current_header() {
        crate::install_surfaces();
        let source = "namespace eval N {proc helper {arg} {return $arg}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let procedure = &analysis.all_procs["::N::helper"];
        let declaration = analysis
            .logical_source_procedure_declaration(procedure)
            .expect("actual Logical original header");
        let config = analysis.body_lexer_config.unwrap();
        assert_eq!(declaration.name(), Some("helper"));
        assert_eq!(
            declaration.source_word(config).as_deref(),
            Some("::N::helper")
        );
        assert!(
            analysis
                .logical_source_procedure_declaration(&procedure.clone())
                .is_none()
        );
        let mut labels = analysis.clone();
        let procedure = labels.all_procs.get_mut("::N::helper").unwrap();
        procedure.name = "display".into();
        procedure.qualified_name = "::foreign::display".into();
        let declaration = labels
            .logical_source_procedure_declaration(&labels.all_procs["::N::helper"])
            .unwrap();
        assert_eq!(
            declaration.source_word(config).as_deref(),
            Some("::N::helper")
        );
        let mut changed = analysis.clone();
        changed
            .all_procs
            .get_mut("::N::helper")
            .unwrap()
            .params
            .clear();
        assert!(
            changed
                .logical_source_procedure_declaration(&changed.all_procs["::N::helper"])
                .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            missing
                .logical_source_procedure_declaration(&missing.all_procs["::N::helper"])
                .is_none()
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            native
                .logical_source_procedure_declaration(&native.all_procs["::N::helper"])
                .is_none()
        );
    }
    #[test]
    fn logical_procedure_insertions_keep_nominal_name_metadata_without_native_admission() {
        crate::install_surfaces();
        let source = "namespace eval N {proc helper {arg} {return $arg}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_retained_logical_declaration_advice());
        let procedure = &analysis.all_procs["::N::helper"];
        assert!(procedure.source_name.is_some());
        let declaration = analysis
            .logical_source_procedure_declaration(procedure)
            .expect("nominal source name accompanies the genuine Logical header");
        assert_eq!(
            declaration
                .source_word(analysis.body_lexer_config.unwrap())
                .as_deref(),
            Some("::N::helper")
        );
        let mut changed = analysis.clone();
        changed.resolved_input = None;
        assert!(
            changed
                .logical_source_procedure_declaration(&changed.all_procs["::N::helper"])
                .is_none()
        );
    }

    #[test]
    fn logical_procedure_insertions_match_original_fold_extents() {
        crate::install_surfaces();
        for source in [
            "namespace eval N {proc {helper} {arg} {return $arg}}",
            "namespace eval N {proc \"helper\" {arg} {return $arg}}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let procedure = &analysis.all_procs["::N::helper"];
            let declaration = analysis
                .logical_source_procedure_declaration(procedure)
                .expect("original grouped header and body fold geometry");
            assert_eq!(declaration.name(), Some("helper"));
            assert_eq!(
                declaration
                    .source_word(analysis.body_lexer_config.unwrap())
                    .as_deref(),
                Some("::N::helper")
            );
            let mut changed = analysis.clone();
            let procedure = changed.all_procs.get_mut("::N::helper").unwrap();
            procedure.body_span =
                tcl_lexer::Span::new(procedure.body_span.start() + 1, procedure.body_span.end());
            assert!(
                changed
                    .logical_source_procedure_declaration(&changed.all_procs["::N::helper"])
                    .is_none()
            );
        }
    }
    #[test]
    fn logical_body_geometry_accepts_actual_original_records_and_rejects_copies() {
        crate::install_surfaces();
        let source = "proc p {x} {expr {$x + 1}}\np 2";
        let analysis = Analyser::new().analyse(source, "tcl");
        let record = analysis.original_procedure_declarations().next().unwrap();
        let procedure = record.metadata();
        assert!(!std::ptr::eq(
            procedure,
            &raw const analysis.all_procs["::p"]
        ));
        let declaration = analysis
            .logical_source_procedure_declaration(procedure)
            .expect("the actual retained original record shares its Logical body");
        let image = SourceImage::document(source);
        let input = analysis.resolved_input.as_ref().unwrap();
        assert_eq!(
            declaration
                .original_body_word(&image, input)
                .unwrap()
                .content_span()
                .ok()
                .and_then(|span| source.get(span.as_range())),
            Some("expr {$x + 1}")
        );
        assert!(
            analysis
                .logical_source_procedure_declaration(&procedure.clone())
                .is_none()
        );
        let foreign = Analyser::new().analyse(source, "tcl");
        assert!(
            analysis
                .logical_source_procedure_declaration(
                    foreign
                        .original_procedure_declarations()
                        .next()
                        .unwrap()
                        .metadata(),
                )
                .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(
            missing
                .logical_source_procedure_declaration(
                    missing
                        .original_procedure_declarations()
                        .next()
                        .unwrap()
                        .metadata(),
                )
                .is_none()
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            native
                .logical_source_procedure_declaration(
                    native
                        .original_procedure_declarations()
                        .next()
                        .unwrap()
                        .metadata(),
                )
                .is_none()
        );
    }
}

mod empty_body_header_tests {
    use tcl_compiler::analyser::types::*;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    #[test]
    fn logical_procedure_headers_keep_empty_original_body_token_geometry() {
        crate::install_surfaces();
        for (source, key, spelling) in [
            ("proc helper {} {}", "::helper", "::helper"),
            (r#"proc helper {} """#, "::helper", "::helper"),
            (
                "namespace eval N {proc helper {} {}}",
                "::N::helper",
                "::N::helper",
            ),
            (
                r#"namespace eval N {proc {helper} {} ""}"#,
                "::N::helper",
                "::N::helper",
            ),
        ] {
            let analysis = Analyser::new().analyse(source, "tcl");
            let procedure = &analysis.all_procs[key];
            let input = analysis.resolved_input.as_ref().unwrap();
            let image = SourceImage::document(source);
            let header = analysis
                .logical_source_procedure_declaration(procedure)
                .expect("actual empty original procedure body and header");
            let word = header.original_body_word(&image, input).unwrap();
            assert!(word.content_span().unwrap().is_empty());
            assert_eq!(word.group().span, procedure.body_span);
            assert_ne!(
                header.body.scope().scope_body().extent_span(),
                procedure.body_span
            );
            assert_eq!(
                header.source_word(input.lexer_config()).as_deref(),
                Some(spelling)
            );
            assert_eq!(
                header
                    .source_candidate_coordinate()
                    .unwrap()
                    .simple
                    .as_bytes(),
                b"helper"
            );

            let mut changed = analysis.clone();
            let current = changed.all_procs.get_mut(key).unwrap();
            current.body_span =
                tcl_lexer::Span::new(current.body_span.start(), current.body_span.end() + 1);
            assert!(
                changed
                    .logical_source_procedure_declaration(&changed.all_procs[key])
                    .is_none()
            );
            let mut missing = analysis.clone();
            missing.resolved_input = None;
            assert!(
                missing
                    .logical_source_procedure_declaration(&missing.all_procs[key])
                    .is_none()
            );
            let native = Analyser::new().analyse(source, "tcl8.6");
            assert!(
                native
                    .logical_source_procedure_declaration(&native.all_procs[key])
                    .is_none()
            );
        }
    }
}

mod unicode_procedure_insertion_controls {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::types::*;

    #[test]
    fn original_unicode_procedure_coordinate_is_source_data_not_display_label() {
        crate::install_surfaces();
        let source = "namespace eval N {proc café {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let procedure = &analysis.all_procs["::N::café"];
        let declaration = analysis
            .logical_source_procedure_declaration(procedure)
            .unwrap();
        let config = analysis.body_lexer_config.unwrap();
        let word = declaration.source_word(config).unwrap();
        assert!(tcl_syntax::word_rules::lexical_unicode_source_word_matches(
            &word,
            "::N::café",
            config
        ));
        assert!(
            analysis
                .logical_source_procedure_declaration(&procedure.clone())
                .is_none()
        );
        let mut labels = analysis.clone();
        labels
            .all_procs
            .get_mut("::N::café")
            .unwrap()
            .qualified_name = "::foreign::label".into();
        let declaration = labels
            .logical_source_procedure_declaration(&labels.all_procs["::N::café"])
            .unwrap();
        assert_eq!(
            declaration.source_word(config).as_deref(),
            Some(word.as_str())
        );
        let native = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            native
                .logical_source_procedure_declaration(&native.all_procs["::N::café"])
                .is_none()
        );
    }
}
