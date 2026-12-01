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

//! Moved from `tcl-compiler/src/analyser/class_hierarchy/original_metadata/source_method_reference.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::class_hierarchy::original_metadata::*;
mod tests {
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::analyser::ClassDef;
    use tcl_compiler::analyser::class_hierarchy::original_metadata::original_instance_metadata_order_for_inventory;
    use tcl_compiler::analyser::class_hierarchy::original_metadata::*;
    use tcl_compiler::analyser::types::MemberSide;
    use tcl_compiler::analyser::types::OriginalSourceMethodMetadata;
    use tcl_compiler::analyser::types::OriginalSourcePropertyMetadata;
    use tcl_compiler::command_binding::OriginalSourceCommandTransitionAdvice;
    use tcl_compiler::registry_invocation::OriginalSourceDefinitionMemberScriptBody;
    use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
    use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
    use tcl_lexer::SourceImage;
    use tcl_lexer::Span;
    use tcl_names::word::SignatureSourceNameKey;
    use tcl_registry::definer::CallableRole;
    use tcl_registry::definer::DefinitionMemberNamePurpose;
    use tcl_registry::definer::MemberEffect;
    use tcl_registry::definer::MemberReceiver;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn readonly_self_selectors_follow_nested_potential_evaluation_bodies() {
        crate::install_surfaces();
        // naming.editor.original-method-candidates
        // docs/design/analysis/name-resolution-proofs/original-method-candidates.md
        // tclsh 8.6.18 / 9.0.4: every body below dispatches `my ping` in the
        // method frame (`get a` reaches `ping` once for each form).
        let mut failures = Vec::new();
        for dialect in ["tcl8.6", "tcl9.0"] {
            for body in [
                "switch -- $k a {my ping $k}",
                "switch -- $k {a {my ping $k}}",
                "if {1} {my ping $k}",
                "if {0} {} elseif {1} {my ping $k}",
                "if {0} {} else {my ping $k}",
                "set i 0; while {$i < 1} {incr i; my ping $k}",
                "for {set i 0} {$i < 1} {incr i} {my ping $k}",
                "foreach i {1} {my ping $k}",
                "catch {my ping $k}",
                "try {my ping $k} finally {}",
                "eval {my ping $k}",
                "switch -glob -- $k {a* {if {1} {catch {my ping $k}}}}",
            ] {
                let source = format!(
                    "oo::class create C {{\n method ping {{k}} {{ return $k }}\n method get {{k}} {{\n  {body}\n }}\n}}\n"
                );
                let analysis = Analyser::new().analyse(&source, dialect);
                let references = original_source_self_method_references(&source, &analysis)
                    .expect("current partial source catalogue");
                let selector = source.rfind("ping $k").unwrap();
                let actual = references
                    .iter()
                    .map(|reference| reference.selector_span().as_range())
                    .collect::<Vec<_>>();
                if actual != std::iter::once(selector..selector + 4).collect::<Vec<_>>() {
                    failures.push(format!("{dialect}: {body}: {actual:?}"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn readonly_self_selectors_refuse_unowned_wrong_context_and_ambiguous_sources() {
        crate::install_surfaces();
        // naming.editor.original-method-candidates
        // docs/design/analysis/name-resolution-proofs/original-method-candidates.md
        for source in [
            "oo::class create C {method ping {} {}; method body {} {ping}}",
            "oo::class create C {method ping {} {}; method body {} {::my ping}}",
            "oo::class create C {method ping {} {}; method body {} {my $unknown}}",
            "oo::class create C {method ping {} {}; method body {} {proc nested {} {my ping}}}",
            "oo::class create C {method ping {} {}}; proc outside {} {my ping}",
            "oo::class create Child {superclass $unknown; method body {} {my ping}}",
            "oo::class create Base {method ping {} {}}; oo::class create Child {superclass Missing; method body {} {my ping}}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6");
            assert!(
                original_source_self_method_references(source, &analysis)
                    .is_none_or(|references| references.is_empty()),
                "{source}"
            );
        }
        let source = "oo::class create C {method ping {} {}; method body {} {my ping}}";
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert_eq!(
            original_source_self_method_references(source, &analysis)
                .unwrap()
                .len(),
            1
        );
        assert!(
            original_source_self_method_references(&source.replace("ping", "pong"), &analysis)
                .is_none()
        );
        let mut missing = analysis.clone();
        missing.resolved_input = None;
        assert!(original_source_self_method_references(source, &missing).is_none());
        let mut foreign = analysis.clone();
        foreign.resolved_input = Analyser::new()
            .analyse("puts foreign", "tcl9.0")
            .resolved_input;
        assert!(original_source_self_method_references(source, &foreign).is_none());
        let mut stale = analysis.clone();
        stale.body_lexer_config.as_mut().unwrap().leading_bom = tcl_lexer::LeadingBom::Skip;
        assert!(original_source_self_method_references(source, &stale).is_none());
        let mut unowned = analysis.clone();
        for class in unowned.all_classes.values_mut() {
            class.name_span = Span::new(0, 0);
        }
        assert_eq!(
            original_source_self_method_references(source, &unowned)
                .unwrap()
                .len(),
            1,
            "report-map corruption cannot alter independently retained original correspondence"
        );
    }

    #[test]
    fn readonly_self_selectors_join_original_property_candidates_without_closing_the_census() {
        crate::install_surfaces();
        let source = "oo::class create C {property size; method body {} {my size}}";
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        let references = original_source_self_property_references(source, &analysis)
            .expect("current partial source catalogue");
        assert_eq!(references.len(), 1);
        assert_eq!(&source[references[0].selector_span().as_range()], "size");
        assert_eq!(
            references[0].property().original_name_input().bytes(),
            b"size"
        );
        assert!(
            references[0].obligations().contains(
                &OriginalSourceSelfPropertyReferenceObligation::PropertyLookupApplicability
            )
        );
        assert!(
            original_source_self_property_references(&source.replace("size", "other"), &analysis)
                .is_none()
        );
        let mut foreign = analysis.clone();
        let input = analysis.resolved_input.as_ref().unwrap();
        let context = input.context_registry();
        let distinct = std::sync::Arc::new(
            context.with_command_store(std::sync::Arc::clone(context.commands())),
        );
        let other_input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            distinct,
            input.lexer_config(),
        );
        assert_ne!(&other_input, input);
        foreign.resolved_input = Some(other_input);
        assert!(original_source_self_property_references(source, &foreign).is_none());
    }

    #[test]
    fn property_reference_census_refuses_foreign_producer_rows() {
        crate::install_surfaces();
        let source = "oo::class create C {property size; method body {} {my size}}";
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        assert_eq!(
            original_source_self_property_references(source, &analysis)
                .unwrap()
                .len(),
            1
        );
        let input = analysis.resolved_input.as_ref().unwrap();
        let nominal = Analyser::new().analyse("puts foreign", "tcl9.0");
        assert_eq!(nominal.resolved_input.as_ref(), Some(input));
        let context = input.context_registry();
        let distinct = std::sync::Arc::new(
            context.with_command_store(std::sync::Arc::clone(context.commands())),
        );
        let other_input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            input.analyser_profile(),
            input.unit_profile(),
            distinct,
            input.lexer_config(),
        );
        assert_ne!(&other_input, input);
        let other = Analyser::new()
            .with_resolved_input(other_input)
            .analyse(source, "tcl9.0");
        let mut foreign_rows = analysis.clone();
        foreign_rows.original_class_metadata = other.original_class_metadata;
        assert!(
            foreign_rows
                .original_class_declarations()
                .next()
                .unwrap()
                .metadata()
                .original_properties
                .declarations()
                .next()
                .is_some()
        );
        assert!(original_source_self_property_references(source, &foreign_rows).is_none());
    }
}

mod original_source_correspondence_tests {
    use tcl_compiler::analyser::class_hierarchy::original_metadata::*;

    use tcl_compiler::analyser::Analyser;
}

mod original_head_correspondence_tests {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::class_hierarchy::original_metadata::*;
    use tcl_compiler::registry_invocation::InvocationWordOrigin;
    use tcl_compiler::registry_invocation::source_structure::OriginalRegistrySource;
}

mod original_head_applicability_tests {
    use tcl_compiler::analyser::class_hierarchy::original_metadata::*;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn readonly_self_reference_requires_the_selected_descriptor_for_original_head() {
        crate::install_surfaces();
        for dialect in ["tcl8.6", "tcl9.0"] {
            // Whole original static words keep their selected spelling. The
            // shared Registry provider, not a consumer prefix test, decides
            // which spellings have the contextual self-dispatch descriptor.
            for (head, expected) in [
                ("my", 1),
                ("{my}", 1),
                ("\"my\"", 1),
                ("::my", 0),
                ("{::my}", 0),
                ("\"::my\"", 0),
            ] {
                let source = format!(
                    "oo::class create C {{method ping {{}} {{}}; method body {{}} {{{head} ping}}}}"
                );
                let analysis = Analyser::new().analyse(&source, dialect);
                let input = analysis.resolved_input.as_ref().unwrap();
                let context = input.borrowed_context_registry();
                let expected_head = if expected == 1 { "my" } else { "::my" };
                let selected = context
                    .context()
                    .resolve_spec(context.commands(), expected_head);
                assert_eq!(selected.is_some(), expected == 1);
                let references = original_source_self_method_references(&source, &analysis)
                    .expect("actual retained partial source catalogue");
                assert_eq!(references.len(), expected, "{dialect}: {source}");
                for reference in references {
                    assert_eq!(reference.selector_input().bytes(), b"ping");
                    assert!(
                        reference.obligations().contains(
                            &OriginalSourceSelfMethodReferenceObligation::MemberBodyEntry
                        )
                    );
                    assert!(reference.obligations().contains(
                        &OriginalSourceSelfMethodReferenceObligation::ObserverApplicability
                    ));
                }
            }
        }
    }
}
