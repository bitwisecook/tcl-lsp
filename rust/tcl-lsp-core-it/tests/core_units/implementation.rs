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

use tcl_compiler::analyser::AnalysisResult;
use tcl_lexer::LineIndex;
use tcl_lsp_core::definition::LspRange;
use tcl_lsp_core::implementation::*;

mod tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    /// Locate the (line, character) of the first occurrence of
    /// `needle` after byte `from`, for cursor placement in tests.
    fn pos_of(src: &str, needle: &str, occurrence: usize) -> (u32, u32) {
        let mut start = 0;
        for _ in 0..occurrence {
            let idx = src[start..].find(needle).expect("needle not found") + start;
            start = idx + 1;
        }
        let idx = start - 1;
        let prefix = &src[..idx];
        let line = u32::try_from(prefix.matches('\n').count()).unwrap();
        let col = u32::try_from(idx - prefix.rfind('\n').map_or(0, |n| n + 1)).unwrap();
        (line, col)
    }

    #[test]
    fn class_name_returns_direct_subclasses() {
        super::super::install_surfaces();
        let src = "oo::class create Base {}\n\
                   oo::class create Derived {\n\
                   superclass Base\n\
                   }\n\
                   oo::class create Other {}\n";
        let analysis = analyse(src);
        // Cursor on `Base` in its own definition (line 0).
        let (l, c) = pos_of(src, "Base", 1);
        let locs = implementation(src, l, c, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        // The single subclass `Derived`'s name span is on line 1.
        assert_eq!(locs[0].start_line, 1);
    }

    #[test]
    fn unknown_command_argument_cannot_supply_method_implementation_identity() {
        super::super::install_surfaces();
        let src = "oo::class create A {\n\
                   method run {} {}\n\
                   }\n\
                   oo::class create B {\n\
                   method run {} {}\n\
                   }\n\
                   set x [a run]\n";
        let analysis = analyse(src);
        // Cursor on `run` in the top-level call (last occurrence).
        let (l, c) = pos_of(src, "run", 3);
        let locs = implementation(src, l, c, &analysis);
        // The unresolved lowercase command is not an original OO receiver;
        // its same-spelled argument cannot identify either source method.
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn method_inside_class_returns_self_and_descendant_overrides() {
        super::super::install_surfaces();
        let src = "oo::class create Base {\n\
                   method greet {} { return hi }\n\
                   }\n\
                   oo::class create Sub {\n\
                   superclass Base\n\
                   method greet {} { return yo }\n\
                   }\n";
        let analysis = analyse(src);
        // Cursor on `greet` inside Base's method definition (1st occ).
        let (l, c) = pos_of(src, "greet", 1);
        let locs = implementation(src, l, c, &analysis);
        // Base's own def + Sub's override.
        assert_eq!(locs.len(), 2, "{locs:?}");
    }

    #[test]
    fn unknown_word_returns_empty() {
        super::super::install_surfaces();
        let src = "puts hello\n";
        let analysis = analyse(src);
        let (l, c) = pos_of(src, "hello", 1);
        assert_eq!(
            implementation(src, l, c, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }

    /// Two namespaces each define a class named `Shape`, each with its own
    /// subclass.  With the cursor on `::A::Shape`, only `::A`'s subclass is an
    /// implementation — a namespace-blind scan would pool both namespaces'
    /// subclasses together.
    fn two_namespace_shapes() -> &'static str {
        "namespace eval A {\n\
             oo::class create Shape {}\n\
             oo::class create Circle {\n\
                 superclass Shape\n\
             }\n\
         }\n\
         namespace eval B {\n\
             oo::class create Shape {}\n\
             oo::class create Square {\n\
                 superclass Shape\n\
             }\n\
         }\n"
    }

    #[test]
    fn class_in_namespace_returns_only_that_namespaces_subclass() {
        super::super::install_surfaces();
        let src = two_namespace_shapes();
        let analysis = analyse(src);
        // Cursor on the first `Shape` — its declaration inside `::A`.
        let (l, c) = pos_of(src, "Shape", 1);
        let locs = implementation(src, l, c, &analysis);
        // Exactly `::A::Circle` (line 2), not `::B::Square` (line 8).
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 2, "{locs:?}");
    }

    #[test]
    fn other_namespace_class_returns_its_own_subclass() {
        super::super::install_surfaces();
        let src = two_namespace_shapes();
        let analysis = analyse(src);
        // `Shape` occurrences: (1) `::A`'s decl, (2) `::A::Circle`'s
        // `superclass Shape`, (3) `::B`'s decl.  Occurrence 3 is `::B::Shape`.
        let (l, c) = pos_of(src, "Shape", 3);
        let locs = implementation(src, l, c, &analysis);
        // Exactly `::B::Square` (line 8), not `::A::Circle` (line 2).
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 8, "{locs:?}");
    }

    #[test]
    fn namespaced_class_with_no_subclasses_returns_empty() {
        super::super::install_surfaces();
        // A class that no one subclasses yields no implementations — the
        // resolver must not fall back to a same-tail class elsewhere.
        let src = "namespace eval A {\n\
                       oo::class create Widget {}\n\
                   }\n\
                   namespace eval B {\n\
                       oo::class create Widget {}\n\
                       oo::class create Button {\n\
                           superclass Widget\n\
                       }\n\
                   }\n";
        let analysis = analyse(src);
        // Cursor on `::A::Widget`, which nothing subclasses.
        let (l, c) = pos_of(src, "Widget", 1);
        let locs = implementation(src, l, c, &analysis);
        assert!(locs.is_empty(), "{locs:?}");
    }

    #[test]
    fn namespaced_subclass_via_mixin_is_an_implementation() {
        super::super::install_surfaces();
        // The subclass map unions superclass and mixin edges, so a mixin of a
        // namespaced class counts as an implementation the same way a
        // subclass does.
        let src = "namespace eval A {\n\
                       oo::class create Trait {}\n\
                       oo::class create User {\n\
                           mixin Trait\n\
                       }\n\
                   }\n";
        let analysis = analyse(src);
        let (l, c) = pos_of(src, "Trait", 1);
        let locs = implementation(src, l, c, &analysis);
        assert_eq!(locs.len(), 1, "{locs:?}");
        assert_eq!(locs[0].start_line, 2, "{locs:?}");
    }

    #[test]
    fn logical_method_implementations_use_resolved_bare_relations_in_nested_namespace() {
        super::super::install_surfaces();
        for relation in ["superclass", "mixin"] {
            let source = format!(
                "namespace eval Outer {{
namespace eval Inner {{
\
                 oo::class create Base {{method run {{}} {{}}}}
\
                 oo::class create Child {{{relation} Base; method run {{}} {{}}}}
\
                 oo::class create Grandchild {{superclass Child; method run {{}} {{}}}}
\
                 }}
}}
"
            );
            let analysis = Analyser::new().analyse(&source, "tcl");
            let (line, character) = pos_of(&source, "run", 1);
            let locations = implementation(&source, line, character, &analysis);
            assert_eq!(
                locations
                    .iter()
                    .map(|location| location.start_line)
                    .collect::<Vec<_>>(),
                vec![2, 3, 4],
                "{relation}: {locations:?}"
            );
        }
    }

    #[test]
    fn logical_method_implementations_do_not_join_equal_tail_class_owners() {
        super::super::install_surfaces();
        let source = "namespace eval A {
\
            oo::class create Base {method run {} {}}
\
            }
\
            namespace eval B {
\
            oo::class create Base {method run {} {}}
\
            oo::class create Child {superclass Base; method run {} {}}
\
            }
";
        let analysis = Analyser::new().analyse(source, "tcl");
        for (occurrence, expected) in [(1, vec![1]), (2, vec![4, 5])] {
            let (line, character) = pos_of(source, "run", occurrence);
            let locations = implementation(source, line, character, &analysis);
            assert_eq!(
                locations
                    .iter()
                    .map(|location| location.start_line)
                    .collect::<Vec<_>>(),
                expected,
                "{locations:?}"
            );
        }
    }
}

mod original_implementation_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;
    #[test]
    fn original_implementation_uses_opaque_method_identity_and_exact_descendant_relations() {
        super::super::install_surfaces();
        // Implementation contract: naming.consumer.original-type-and-implementation-navigation
        // docs/design/analysis/name-resolution-proofs/original-type-and-implementation-navigation.md
        let source = "oo::class create B {method m\\uD800 {} {}; method m\\uD801 {} {}}\noo::class create C {superclass B; method m\\uD800 {} {}}\noo::class create Other {method m\\uD800 {} {}}\n";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let cursor = u32::try_from(source.find("m\\uD800").unwrap()).unwrap();
        let ranges = implementation(source, 0, cursor, &analysis);
        assert_eq!(ranges.len(), 2, "{ranges:?}");
        assert_eq!(
            ranges
                .iter()
                .map(|range| range.start_line)
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
        let other = u32::try_from(source.find("m\\uD801").unwrap()).unwrap();
        assert_eq!(implementation(source, 0, other, &analysis).len(), 1);
        assert_eq!(
            implementation(&format!("# changed\n{source}"), 1, cursor, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
    #[test]
    fn original_method_implementations_keep_cross_document_owners_and_block_ambiguous_parents() {
        super::super::install_surfaces();
        // Implementation contract: naming.consumer.original-type-and-implementation-navigation
        // docs/design/analysis/name-resolution-proofs/original-type-and-implementation-navigation.md
        let base = r"oo::class create B\uD800 {method m\uD800 {} {}}";
        let child = r"oo::class create C {superclass B\uD800; method m\uD800 {} {}}";
        let unrelated = r"oo::class create Other {method m\uD800 {} {}}";
        let base_analysis = Analyser::new().analyse(base, "tcl8.6");
        let child_analysis = Analyser::new().analyse(child, "tcl8.6");
        let other_analysis = Analyser::new().analyse(unrelated, "tcl8.6");
        let cursor = u32::try_from(base.find(r"m\uD800").unwrap()).unwrap();
        let std::ops::ControlFlow::Break(Some(method)) =
            tcl_lsp_core::method_symbol::local_candidate(base, &base_analysis, 0, cursor)
        else {
            panic!("original method declaration must be selectable");
        };
        let documents = [
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "",
                source: base,
                analysis: &base_analysis,
            },
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "file:///child.tcl",
                source: child,
                analysis: &child_analysis,
            },
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "file:///other.tcl",
                source: unrelated,
                analysis: &other_analysis,
            },
        ];
        let targets = method_implementations_in_inventory(&method, &documents);
        assert_eq!(targets.len(), 2);
        assert_eq!(targets[0].identity.uri(), "");
        assert_eq!(targets[1].identity.uri(), "file:///child.tcl");
        let duplicated = [
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "",
                source: base,
                analysis: &base_analysis,
            },
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "file:///equal-source.tcl",
                source: base,
                analysis: &base_analysis,
            },
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "file:///child.tcl",
                source: child,
                analysis: &child_analysis,
            },
        ];
        let targets = method_implementations_in_inventory(&method, &duplicated);
        assert!(
            targets
                .iter()
                .all(|target| target.identity.uri() != "file:///child.tcl")
        );
        let stale = [
            tcl_lsp_core::original_declaration::OriginalDeclarationDocument {
                uri: "",
                source: "# unrelated source",
                analysis: &base_analysis,
            },
        ];
        assert_eq!(
            method_implementations_in_inventory(&method, &stale),
            [] as [tcl_lsp_core::implementation::OriginalImplementationTarget; 0]
        );
    }
    #[test]
    fn original_class_object_implementation_does_not_borrow_instance_superclass_order() {
        super::super::install_surfaces();
        // Implementation contract: naming.consumer.original-type-and-implementation-navigation
        // docs/design/analysis/name-resolution-proofs/original-type-and-implementation-navigation.md
        let source = "oo::class create B {self method shared {} {}}\noo::class create C {superclass B; self method shared {} {}}\n";
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        let cursor = u32::try_from(source.find("shared").unwrap()).unwrap();
        let ranges = implementation(source, 0, cursor, &analysis);
        assert_eq!(ranges.len(), 1, "{ranges:?}");
        assert_eq!(ranges[0].start_line, 0);
    }
}

mod current_source_implementation_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    #[test]
    fn logical_method_implementation_requires_current_source_and_complete_input() {
        super::super::install_surfaces();
        // The cursor is on the `method run` declaration: a top-level bare
        // `run` is no method call (tclsh 9.0.4: invalid command name "run").
        let source = "oo::class create C {method run {} {}}\nrun";
        let mut analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(implementation(source, 0, 27, &analysis).len(), 1);
        assert_eq!(
            implementation(&format!("{source}\n# changed"), 0, 27, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        let config = analysis.body_lexer_config.unwrap();
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
        assert_eq!(
            implementation(source, 0, 27, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        analysis.body_lexer_config = Some(config);
        let input = analysis.resolved_input.take().unwrap();
        analysis.resolved_input = Some(tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            tcl_registry::model::resolve_environment("tcl8.4").default_context_registry(),
            config,
        ));
        assert_eq!(
            implementation(source, 0, 27, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        analysis.resolved_input = None;
        assert_eq!(
            implementation(source, 0, 27, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
}

mod logical_source_selection_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    fn at(source: &str, offset: usize, analysis: &AnalysisResult) -> Vec<LspRange> {
        let position =
            LineIndex::new_lsp(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
        implementation(source, position.line, position.character.get(), analysis)
    }

    #[test]
    fn logical_implementation_uses_real_member_operand_and_rejects_equal_spelled_data() {
        super::super::install_surfaces();
        let source = "oo::class create Base {method run {} {}}\noo::class create Child {superclass Base; method run {} {}}\nputs run\nrun\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert!(analysis.allows_retained_logical_declaration_advice());
        let locations = at(source, source.find("run").unwrap(), &analysis);
        assert_eq!(
            locations
                .iter()
                .map(|range| range.start_line)
                .collect::<Vec<_>>(),
            vec![0, 1]
        );
        assert_eq!(
            at(source, source.find("puts run").unwrap() + 5, &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        assert_eq!(
            at(source, source.rfind("run").unwrap(), &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }

    #[test]
    fn logical_implementation_keeps_unicode_self_selector_and_exact_source_configuration() {
        super::super::install_surfaces();
        let source = "oo::class create C {method 茶 {} {}; method again {} {my 茶}}";
        let mut analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(at(source, source.rfind('茶').unwrap(), &analysis).len(), 1);
        assert_eq!(
            at(
                &format!("{source}\n# changed"),
                source.rfind('茶').unwrap(),
                &analysis
            ),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
        let config = analysis.body_lexer_config.unwrap();
        analysis.body_lexer_config.as_mut().unwrap().strict_quoting = !config.strict_quoting;
        assert_eq!(
            at(source, source.rfind('茶').unwrap(), &analysis),
            [] as [tcl_lsp_core::definition::LspRange; 0]
        );
    }
    #[test]
    fn logical_implementation_lifts_lone_cr_source_positions() {
        super::super::install_surfaces();
        let source = "set z 0;\roo::class create C {method run {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let locations = at(source, source.find("run").unwrap(), &analysis);
        assert_eq!(locations.len(), 1);
        assert_eq!(locations[0].start_line, 1);
        assert_eq!(locations[0].end_line, 1);
    }
}

mod conditional_source_implementation_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    #[test]
    fn conditional_edges_keep_root_and_genuine_descendant_without_inventing_unknown_parent() {
        super::super::install_surfaces();
        let source = "set ::auto_index(mystery) {source lib.tcl}; oo::class create Base {method run {} {}}\nmystery\noo::class create Child {superclass Base; method run {} {}}\noo::class create Other {superclass $missing; method run {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let at = LineIndex::new_lsp(source)
            .position_at_utf16(u32::try_from(source.find("run").unwrap()).unwrap(), source);
        assert_eq!(
            implementation(source, at.line, at.character.get(), &analysis)
                .iter()
                .map(|range| range.start_line)
                .collect::<Vec<_>>(),
            vec![0, 2]
        );
    }

    #[test]
    fn unrelated_unrepresented_relation_does_not_erase_root_own_member() {
        super::super::install_surfaces();
        let source = "oo::class create Base {method run {} {}}\noo::class create Other {superclass Missing; mystery; method run {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let at = LineIndex::new_lsp(source)
            .position_at_utf16(u32::try_from(source.find("run").unwrap()).unwrap(), source);
        let selected = implementation(source, at.line, at.character.get(), &analysis);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].start_line, 0);
    }
}

mod retained_implementation_applicability_tests {
    use super::*;
    use tcl_compiler::analyser::Analyser;

    #[test]
    fn implementation_reply_keeps_debt_and_revalidates_every_positive_target() {
        super::super::install_surfaces();
        let source = "set ::auto_index(mystery) {source lib.tcl}; oo::class create Base {method run {} {}}\nmystery\noo::class create Child {superclass Base; method run {} {}}\noo::class create Other {superclass $missing}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let at = LineIndex::new_lsp(source)
            .position_at_utf16(u32::try_from(source.find("run").unwrap()).unwrap(), source);
        let advice = logical_implementation_advice(
            "file:///classes.tcl",
            source,
            at.line,
            at.character.get(),
            &analysis,
        )
        .unwrap();
        assert!(advice.has_unresolved_applicability());
        assert_eq!(
            advice
                .possible_source_ranges()
                .iter()
                .map(|range| range.start_line)
                .collect::<Vec<_>>(),
            vec![0, 2]
        );
        assert!(advice.is_current("file:///classes.tcl", source, &analysis));
        assert!(!advice.is_current("file:///other.tcl", source, &analysis));
        assert!(!advice.is_current(
            "file:///classes.tcl",
            &format!("{source}\n# changed"),
            &analysis
        ));
    }
}
