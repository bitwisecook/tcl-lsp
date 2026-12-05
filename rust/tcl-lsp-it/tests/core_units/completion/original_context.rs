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

use super::*;
fn items(
    source: &str,
    _cursor: u32,
    line: u32,
    character: u32,
    analysis: &AnalysisResult,
    _partial: &str,
) -> Option<Vec<CompletionItem>> {
    let profile = analysis.resolved_profile()?;
    let result = completions(
        source,
        line,
        character,
        analysis,
        analysis.resolved_registry(),
        None,
        profile,
    );
    (!result.is_empty()).then_some(result)
}
fn logical_analysis(
    source: &str,
    environment: &str,
    store: std::sync::Arc<CommandRegistry>,
) -> AnalysisResult {
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let context = std::sync::Arc::new(
        tcl_registry::model::ingress::static_context_for(environment).with_command_store(store),
    );
    tcl_irules::analyser()
        .with_resolved_input(tcl_model::input::ResolvedAnalysisInput::new(
            profile, profile, context, config,
        ))
        .analyse(source, profile.name)
}
mod selected_argument_gap_tests {
    use super::*;
    #[test]
    fn original_registry_argument_slots_use_selected_separator_and_continuation_grammar() {
        crate::install_surfaces();
        for (gap, expected) in [
            (" ", true),
            ("\r", false),
            (
                " \\
\t", true,
            ),
            ("\n", false),
            ("; ", false),
            (" # comment", false),
        ] {
            let source = format!("string is{gap}");
            let analysis = tcl_irules::analyser().analyse(&source, "tcl8.6");
            let cursor = u32::try_from(source.len()).unwrap();
            let position = tcl_lexer::LineIndex::new(&source).position_at_utf16(cursor, &source);
            let items = completions(
                &source,
                position.line,
                position.character.get(),
                &analysis,
                analysis.resolved_registry(),
                None,
                analysis.resolved_profile().unwrap(),
            );
            assert_eq!(
                items.iter().any(|item| item.label == "alnum"),
                expected,
                "{gap:?}: {items:?}"
            );
        }
    }
}
mod tests {
    use super::*;
    #[test]
    fn original_completion_switches_use_actual_option_surface_and_current_source() {
        crate::install_surfaces();
        // naming.core.original-registry-context-completion
        // docs/design/analysis/name-resolution-proofs/original-registry-context-completion.md
        let store = std::sync::Arc::new(tcl_registry::CommandRegistry::build_default());
        let source = "chan configure stdin -inputm";
        let cursor = u32::try_from(source.len()).unwrap();
        let current = logical_analysis(source, "tcl9.0", store.clone());
        assert!(
            items(source, cursor, 0, cursor, &current, "inputm")
                .unwrap()
                .iter()
                .any(|item| item.label == "-inputmode")
        );
        let old = logical_analysis(source, "tcl8.6", store);
        assert!(
            !items(source, cursor, 0, cursor, &old, "inputm")
                .unwrap_or_default()
                .iter()
                .any(|item| item.label == "-inputmode")
        );
        assert!(
            items(
                "chan configure stdin -inputx",
                cursor,
                0,
                cursor,
                &current,
                "inputm"
            )
            .is_none()
        );
    }
    #[test]
    fn original_context_completion_preserves_actual_handler_and_effective_ordinals() {
        crate::install_surfaces();
        let source = "string is al";
        let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
        let result = items(
            source,
            u32::try_from(source.len()).unwrap(),
            0,
            u32::try_from(source.len()).unwrap(),
            &analysis,
            "al",
        )
        .expect("actual Registry context");
        assert!(result.iter().any(|item| item.label == "alnum"));
        let shadow = "proc string args {}; string is al";
        let analysis = tcl_irules::analyser().analyse(shadow, "tcl8.6");
        assert!(
            items(
                shadow,
                u32::try_from(shadow.len()).unwrap(),
                0,
                u32::try_from(shadow.len()).unwrap(),
                &analysis,
                "al"
            )
            .is_none()
        );
        {
            let source = "interp alias {} classify {} string is\nclassify al";
            let analysis = tcl_irules::analyser().analyse(source, "tcl8.6");
            let cursor = u32::try_from(source.rfind("al").unwrap() + 2).unwrap();
            let (line, character) = if source.contains('\n') {
                (1, 11)
            } else {
                (0, cursor)
            };
            let result = items(source, cursor, line, character, &analysis, "al")
                .unwrap_or_else(|| panic!("no completion for {source:?}"));
            assert!(result.iter().any(|item| item.label == "alnum"), "{source}");
        }
    }
    #[test]
    fn original_context_completion_rejects_stale_owners_and_keeps_hosted_schema() {
        crate::install_surfaces();
        let source = "when HTTP_RE";
        let analysis = tcl_irules::analyser().analyse(source, "f5-irules");
        let result = items(source, 12, 0, 12, &analysis, "HTTP_RE").expect("hosted authored role");
        assert!(result.iter().any(|item| item.label == "HTTP_REQUEST"));
        let blank = "when ";
        let blank_analysis = tcl_irules::analyser().analyse(blank, "f5-irules");
        assert!(
            items(blank, 5, 0, 5, &blank_analysis, "HTTP_RE")
                .unwrap()
                .iter()
                .any(|item| item.label == "HTTP_REQUEST")
        );
        assert!(items("when CLIENT_A", 12, 0, 12, &analysis, "HTTP_RE").is_none());
    }
    #[test]
    fn original_logical_completion_uses_actual_availability_and_captured_ordinals() {
        crate::install_surfaces();
        // naming.core.original-registry-context-completion
        // docs/design/analysis/name-resolution-proofs/original-registry-context-completion.md
        let mut registry = tcl_registry::CommandRegistry::build_default();
        let surface = registry.get("dict").unwrap().surface;
        let subcommands = registry.get("string").unwrap().subcommands;
        registry.insert(tcl_registry::CommandSpec {
            name: "source_classify",
            surface,
            subcommands,
            ..tcl_registry::CommandSpec::DEFAULT
        });
        let store = std::sync::Arc::new(registry);
        for source in [
            "source_classify is al",
            "interp alias {} classify {} source_classify is\nclassify al",
        ] {
            let current = logical_analysis(source, "tcl8.6", store.clone());
            assert!(current.allows_lexical_declaration_advice());
            let cursor = u32::try_from(source.len()).unwrap();
            let (line, column) = if source.contains('\n') {
                (1, 11)
            } else {
                (0, cursor)
            };
            let result = items(source, cursor, line, column, &current, "al").unwrap();
            assert!(result.iter().any(|item| item.label == "alnum"), "{source}");
            let old = logical_analysis(source, "tcl8.4", store.clone());
            assert!(items(source, cursor, line, column, &old, "al").is_none());
        }
        let source = "proc source_classify args {}; source_classify is al";
        let current = logical_analysis(source, "tcl8.6", store);
        assert!(
            items(
                source,
                u32::try_from(source.len()).unwrap(),
                0,
                u32::try_from(source.len()).unwrap(),
                &current,
                "al"
            )
            .is_none()
        );
    }
    #[test]
    fn source_option_value_completion_keeps_selected_options_and_currency() {
        crate::install_surfaces();
        let source = "fconfigure stdout -blocking ";
        let analysis = tcl_irules::analyser().analyse(source, "tcl");
        let cursor = u32::try_from(source.len()).unwrap();
        let result = items(source, cursor, 0, cursor, &analysis, "").unwrap();
        assert!(result.iter().any(|item| item.label == "true"));
        assert!(
            items(
                "fconfigure stderr -blocking ",
                cursor,
                0,
                cursor,
                &analysis,
                ""
            )
            .is_none()
        );
    }
}
