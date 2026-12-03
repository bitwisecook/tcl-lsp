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

//! Moved from `tcl-compiler/src/analyser/diagnostics/security.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

mod original_capture_edit_tests {

    use tcl_compiler::analyser::Analyser;

    use tcl_compiler::analyser::DiagnosticSubject;
    use tcl_core_types::DiagCode;
    use tcl_model::input::ResolvedAnalysisInput;

    fn input() -> ResolvedAnalysisInput {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry(),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        assert!(input.has_logical_source_name_context());
        input
    }

    #[test]
    fn original_captured_advice_keeps_readonly_subjects_without_call_operand_edits() {
        crate::install_surfaces();
        // naming.diagnostic.registry-source-ownership
        // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
        let input = input();
        for (written, captured, code, captured_word) in [
            (
                "catch {return VALUE}",
                "interp alias {} capture {} catch {return VALUE}; capture",
                DiagCode::W302,
                None,
            ),
            (
                "string is booleanx 1",
                "interp alias {} classify {} string is booleanx; classify 1",
                DiagCode::W127,
                Some(("booleanx", tcl_lexer::Span::new(38, 46))),
            ),
            (
                "return -code errro VALUE",
                "interp alias {} fail {} return -code errro; fail VALUE",
                DiagCode::W127,
                Some(("errro", tcl_lexer::Span::new(37, 42))),
            ),
        ] {
            let direct = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(written, "tcl");
            let direct = direct
                .diagnostics
                .iter()
                .find(|finding| finding.code == code)
                .expect(written);
            assert!(
                !direct.fixes.is_empty(),
                "genuine written operand retains existing proposal: {written}"
            );
            let result = Analyser::new()
                .with_resolved_input(input.clone())
                .analyse(captured, "tcl");
            let finding = result
                .diagnostics
                .iter()
                .find(|finding| finding.code == code)
                .expect(captured);
            assert!(
                finding.fixes.is_empty(),
                "capture owns no written operand here: {captured}"
            );
            let Some(DiagnosticSubject::RegistrySource(subject)) = finding.subject() else {
                panic!("original captured source subject")
            };
            assert!(subject.written_argument().is_none());
            if let Some((text, span)) = captured_word {
                assert_eq!(&captured[finding.span.as_range()], text);
                // These original words end at the following semicolon's byte
                // offset; the half-open extent excludes that delimiter.
                assert_eq!(finding.span, span);
            }
        }
    }

    #[test]
    fn original_captured_case_action_is_not_a_written_quoting_operand() {
        crate::install_surfaces();
        // naming.diagnostic.registry-source-ownership
        // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
        let input = input();
        let written = Analyser::new()
            .with_resolved_input(input.clone())
            .analyse("switch -regexp subject literal BODY", "tcl");
        assert!(
            written
                .diagnostics
                .iter()
                .any(|finding| finding.code == DiagCode::W106)
        );
        let captured = Analyser::new().with_resolved_input(input).analyse(
            "interp alias {} choose {} switch -regexp subject literal BODY; choose",
            "tcl",
        );
        assert!(
            !captured
                .diagnostics
                .iter()
                .any(|finding| finding.code == DiagCode::W106)
        );
    }
}

mod original_catch_child_purpose_tests {

    use tcl_compiler::analyser::Analyser;

    use tcl_core_types::DiagCode;
    use tcl_model::input::ResolvedAnalysisInput;

    #[test]
    fn original_catch_child_keeps_bom_teardown_alias_and_complete_parent_guards() {
        crate::install_surfaces();
        // naming.diagnostic.registry-source-ownership
        // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
        // Authored teardown syntax only; no executed cleanup or successful completion is proved.
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let config = tcl_lexer::LexerConfig {
            leading_bom: tcl_lexer::LeadingBom::Skip,
            braced_var: tcl_lexer::BracedVarStyle::FirstClose,
            strict_quoting: true,
            ..tcl_lexer::LexerConfig::for_file_grammar(profile.grammar)
        };
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            tcl_compiler::environment_ingress::resolve_environment("tcl8.6")
                .default_context_registry(),
            config,
        );
        assert!(input.has_logical_source_name_context());
        let source =
            "\u{feff}interp alias {} \u{feff}dispose {} unset\ncatch {\u{feff}dispose gone}";
        let mut analyser = Analyser::new().with_resolved_input(input.clone());
        analyser.result = analyser.analyse(source, "presentation");
        assert!(
            !analyser
                .result
                .diagnostics
                .iter()
                .any(|row| row.code == DiagCode::W302)
        );
        assert_eq!(analyser.result.resolved_input.as_ref(), Some(&input));
        let constructive = source.replace("unset", "list");
        let result = Analyser::new()
            .with_resolved_input(input)
            .analyse(&constructive, "presentation");
        assert!(
            result
                .diagnostics
                .iter()
                .any(|row| row.code == DiagCode::W302)
        );
    }
}

mod original_command_value_prefix_controls {
    use tcl_compiler::analyser::Analyser;
    use tcl_core_types::DiagCode;

    #[test]
    fn qualified_filter_literal_prefix_uses_its_selected_command_descriptor() {
        crate::install_surfaces();
        for value in ["s", "script"] {
            let source = format!("::tcl::dict::filter {{a 1}} {value} {{k v}} {{}}");
            let result = Analyser::new().analyse(&source, "tcl8.6");
            assert!(
                !result
                    .diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.code == DiagCode::W127),
                "{source}"
            );
        }
        let result =
            Analyser::new().analyse("::tcl::dict::filter {a 1} scriptx {k v} {}", "tcl8.6");
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == DiagCode::W127)
        );
    }
}

mod source_credentials;
mod source_crossing;
mod source_paths;
mod source_patterns;
mod source_reparse;
mod source_template;
