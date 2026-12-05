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
use tcl_ide_nav::type_hierarchy::*;
use tcl_lexer::LineIndex;

mod tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn analyse(source: &str) -> AnalysisResult {
        let mut a = Analyser::new();
        a.analyse(source, "tcl8.6").clone()
    }

    #[test]
    fn prepare_resolves_class_at_cursor() {
        super::super::install_surfaces();
        let src = "oo::class create Greeter {}\n";
        let analysis = analyse(src);
        let items = prepare(src, 0, 18, &analysis);
        assert_eq!(items.len(), 1);
        assert!(items[0].name.contains("Greeter"));
    }

    /// `pos_of` — (line, character) of the `occurrence`-th `needle`.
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
    fn prepare_disambiguates_same_name_across_namespaces() {
        super::super::install_surfaces();
        // `::A::Shape` and `::B::Shape` share a simple name.  The cursor on a
        // bare `Shape` written inside `::A` must prepare `::A::Shape`, not the
        // arbitrary first same-named class a namespace-blind scan would pick.
        let src = "namespace eval A {\n\
                       oo::class create Shape {}\n\
                       oo::class create Circle {\n\
                           superclass Shape\n\
                       }\n\
                   }\n\
                   namespace eval B {\n\
                       oo::class create Shape {}\n\
                   }\n";
        let analysis = analyse(src);
        // Occurrence 2 is `superclass Shape` inside `::A::Circle`.
        let (l, c) = pos_of(src, "Shape", 2);
        let items = prepare(src, l, c, &analysis);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].name, "::A::Shape", "{items:?}");
    }

    #[test]
    fn prepare_of_non_class_word_is_empty() {
        super::super::install_surfaces();
        // A word that names nothing resolvable as a class prepares nothing.
        let src = "oo::class create Shape {}\nputs hello\n";
        let analysis = analyse(src);
        let (l, c) = pos_of(src, "hello", 1);
        assert_eq!(
            prepare(src, l, c, &analysis),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }

    #[test]
    fn subtypes_disambiguate_same_name_across_namespaces() {
        super::super::install_surfaces();
        // Direct subtypes of `::A::Shape` are `::A`'s subclasses only; `::B`'s
        // same-named class and its subclass never leak in.
        let src = "namespace eval A {\n\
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
                   }\n";
        let analysis = analyse(src);
        let sub = subtypes("::A::Shape", src, &analysis);
        let names: Vec<&str> = sub.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["::A::Circle"], "{names:?}");
    }

    #[test]
    fn supertypes_returns_superclasses_and_mixins() {
        super::super::install_surfaces();
        let src = "oo::class create Animal {}\noo::class create Legs {}\noo::class create Dog {\n    superclass Animal\n    mixin Legs\n}\n";
        let analysis = analyse(src);
        let sup = supertypes("::Dog", src, &analysis);
        let names: Vec<&str> = sup.iter().map(|i| i.name.as_str()).collect();
        assert!(names.contains(&"::Animal"), "{names:?}");
        assert!(names.contains(&"::Legs"), "{names:?}");
    }

    #[test]
    fn subtypes_returns_direct_subclasses() {
        super::super::install_surfaces();
        let src = "oo::class create Animal {}\noo::class create Dog {\n    superclass Animal\n}\noo::class create Cat {\n    superclass Animal\n}\n";
        let analysis = analyse(src);
        let sub = subtypes("::Animal", src, &analysis);
        let mut names: Vec<&str> = sub.iter().map(|i| i.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, vec!["::Cat", "::Dog"], "{names:?}");
    }

    #[test]
    fn supertypes_of_unknown_class_is_empty() {
        super::super::install_surfaces();
        let analysis = analyse("oo::class create A {}\n");
        assert_eq!(
            supertypes("::Nope", "oo::class create A {}\n", &analysis),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }

    #[test]
    fn supertypes_resolve_bare_namespaced_base_owner_aware() {
        super::super::install_surfaces();
        // A subclass in `::Ns` names its base bare (`Base`); the base lives at
        // `::Ns::Base`.  Ownerless tail resolution abstains here; the
        // owner-aware resolver links it the way the MRO builder does.
        let src = "namespace eval Ns {\n    oo::class create Base {}\n    oo::class create Sub {\n        superclass Base\n    }\n}\n";
        let analysis = analyse(src);
        let sup = supertypes("::Ns::Sub", src, &analysis);
        let names: Vec<&str> = sup.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["::Ns::Base"], "{names:?}");
    }

    #[test]
    fn supertypes_never_lists_the_class_itself() {
        super::super::install_surfaces();
        // A class whose own tail collides with a bare superclass name must not
        // be reported as its own supertype.
        let src = "oo::class create Base {}\noo::class create Derived {\n    superclass Base\n}\n";
        let analysis = analyse(src);
        for name in supertypes("::Derived", src, &analysis) {
            assert_ne!(name.name, "::Derived", "self-supertype leaked");
        }
    }
}

mod original_hierarchy_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn cleared(source: &str) -> AnalysisResult {
        Analyser::new().analyse(source, "tcl8.6")
    }

    #[test]
    fn original_hierarchy_uses_exact_opaque_relations_and_current_source_identity() {
        super::super::install_surfaces();
        // Contract: naming.consumer.original-type-hierarchy
        // (docs/design/analysis/name-resolution-proofs/original-type-hierarchy.md).
        let source = "oo::class create B\\uD800 {}\noo::class create B\\uD801 {}\noo::class create C {superclass B\\uD800; mixin B\\uD801}\n";
        let analysis = cleared(source);
        let items = prepare_for_document("file:///classes.tcl", source, 2, 17, &analysis);
        assert_eq!(items.len(), 1);
        let identity = items[0].original_declaration.as_ref().unwrap();
        let documents = [OriginalHierarchyDocument {
            uri: "file:///classes.tcl",
            source,
            analysis: &analysis,
        }];
        let parents = related_from_inventory(identity, &documents, false);
        assert_eq!(parents.len(), 2);
        assert_ne!(parents[0].name, parents[1].name);
        assert_eq!(
            parents
                .iter()
                .map(|item| item
                    .original_declaration
                    .as_ref()
                    .unwrap()
                    .input()
                    .unwrap()
                    .bytes())
                .collect::<Vec<_>>(),
            vec![b"B\xed\xa0\x80".as_slice(), b"B\xed\xa0\x81".as_slice()]
        );
        let changed = format!("# changed\n{source}");
        assert_eq!(
            related_from_inventory(
                identity,
                &[OriginalHierarchyDocument {
                    uri: "file:///classes.tcl",
                    source: &changed,
                    analysis: &analysis
                }],
                false
            ),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
        let mut without_config = analysis.clone();
        without_config.body_lexer_config = None;
        assert_eq!(
            prepare_for_document("file:///classes.tcl", source, 2, 17, &without_config),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }

    #[test]
    fn original_hierarchy_preserves_document_owners_and_refuses_duplicate_providers() {
        super::super::install_surfaces();
        // Implementation contract: naming.consumer.original-type-hierarchy
        // docs/design/analysis/name-resolution-proofs/original-type-hierarchy.md
        let base_source = "oo::class create Base {}\n";
        let child_source = "oo::class create Child {superclass Base}\n";
        let base = cleared(base_source);
        let child = cleared(child_source);
        let item = prepare_for_document("file:///child.tcl", child_source, 0, 18, &child).remove(0);
        let identity = item.original_declaration.as_ref().unwrap();
        let documents = [
            OriginalHierarchyDocument {
                uri: "file:///base.tcl",
                source: base_source,
                analysis: &base,
            },
            OriginalHierarchyDocument {
                uri: "file:///child.tcl",
                source: child_source,
                analysis: &child,
            },
        ];
        let parents = related_from_inventory(identity, &documents, false);
        assert_eq!(parents.len(), 1);
        let base_identity = parents[0].original_declaration.as_ref().unwrap();
        assert_eq!(base_identity.uri(), "file:///base.tcl");
        assert_eq!(
            related_from_inventory(base_identity, &documents, true)[0]
                .original_declaration
                .as_ref()
                .unwrap()
                .uri(),
            "file:///child.tcl"
        );
        let duplicates = [
            OriginalHierarchyDocument {
                uri: "file:///base.tcl",
                source: base_source,
                analysis: &base,
            },
            OriginalHierarchyDocument {
                uri: "file:///copy.tcl",
                source: base_source,
                analysis: &base,
            },
            OriginalHierarchyDocument {
                uri: "file:///child.tcl",
                source: child_source,
                analysis: &child,
            },
        ];
        assert_eq!(
            related_from_inventory(identity, &duplicates, false),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }

    #[test]
    fn original_hierarchy_earlier_nonclass_headers_block_later_class_candidates() {
        super::super::install_surfaces();
        // Implementation contract: naming.consumer.original-type-hierarchy
        // docs/design/analysis/name-resolution-proofs/original-type-hierarchy.md
        let source = "oo::class create Base {}\nnamespace eval N {proc Base {} {}; oo::class create Child {superclass Base}}\n";
        let analysis = cleared(source);
        let point = source.find("Child").unwrap();
        let position =
            LineIndex::new_lsp(source).position_at_utf16(u32::try_from(point).unwrap(), source);
        let item = prepare_for_document(
            "file:///classes.tcl",
            source,
            position.line,
            position.character.get(),
            &analysis,
        )
        .remove(0);
        let identity = item.original_declaration.unwrap();
        assert_eq!(
            related_from_inventory(
                &identity,
                &[OriginalHierarchyDocument {
                    uri: "file:///classes.tcl",
                    source,
                    analysis: &analysis
                }],
                false
            ),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }
}

mod logical_source_selection_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn at(source: &str, offset: usize, analysis: &AnalysisResult) -> Vec<TypeHierarchyItem> {
        let position =
            LineIndex::new_lsp(source).position_at_utf16(u32::try_from(offset).unwrap(), source);
        prepare(source, position.line, position.character.get(), analysis)
    }

    #[test]
    fn logical_hierarchy_joins_actual_source_operands_and_coordinates_not_report_names() {
        super::super::install_surfaces();
        let source = "namespace eval N {\noo::class create Base {}\noo::class create Child {superclass Base}\n}\nputs Base\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        let selected = at(
            source,
            source.rfind("superclass Base").unwrap() + 11,
            &analysis,
        );
        assert_eq!(
            selected
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["::N::Base"]
        );
        assert_eq!(
            at(source, source.rfind("puts Base").unwrap() + 5, &analysis),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
        let parents = supertypes("::N::Child", source, &analysis);
        assert_eq!(
            parents
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["::N::Base"]
        );
        assert_eq!(
            prepare(source, u32::MAX, 0, &analysis),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }

    #[test]
    fn logical_hierarchy_withholds_dynamic_or_unrepresented_relation_coverage() {
        super::super::install_surfaces();
        for body in [
            "superclass $target",
            "superclass Missing",
            "superclass Base; mystery",
        ] {
            let source = format!("oo::class create Base {{}}\noo::class create Child {{{body}}}\n");
            let analysis = Analyser::new().analyse(&source, "tcl");
            assert!(
                supertypes("::Child", &source, &analysis).is_empty(),
                "{body}"
            );
        }
        // tclsh 8.6.18/9.1.0: Base does not refer to an object.
        let source = "proc Base {} {}\noo::class create Child {superclass Base}\n";
        let analysis = Analyser::new().analyse(source, "tcl");
        assert_eq!(
            supertypes("::Child", source, &analysis),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }
    #[test]
    fn logical_hierarchy_lifts_lone_cr_source_positions() {
        super::super::install_surfaces();
        let source = "set z 0;\roo::class create C {method run {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let selected = at(source, source.find("create C").unwrap() + 7, &analysis);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].selection_range.start_line, 1);
        assert_eq!(selected[0].range.start_line, 1);
        assert_eq!(selected[0].range.end_line, 1);
    }
}

mod original_lsp_geometry_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    #[test]
    fn original_hierarchy_lifts_lone_cr_source_positions() {
        super::super::install_surfaces();
        let source = "set z 0;\roo::class create C {method run {} {}}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        let offset = u32::try_from(source.find("create C").unwrap() + 7).unwrap();
        let position = LineIndex::new_lsp(source).position_at_utf16(offset, source);
        let selected = prepare_for_document(
            "file:///classes.tcl",
            source,
            position.line,
            position.character.get(),
            &analysis,
        );
        assert_eq!(selected.len(), 1);
        assert!(selected[0].original_declaration.is_some());
        assert_eq!(selected[0].selection_range.start_line, 1);
        assert_eq!(selected[0].range.start_line, 1);
        assert_eq!(selected[0].range.end_line, 1);
    }
}

mod logical_workspace_hierarchy_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn selected(
        uri: &str,
        source: &str,
        needle: &str,
        analysis: &AnalysisResult,
    ) -> LogicalHierarchyClass {
        let offset = u32::try_from(source.find(needle).unwrap()).unwrap();
        let position = LineIndex::new_lsp(source).position_at_utf16(offset, source);
        prepare_for_document(
            uri,
            source,
            position.line,
            position.character.get(),
            analysis,
        )
        .remove(0)
        .logical_declaration
        .unwrap()
    }

    #[test]
    fn logical_workspace_hierarchy_preserves_real_uris_and_namespace_relation_operands() {
        super::super::install_surfaces();
        let base_source = "namespace eval N {oo::class create Base {}}";
        let child_source = "namespace eval N {oo::class create Child {superclass Base}}";
        let base = Analyser::new().analyse(base_source, "tcl");
        let child = Analyser::new().analyse(child_source, "tcl");
        let root = selected("file:///child.tcl", child_source, "Child", &child);
        let documents = [
            OriginalHierarchyDocument {
                uri: "file:///base.tcl",
                source: base_source,
                analysis: &base,
            },
            OriginalHierarchyDocument {
                uri: "file:///child.tcl",
                source: child_source,
                analysis: &child,
            },
        ];
        let parents = related_logical_from_inventory(&root, &documents, false).unwrap();
        assert_eq!(parents.possible_source_items().len(), 1);
        assert_eq!(parents.possible_source_items()[0].name, "::N::Base");
        let identity = parents.possible_source_items()[0]
            .logical_declaration
            .as_ref()
            .unwrap();
        assert_eq!(identity.uri(), "file:///base.tcl");
        assert!(
            parents.possible_source_items()[0]
                .original_declaration
                .is_none()
        );
        let children = related_logical_from_inventory(identity, &documents, true).unwrap();
        assert_eq!(children.possible_source_items().len(), 1);
        assert_eq!(
            children.possible_source_items()[0]
                .logical_declaration
                .as_ref()
                .unwrap()
                .uri(),
            "file:///child.tcl"
        );
    }

    #[test]
    fn logical_workspace_hierarchy_retains_duplicate_candidates_and_missing_target_debt() {
        super::super::install_surfaces();
        let base_source = "oo::class create Base {}";
        let child_source = "oo::class create Child {superclass Base Missing}";
        let base = Analyser::new().analyse(base_source, "tcl");
        let child = Analyser::new().analyse(child_source, "tcl");
        let root = selected("file:///child.tcl", child_source, "Child", &child);
        let documents = [
            OriginalHierarchyDocument {
                uri: "file:///a.tcl",
                source: base_source,
                analysis: &base,
            },
            OriginalHierarchyDocument {
                uri: "file:///b.tcl",
                source: base_source,
                analysis: &base,
            },
            OriginalHierarchyDocument {
                uri: "file:///child.tcl",
                source: child_source,
                analysis: &child,
            },
        ];
        let parents = related_logical_from_inventory(&root, &documents, false).unwrap();
        assert!(parents.has_unresolved_applicability());
        assert_eq!(parents.possible_source_items().len(), 2);
        assert_ne!(
            parents.possible_source_items()[0]
                .logical_declaration
                .as_ref()
                .unwrap()
                .uri(),
            parents.possible_source_items()[1]
                .logical_declaration
                .as_ref()
                .unwrap()
                .uri()
        );
        assert!(!root.is_current("file:///other.tcl", child_source, &child));
    }

    #[test]
    fn logical_workspace_hierarchy_uses_authored_slot_operations_and_preserves_local_occupants() {
        super::super::install_surfaces();
        let declarations = "oo::class create Base {}; oo::class create Other {}";
        let source = "oo::class create Child {superclass Base; superclass Other}";
        let provider = Analyser::new().analyse(declarations, "tcl");
        let child = Analyser::new().analyse(source, "tcl");
        let root = selected("file:///child.tcl", source, "Child", &child);
        let documents = [
            OriginalHierarchyDocument {
                uri: "file:///base.tcl",
                source: declarations,
                analysis: &provider,
            },
            OriginalHierarchyDocument {
                uri: "file:///child.tcl",
                source,
                analysis: &child,
            },
        ];
        let parents = related_logical_from_inventory(&root, &documents, false).unwrap();
        assert_eq!(
            parents
                .possible_source_items()
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            vec!["::Other"]
        );
        let occupied = "proc Base {} {}; oo::class create Child {superclass Base}";
        let occupied_analysis = Analyser::new().analyse(occupied, "tcl");
        let root = selected("file:///child.tcl", occupied, "Child", &occupied_analysis);
        let documents = [
            documents[0],
            OriginalHierarchyDocument {
                uri: "file:///child.tcl",
                source: occupied,
                analysis: &occupied_analysis,
            },
        ];
        assert!(related_logical_from_inventory(&root, &documents, false).is_none());
    }

    #[test]
    fn logical_workspace_hierarchy_wire_does_not_accept_labels_foreign_owner_or_stale_input() {
        super::super::install_surfaces();
        let source = "oo::class create Child {superclass Base}";
        let mut analysis = Analyser::new().analyse(source, "tcl");
        let root = selected("file:///child.tcl", source, "Child", &analysis);
        let mut registry =
            tcl_ide_nav::declaration_registry::OriginalDeclarationRegistry::default();
        let handle = registry.issue_logical_class(root.clone()).unwrap();
        assert_eq!(
            registry.resolve_logical_class(handle, root.uri(), source, &analysis),
            Some(root.clone())
        );
        assert!(
            registry
                .resolve(handle, root.uri(), source, &analysis)
                .is_none()
        );
        assert!(
            registry
                .resolve_logical_class(handle, "file:///other.tcl", source, &analysis)
                .is_none()
        );
        assert!(
            registry
                .resolve_logical_class(
                    handle,
                    root.uri(),
                    &format!("{source}\n# changed"),
                    &analysis
                )
                .is_none()
        );
        analysis.resolved_input = None;
        assert!(
            registry
                .resolve_logical_class(handle, root.uri(), source, &analysis)
                .is_none()
        );
    }
}

mod retained_hierarchy_applicability_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    #[test]
    fn prepared_operand_identity_keeps_debt_and_revalidates_both_current_snapshots() {
        super::super::install_surfaces();
        let source = "set ::auto_index(mystery) {source lib.tcl}; oo::class create Base {}; mystery; oo::class create Child {superclass Base}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let at = LineIndex::new_lsp(source).position_at_utf16(
            u32::try_from(source.rfind("Base").unwrap()).unwrap(),
            source,
        );
        let advice = prepare_logical_advice_for_document(
            "file:///classes.tcl",
            source,
            at.line,
            at.character.get(),
            &analysis,
        )
        .unwrap();
        assert!(advice.has_unresolved_applicability());
        let identity = advice.possible_source_items()[0]
            .logical_declaration
            .as_ref()
            .unwrap();
        assert!(identity.has_unresolved_applicability());
        assert!(identity.is_current("file:///classes.tcl", source, &analysis));
        assert!(!identity.is_current("file:///different.tcl", source, &analysis));
        assert!(!identity.is_current(
            "file:///classes.tcl",
            &format!("{source}\n# changed"),
            &analysis
        ));
    }
}

mod conditional_public_tests {
    use super::*;
    use tcl_diagnostics::analyser::Analyser;

    fn at(source: &str, needle: &str, analysis: &AnalysisResult) -> Vec<TypeHierarchyItem> {
        let offset = u32::try_from(source.rfind(needle).unwrap()).unwrap();
        let point = LineIndex::new_lsp(source).position_at_utf16(offset, source);
        prepare(source, point.line, point.character.get(), analysis)
    }

    #[test]
    fn conditional_relation_operand_keeps_namespace_and_original_labels_with_prefix_debt() {
        super::super::install_surfaces();
        let source = "set ::auto_index(mystery) {source lib.tcl}; namespace eval N {oo::class create Base {}; mystery; oo::class create Child {superclass Base}}\nputs Base";
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.find("superclass Base").unwrap() + 11).unwrap();
        let point = LineIndex::new_lsp(source).position_at_utf16(offset, source);
        let advice = prepare_logical_advice_for_document(
            "file:///classes.tcl",
            source,
            point.line,
            point.character.get(),
            &analysis,
        )
        .unwrap();
        assert!(advice.has_unresolved_applicability());
        assert!(
            advice
                .possible_source_items()
                .iter()
                .any(|item| item.name == "::N::Base")
        );
        assert_eq!(
            at(source, "Base", &analysis),
            [] as [tcl_ide_nav::type_hierarchy::TypeHierarchyItem; 0]
        );
    }

    #[test]
    fn conditional_relation_selection_withholds_dynamic_body_and_changed_owner() {
        super::super::install_surfaces();
        for body in [
            "superclass $target",
            "superclass Missing",
            "superclass Base; mystery",
        ] {
            let source = format!(
                "set ::auto_index(mystery) {{source lib.tcl}}; oo::class create Base {{}}\nmystery\noo::class create Child {{{body}}}"
            );
            let analysis = Analyser::new().analyse(&source, "tcl");
            let offset = source.find("superclass ").unwrap() + 11;
            let point = LineIndex::new_lsp(&source)
                .position_at_utf16(u32::try_from(offset).unwrap(), &source);
            assert!(
                prepare(&source, point.line, point.character.get(), &analysis).is_empty(),
                "{body}"
            );
        }
    }

    #[test]
    fn ordinary_relation_keeps_original_operand_and_rejects_changed_receiver() {
        super::super::install_surfaces();
        let source = "oo::class create Base {}; oo::class create Child {superclass Base}";
        let analysis = Analyser::new().analyse(source, "tcl");
        let offset = u32::try_from(source.rfind("Base").unwrap()).unwrap();
        let point = LineIndex::new_lsp(source).position_at_utf16(offset, source);
        let advice = prepare_logical_advice_for_document(
            "file:///classes.tcl",
            source,
            point.line,
            point.character.get(),
            &analysis,
        )
        .unwrap();
        assert!(!advice.has_unresolved_applicability());
        let identity = advice.possible_source_items()[0]
            .logical_declaration
            .as_ref()
            .unwrap();
        assert!(identity.is_current("file:///classes.tcl", source, &analysis));
        assert!(!identity.is_current("file:///classes.tcl", &format!("{source} "), &analysis));
    }
}
