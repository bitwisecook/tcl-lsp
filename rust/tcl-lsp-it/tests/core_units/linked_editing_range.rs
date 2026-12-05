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

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_nav::linked_editing_range::WORD_PATTERN;
use tcl_lexer::{LineIndex, Span, Utf16Col};

#[path = "fixtures/linked_editing_range.rs"]
mod linked_editing_range_fixture;
use linked_editing_range_fixture::linked_editing_ranges;

fn byte_offset_at(index: &LineIndex, source: &str, line: u32, character: u32) -> u32 {
    index.offset_at_utf16(line, Utf16Col::new(character), source)
}

mod tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    fn source_currency_analysis(
        source: &str,
        environment: &str,
        registry: std::sync::Arc<tcl_registry::CommandRegistry>,
    ) -> AnalysisResult {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let input = tcl_model::input::ResolvedAnalysisInput::new(
            profile,
            profile,
            std::sync::Arc::new(
                tcl_registry::model::ingress::resolve_environment(environment)
                    .default_context_registry()
                    .with_command_store(registry),
            ),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );

        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name)
    }

    #[test]
    fn original_logical_linked_edits_require_the_current_whole_source_owner() {
        super::super::install_surfaces();
        // naming.consumer.original-linked-editing
        // docs/design/analysis/name-resolution-proofs/original-linked-editing.md
        let source = "proc p {} {p}";
        let registry = std::sync::Arc::new(tcl_registry::CommandRegistry::build_default());
        let edit =
            |text: &str, analysis: &AnalysisResult| linked_editing_ranges(text, 0, 5, analysis);
        for environment in ["tcl8.4", "tcl8.6"] {
            let analysis = source_currency_analysis(source, environment, registry.clone());
            let current = edit(source, &analysis).expect("actual declaration and recursive call");
            assert_eq!(current.ranges.len(), 2);
            assert!(edit("proc p {} {p}; puts CHANGED", &analysis).is_none());
            let mut stale = analysis.clone();
            let config = stale.body_lexer_config.as_mut().unwrap();
            config.strict_quoting = !config.strict_quoting;
            assert!(edit(source, &stale).is_none());
            let mut missing = analysis.clone();
            missing.resolved_input = None;
            assert!(edit(source, &missing).is_none());
            let donor = source_currency_analysis(source, "tcl9.1", registry.clone());
            let mut foreign = analysis.clone();
            foreign.resolved_input = donor.resolved_input;
            assert!(edit(source, &foreign).is_none());
            let mut unavailable = analysis.clone();
            unavailable.analysis_context_unavailable = Some(tcl_registry::model::OverlayMiss {
                environment: environment.into(),
                overlay: u64::MAX - 404,
            });
            assert!(edit(source, &unavailable).is_none());
            assert_eq!(edit(source, &analysis).unwrap().ranges.len(), 2);
        }
    }

    #[test]
    fn replaced_self_name_does_not_borrow_the_original_proc_links() {
        super::super::install_surfaces();
        let source = "proc p {} {p}\nrename p saved\ninterp alias {} p {} list\nsaved\n";
        let analysis = analyse(source);
        assert!(linked_editing_ranges(source, 0, 12, &analysis).is_none());
        assert!(linked_editing_ranges(source, 0, 5, &analysis).is_none());
    }

    #[test]
    fn linked_edits_select_the_actual_self_head_and_refuse_same_named_data() {
        super::super::install_surfaces();
        let source = "proc recur {} {puts recur; recur}\n";
        let analysis = tcl_diagnostics::analyser::Analyser::new().analyse(source, "tcl");
        let index = LineIndex::new(source);
        let data = source.find("puts recur").unwrap() + "puts ".len();
        let call = source.rfind("recur").unwrap();
        let data = index.position_at_utf16(u32::try_from(data).unwrap(), source);
        let call = index.position_at_utf16(u32::try_from(call).unwrap(), source);
        assert!(
            linked_editing_ranges(source, data.line, data.character.get(), &analysis).is_none()
        );
        let linked = linked_editing_ranges(source, call.line, call.character.get(), &analysis)
            .expect("actual recursive head retains its declaration link");
        assert_eq!(linked.ranges.len(), 2);
    }

    #[test]
    fn returns_none_for_non_proc_word() {
        super::super::install_surfaces();
        let src = "set x 1\nputs $x\n";
        let analysis = analyse(src);
        // Cursor on `puts` — a built-in, not a user proc.
        assert!(linked_editing_ranges(src, 1, 1, &analysis).is_none());
    }

    #[test]
    fn returns_none_for_proc_with_no_self_calls() {
        super::super::install_surfaces();
        let src = "proc greet {name} { return $name }\n";
        let analysis = analyse(src);
        // Cursor on the proc declaration's name.  No self-call
        // inside the body, so the result is `None` (single
        // range can't be linked-edited).
        assert!(linked_editing_ranges(src, 0, 6, &analysis).is_none());
    }

    #[test]
    fn links_recursive_self_call_to_declaration() {
        super::super::install_surfaces();
        let src = concat!(
            "proc factorial {n} {\n",
            "    return [factorial 1]\n",
            "}\n",
        );
        let analysis = analyse(src);
        // Cursor on the declaration name `factorial`.
        let result = linked_editing_ranges(src, 0, 6, &analysis)
            .expect("recursive self-call should link to declaration");
        assert!(
            result.ranges.len() >= 2,
            "expected declaration + recursive call, got {result:?}",
        );
        assert_eq!(result.word_pattern, WORD_PATTERN);
    }

    #[test]
    fn qualified_self_call_links_only_the_name_tail() {
        super::super::install_surfaces();
        // `::greet` self-call must link only its `greet` tail so
        // every linked range covers identical text (`greet`); linking the whole
        // `::greet` would drop the `::` under rename-as-you-type.
        let src = "proc greet {} { ::greet }\n";
        let analysis = analyse(src);
        let result = linked_editing_ranges(src, 0, 6, &analysis)
            .expect("qualified self-call should link its name tail");
        // Every range must have identical width to the 5-char `greet` decl.
        for r in &result.ranges {
            assert_eq!(
                r.end_character - r.start_character,
                5,
                "a linked range covers different-width text than `greet`: {r:?}"
            );
        }
    }

    #[test]
    fn cursor_inside_body_also_links() {
        super::super::install_surfaces();
        let src = concat!(
            "proc factorial {n} {\n",
            "    return [factorial 1]\n",
            "}\n",
        );
        let analysis = analyse(src);
        // Cursor on the `factorial` self-call inside the body
        // (line 1, column 14 — middle of `factorial`).
        let result = linked_editing_ranges(src, 1, 14, &analysis)
            .expect("cursor inside body on the recursive call should link");
        assert!(result.ranges.len() >= 2, "{result:?}");
    }
}

mod original_linked_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    #[test]
    fn original_linked_editing_keeps_qualified_unicode_tail_and_refuses_stale_source() {
        super::super::install_surfaces();
        // Contract: naming.consumer.original-linked-editing
        // (docs/design/analysis/name-resolution-proofs/original-linked-editing.md).
        for dialect in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
            let source = "namespace eval N {proc café {} {::N::café}}\n";
            let analysis = Analyser::new().analyse(source, dialect);
            let cursor = u32::try_from(source.find("café").unwrap()).unwrap();
            let result = linked_editing_ranges(source, 0, cursor, &analysis).expect(dialect);
            assert_eq!(result.ranges.len(), 2, "{dialect}");
            let index = LineIndex::new(source);
            for range in result.ranges {
                let start =
                    super::byte_offset_at(&index, source, range.start_line, range.start_character);
                let end =
                    super::byte_offset_at(&index, source, range.end_line, range.end_character);
                assert_eq!(source.get(start as usize..end as usize), Some("café"));
            }
            assert!(
                linked_editing_ranges(&format!("# changed\n{source}"), 1, cursor, &analysis)
                    .is_none()
            );
        }
    }

    #[test]
    fn original_linked_editing_does_not_mirror_escapes_computed_heads_or_unrelated_body_words() {
        super::super::install_surfaces();
        // Implementation contract: naming.consumer.original-linked-editing
        // docs/design/analysis/name-resolution-proofs/original-linked-editing.md
        for source in [
            "proc p\\u0061 {} {pa}\n",
            "proc pa {} {p\\u0061}\n",
            "proc p {} {set name p; $name}\n",
            "proc p {} {puts p}\n",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            assert!(
                linked_editing_ranges(source, 0, 6, &analysis).is_none(),
                "{source}"
            );
        }
    }
}

mod retained_source_spelling_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    #[test]
    fn logical_linked_spelling_uses_the_actual_header_and_direct_call_after_reports_are_removed() {
        super::super::install_surfaces();
        let source = "namespace eval N {proc café {} {::N::café}}\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        let cursor = u32::try_from(source.find("café").unwrap()).unwrap();
        let index = LineIndex::new(source);
        let position = index.position_at_utf16(cursor, source);
        let result =
            linked_editing_ranges(source, position.line, position.character.get(), &analysis)
                .expect("actual Logical source header and direct original self-call");
        assert_eq!(result.ranges.len(), 2);
        for range in result.ranges {
            let start =
                super::byte_offset_at(&index, source, range.start_line, range.start_character);
            let end = super::byte_offset_at(&index, source, range.end_line, range.end_character);
            assert_eq!(source.get(Span::new(start, end).as_range()), Some("café"));
        }
        assert!(
            linked_editing_ranges(&format!("{source}# changed"), 0, cursor, &analysis).is_none()
        );
    }

    #[test]
    fn linked_spelling_lifts_lone_cr_source_with_the_actual_lsp_line_geometry() {
        super::super::install_surfaces();
        let source = "set z 0;\rproc recur {} {recur}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let linked = linked_editing_ranges(source, 1, 6, &analysis)
            .expect("actual declaration and self-call after a lone CR");
        assert_eq!(linked.ranges.len(), 2);
        let index = LineIndex::new_lsp(source);
        for range in linked.ranges {
            assert_eq!(range.start_line, 1);
            assert_eq!(range.end_line, 1);
            let start =
                super::byte_offset_at(&index, source, range.start_line, range.start_character);
            let end = super::byte_offset_at(&index, source, range.end_line, range.end_character);
            assert_eq!(source.get(Span::new(start, end).as_range()), Some("recur"));
        }
    }

    #[test]
    fn linked_spelling_rejects_surrogate_interior_cursor_and_same_named_data() {
        super::super::install_surfaces();
        let source = "proc p {} {puts p; p}\n# 😀";
        let analysis = Analyser::new().analyse(source, "tcl");
        let index = LineIndex::new(source);
        let data = u32::try_from(source.find("puts p").unwrap() + 5).unwrap();
        let data = index.position_at_utf16(data, source);
        assert!(
            linked_editing_ranges(source, data.line, data.character.get(), &analysis).is_none()
        );
        assert!(linked_editing_ranges(source, 1, 3, &analysis).is_none());
        let call = u32::try_from(source.rfind("; p").unwrap() + 2).unwrap();
        let call = index.position_at_utf16(call, source);
        assert_eq!(
            linked_editing_ranges(source, call.line, call.character.get(), &analysis)
                .unwrap()
                .ranges
                .len(),
            2
        );
    }
}
