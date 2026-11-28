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

use crate::analyser::Analyser;

#[test]
fn c_source_class_query_preserves_independently_completed_world() {
    use crate::registry_invocation::source_structure::source_class_declaration_at;
    let source =
        "namespace eval outer {namespace eval inner {oo::class create Widget {method m {} {}}}}";
    let offset = u32::try_from(source.find("oo::class").unwrap()).unwrap();
    for dialect in ["tcl8.6", "tcl9.0"] {
        let analysis = Analyser::new().analyse(source, dialect);
        assert!(!analysis.allows_lexical_declaration_advice());
        let completed = analysis
            .original_completed_command_world()
            .cloned()
            .expect("independently retained closed Normal source root before the query");
        let declaration = source_class_declaration_at(source, &analysis, offset)
            .expect("genuine original namespace-body class declaration");
        assert_eq!(
            declaration
                .source_class(&analysis)
                .unwrap()
                .metadata()
                .qualified_name,
            "::outer::inner::Widget"
        );
        assert!(declaration.factory.c_source_body.is_some());
        assert!(declaration.factory.logical_source_input().is_none());
        assert_eq!(
            analysis.original_completed_command_world(),
            Some(&completed)
        );
    }
}

#[test]
fn c_source_namespace_class_after_unentered_definition_body_keeps_unknown_mutation() {
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    // A definition body that runs an ordinary command leaves the
    // unresolved-command uncertainty: the later relative factory head in
    // the same namespace is still a source class, with that obligation.
    // `uplevel 1 {namespace path ::P}` in the body reaches the caller
    // frame, where a `::P::oo::class` would then answer the later
    // `oo::class`. A body that only declares members publishes its class
    // and nothing else, so the later head carries no such obligation.
    // tclsh 8.6.18 and 9.0.4 run both sources to completion, and
    // `info commands ::outer::*` answers `::outer::A ::outer::B`.
    use super::super::SourceCommandTransitionObligation;
    use crate::registry_invocation::source_structure::source_class_declaration_at;
    for (body, unknown_mutation) in [
        ("method m {} {}", false),
        ("uplevel 1 {namespace path ::P}", true),
    ] {
        let source = format!(
            "namespace eval ::P {{}}\nnamespace eval outer {{oo::class create A {{{body}}}; \
                 oo::class create B {{}}}}\n"
        );
        let offset = u32::try_from(source.rfind("oo::class create").unwrap()).unwrap();
        for dialect in ["tcl8.6", "tcl9.0"] {
            let analysis = Analyser::new().analyse(&source, dialect);
            let declaration = source_class_declaration_at(&source, &analysis, offset)
                .unwrap_or_else(|| panic!("{dialect}: {source}"));
            assert_eq!(
                declaration
                    .source_class(&analysis)
                    .expect("canonical source class card")
                    .metadata()
                    .qualified_name,
                "::outer::B",
                "{dialect}: {source}"
            );
            assert_eq!(
                declaration
                    .factory
                    .obligations()
                    .contains(&SourceCommandTransitionObligation::UnknownEarlierMutation),
                unknown_mutation,
                "{dialect}: {source}"
            );
        }
    }
}

#[test]
fn c_source_namespace_class_declarations_retain_original_body_and_conditional_scope() {
    // naming.source.original-class-constructor-call
    // docs/design/analysis/name-resolution-proofs/source-original-class-constructor-call.md
    use super::super::SourceCommandTransitionObligation;
    use crate::registry_invocation::source_structure::source_class_declaration_at;
    let source =
        "namespace eval outer {namespace eval inner {oo::class create Widget {method m {} {}}}}";
    let offset = u32::try_from(source.find("oo::class").unwrap()).unwrap();
    for dialect in ["tcl8.6", "tcl9.0"] {
        let analysis = Analyser::new().analyse(source, dialect);
        assert!(!analysis.allows_lexical_declaration_advice());
        // tclsh 8.6.18 / 9.0.4 / 9.1.0 complete this script with code 0
        // and one fixed command world (`::outer::inner::Widget` added,
        // nothing removed), so the completed world is present.
        assert!(analysis.original_completed_command_world().is_some());
        let declaration = source_class_declaration_at(source, &analysis, offset)
            .expect("original namespace-body class declaration");
        let class = declaration
            .source_class(&analysis)
            .expect("canonical source class card");
        assert_eq!(class.metadata().qualified_name, "::outer::inner::Widget");
        assert!(class.metadata().methods.contains_key("m"));
        assert!(declaration.factory.c_source_body.is_some());
        assert!(declaration.factory.logical_source_input().is_none());
        for obligation in [
            SourceCommandTransitionObligation::ConditionalCNamespaceApplicability,
            SourceCommandTransitionObligation::ConditionalCBodyApplicability,
            SourceCommandTransitionObligation::RegisteredFactoryApplicability,
        ] {
            assert!(declaration.factory.obligations().contains(&obligation));
        }
        assert!(
            source_class_declaration_at(&source.replace("Widget", "Gadget"), &analysis, offset)
                .is_none()
        );
        let mut foreign = analysis.clone();
        foreign.resolved_input = Analyser::new()
            .analyse("puts foreign", "tcl9.1")
            .resolved_input;
        assert!(source_class_declaration_at(source, &foreign, offset).is_none());
    }
    for source in [
        "namespace eval $unknown {oo::class create Widget {}}",
        "namespace eval outer {proc ::oo::class args {}; oo::class create Widget {}}",
    ] {
        let offset = u32::try_from(source.rfind("oo::class create").unwrap()).unwrap();
        let analysis = Analyser::new().analyse(source, "tcl8.6");
        assert!(
            source_class_declaration_at(source, &analysis, offset).is_none(),
            "{source}"
        );
    }
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let (_owner, entry) = crate::environment_ingress::captured_native_entry_with_owner(profile);
    let analysis = Analyser::new()
        .with_source_analysis_entry(std::sync::Arc::new(
            crate::command_binding::SourceAnalysisEntry {
                native_entry: Some(std::sync::Arc::new(entry)),
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: crate::environment_ingress::authoring_native_compilation(),
                ..Default::default()
            },
        ))
        .analyse(source, profile.name);
    assert!(
        source_class_declaration_at(source, &analysis, offset).is_none(),
        "closed Native baseline cannot borrow conditional source-body ownership"
    );
}

#[test]
fn logical_class_facet_retains_a_same_purpose_occupied_target_refusal() {
    use super::*;
    use crate::registry_invocation::source_structure::{
        OriginalRegistrySource, source_registry_words_at,
    };
    let source = "oo::class create C {}";
    let analysis = Analyser::new().analyse(source, "tcl");
    let words = source_registry_words_at(source, &analysis, 0).unwrap();
    let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
        panic!("actual Logical schema");
    };
    let input = analysis.resolved_input.as_ref().unwrap();
    let context = input.context_registry();
    let policy = AdviceNamingPolicy::Logical(input.clone());
    let owner = AdviceInvocationContext {
        origin: &advice.site.source,
        context: &context,
        config: advice.config,
        dialect: advice.dialect,
        policy: &policy,
        query: None,
    };
    let mut graph = AdviceGraph::new(&context, &policy, advice.dialect).unwrap();
    let mut tape = OriginalSourceTransitionAdviceTape::default();
    let invocation = AdviceInvocation {
        native: advice.original_words(),
        head: &advice.head,
        arguments: &advice.arguments,
        lineage: &advice.lineage,
    };
    words
        .with_source_schema(&context, |schema| {
            let first = owner
                .retain_source_class_declaration(&mut tape, &graph, invocation, schema)
                .unwrap();
            let slot = first.source_slot().clone();
            assert_eq!(tape.source_class_for_advice(advice), Some(first.as_ref()));
            AdviceInvocationContext::install_source_class(&mut tape, &mut graph, Some(first));
            assert!(
                owner
                    .retain_source_class_declaration(&mut tape, &graph, invocation, schema)
                    .is_none()
            );
            assert!(
                tape.source_class_for_advice(advice).is_none(),
                "the same real facet cannot erase occupied-target refusal"
            );
            graph.cells.remove(&slot);
            assert!(
                owner
                    .retain_source_class_declaration(&mut tape, &graph, invocation, schema)
                    .is_some()
            );
            assert!(
                tape.source_class_for_advice(advice).is_none(),
                "same-facet refusal remains terminal"
            );
            Some(())
        })
        .unwrap();
}

#[test]
fn logical_class_declarations_reborrow_the_exact_source_purpose_facet() {
    use super::*;
    use crate::registry_invocation::source_structure::{
        OriginalRegistrySource, source_class_declaration_at, source_registry_words_at,
    };
    let source = "namespace eval left {oo::class create Widget {}}\nnamespace eval right {oo::class create Widget {}}\n";
    let analysis = Analyser::new().analyse(source, "tcl");
    assert_eq!(analysis.all_classes.len(), 2);
    let input = analysis.resolved_input.as_ref().unwrap();
    let context = input.context_registry();
    let realm = analysis.retained_command_realm().unwrap();
    for (offset, _) in source.match_indices("oo::class create") {
        let offset = u32::try_from(offset).unwrap();
        let words = source_registry_words_at(source, &analysis, offset).unwrap();
        let OriginalRegistrySource::SourceTransitions(advice) = words.source() else {
            panic!("the authentic original Logical source schema");
        };
        let declaration = source_class_declaration_at(source, &analysis, offset)
            .expect("the actual source class issuer facet");
        assert!(declaration.logical_source_class(&analysis).is_some());
        assert!(declaration.source_class(&analysis).is_none());
        let mut tape = realm
            .source_bindings_ref()
            .original_source_transition_advice_tape(&context)
            .unwrap();
        assert_eq!(tape.source_class_for_advice(advice), Some(&declaration));
        // A generic purpose conflict cannot manufacture or erase the
        // independently retained exact source facet.
        tape.class_declarations.insert(offset, None);
        assert!(tape.source_class(offset).is_none());
        assert_eq!(tape.source_class_for_advice(advice), Some(&declaration));
        let mut changed = advice.as_ref().clone();
        changed
            .uncertain_operations
            .push(Arc::from(advice.original_words()));
        assert!(tape.source_class_for_advice(&changed).is_none());
        let mut conflicting = declaration.clone();
        conflicting.slot.simple = tcl_core_types::NameBytes::from(b"Other".as_slice());
        tape.retain_class_declaration_facet(SourceClassDeclarationFacet {
            factory: Arc::clone(&declaration.factory),
            class: Some(Arc::new(conflicting)),
        });
        assert!(tape.source_class_for_advice(advice).is_none());
        let mut tape = realm
            .source_bindings_ref()
            .original_source_transition_advice_tape(&context)
            .unwrap();
        tape.retain_class_declaration_facet(SourceClassDeclarationFacet {
            factory: Arc::clone(&declaration.factory),
            class: None,
        });
        assert!(tape.source_class_for_advice(advice).is_none());
        tape.class_declaration_facets.clear();
        assert!(tape.source_class_for_advice(advice).is_none());
        assert!(
            source_class_declaration_at(&source.replace("Widget", "Other"), &analysis, offset)
                .is_none()
        );
    }
}
