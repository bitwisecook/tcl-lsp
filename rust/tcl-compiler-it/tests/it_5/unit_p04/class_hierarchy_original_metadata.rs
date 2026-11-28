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

//! Moved from `tcl-compiler/src/analyser/class_hierarchy/original_metadata.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::MemberSide;
mod tests {

    use std::collections::HashMap;
    use tcl_compiler::analyser::AnalysisResult;
    use tcl_compiler::analyser::ClassDef;
    use tcl_compiler::analyser::MemberSide;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::class_hierarchy::original_metadata::source_method_reference::OriginalSourceSelfMethodReference;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::class_hierarchy::original_metadata::source_method_reference::OriginalSourceSelfMethodReferenceObligation;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::class_hierarchy::original_metadata::source_method_reference::OriginalSourceSelfPropertyReference;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::class_hierarchy::original_metadata::source_method_reference::OriginalSourceSelfPropertyReferenceObligation;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::class_hierarchy::original_metadata::source_method_reference::original_source_self_method_references;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::class_hierarchy::original_metadata::source_method_reference::original_source_self_property_references;
    use tcl_compiler::analyser::class_hierarchy::original_metadata::*;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::MemberSide;
    use tcl_compiler::analyser::types::OriginalSourceClassRelationKind;
    use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;

    use tcl_compiler::analyser::Analyser;

    #[test]
    fn original_metadata_order_joins_opaque_parents_after_ui_maps_are_cleared() {
        crate::install_surfaces();
        let mut analysis = Analyser::new().analyse(
            "oo::class create B\\uD800 {}\noo::class create B\\uD801 {}\noo::class create C {superclass B\\uD800}\n",
            "tcl8.6").clone();
        analysis.all_classes.clear();
        analysis.superseded_classes.clear();
        let root = analysis
            .original_class_declarations()
            .find(|record| record.name_input().bytes() == b"C")
            .unwrap();
        let order = original_instance_metadata_order(&analysis, root).unwrap();
        assert_eq!(
            order
                .iter()
                .map(|record| record.name_input().bytes())
                .collect::<Vec<_>>(),
            vec![b"C".as_slice(), b"B\xed\xa0\x80".as_slice()]
        );
    }

    #[test]
    fn original_metadata_order_refuses_missing_computed_and_cyclic_providers() {
        crate::install_surfaces();
        for source in [
            "oo::class create C {superclass Missing}",
            "oo::class create C {superclass $unknown}",
            "oo::class create B {superclass C}\noo::class create C {superclass B}",
            "oo::class create C {superclass ::oo::object}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
            let root = analysis
                .original_class_declarations()
                .find(|record| record.name_input().bytes() == b"C")
                .unwrap();
            assert!(
                original_instance_metadata_order(&analysis, root).is_none(),
                "{source}"
            );
        }
    }
}

mod record_owner_tests {

    use tcl_compiler::analyser::MemberSide;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_metadata_record_order_preserves_equal_source_owner_indices() {
        crate::install_surfaces();
        let first = Analyser::new().analyse("oo::class create C {}", "tcl8.6");
        let second = Analyser::new().analyse("oo::class create C {}", "tcl8.6");
        let left = first.original_class_declarations().next().unwrap();
        let right = second.original_class_declarations().next().unwrap();
        assert_eq!(left.declaration_site(), right.declaration_site());
        let records = [left, right];
        assert_eq!(
            original_instance_metadata_order_for_records(&records, 0),
            Some(vec![0])
        );
        assert_eq!(
            original_instance_metadata_order_for_records(&records, 1),
            Some(vec![1])
        );
        assert!(original_instance_metadata_order_for_records(&records, 2).is_none());
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_metadata_record_order_refuses_duplicate_provider_publications() {
        crate::install_surfaces();
        let source = "oo::class create Base {}\noo::class create Child {superclass Base}\n";
        let first = Analyser::new().analyse(source, "tcl8.6");
        let second = Analyser::new().analyse(source, "tcl8.6");
        let base = first
            .original_class_declarations()
            .find(|record| record.name_input().bytes() == b"Base")
            .unwrap();
        let duplicate = second
            .original_class_declarations()
            .find(|record| record.name_input().bytes() == b"Base")
            .unwrap();
        let child = first
            .original_class_declarations()
            .find(|record| record.name_input().bytes() == b"Child")
            .unwrap();
        assert_eq!(
            original_instance_metadata_order_for_records(&[base, child], 1),
            Some(vec![1, 0])
        );
        assert!(
            original_instance_metadata_order_for_records(&[base, duplicate, child], 2).is_none()
        );
    }
}

mod registry_provider_tests {

    use tcl_compiler::analyser::MemberSide;

    use tcl_compiler::analyser::{Analyser, MetaclassProvenance};

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_registry_metaclass_uses_current_relation_and_definition_owners() {
        crate::install_surfaces();
        let analysis = Analyser::new()
            .analyse("oo::class create Meta {superclass ::oo::class}", "tcl8.6")
            .clone();
        let context = analysis.resolved_input.as_ref().unwrap().context_registry();
        let class = analysis
            .all_classes
            .values()
            .find(|class| class.name == "Meta")
            .unwrap();
        let provider = original_registry_metaclass_provider(&analysis, class, &context).unwrap();
        assert_eq!(
            provider.registry_descriptor(&context).unwrap().name,
            "oo::class"
        );

        let mut reporting_only = class.clone();
        reporting_only.name = "unrelated label".to_owned();
        reporting_only.qualified_name = "::unrelated label".to_owned();
        reporting_only.superclasses.clear();
        reporting_only.relation_lookups.clear();
        assert!(
            original_registry_metaclass_provider(&analysis, &reporting_only, &context).is_some()
        );

        let foreign = Analyser::new()
            .analyse("oo::class create Other {superclass ::oo::class}", "tcl8.6")
            .clone();
        assert!(original_registry_metaclass_provider(&foreign, class, &context).is_none());

        let mut missing_owner = class.clone();
        missing_owner.original_relations =
            tcl_compiler::analyser::types::OriginalSourceClassRelationLedger::default();
        assert!(
            original_registry_metaclass_provider(&analysis, &missing_owner, &context).is_none()
        );
        let mut changed_definition = class.clone();
        changed_definition.body_span = tcl_lexer::Span::new(0, 0);
        assert!(
            original_registry_metaclass_provider(&analysis, &changed_definition, &context)
                .is_none()
        );
        let mut ambiguous = class.clone();
        ambiguous.source_name_ambiguous.observe_if(true);
        assert!(original_registry_metaclass_provider(&analysis, &ambiguous, &context).is_none());
        let mut stand_in = class.clone();
        stand_in.metaclass_provenance = MetaclassProvenance::StandIn;
        assert!(original_registry_metaclass_provider(&analysis, &stand_in, &context).is_none());
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_factory_members_require_their_actual_class_body_parent() {
        crate::install_surfaces();
        let source = "oo::class create Meta {superclass ::oo::class; self method create {name body} {next $name $body}}";
        let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
        let class = analysis
            .all_classes
            .values()
            .find(|class| class.name == "Meta")
            .unwrap();
        let members =
            original_definition_members_for_class(&analysis, class, MemberSide::ClassObject)
                .unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].original_name_input().bytes(), b"create");
        let signature = members[0]
            .original_parameter_names_and_body(&analysis)
            .unwrap();
        assert_eq!(
            signature.parameter_names().collect::<Vec<_>>(),
            ["name", "body"]
        );

        let mut report_only = class.clone();
        report_only.class_methods.clear();
        report_only.class_exports.clear();
        report_only.class_unexports.clear();
        assert_eq!(
            original_definition_members_for_class(&analysis, &report_only, MemberSide::ClassObject)
                .unwrap(),
            members
        );

        let mut missing_parent = class.clone();
        missing_parent.original_members =
            tcl_compiler::analyser::types::OriginalSourceMemberLedger::default();
        missing_parent
            .original_members
            .declare(members[0].clone().with_definition_parent(None).unwrap());
        assert!(
            original_definition_members_for_class(
                &analysis,
                &missing_parent,
                MemberSide::ClassObject
            )
            .is_none()
        );
        let mut outside_effect = class.clone();
        let mut site = members[0].declaration().site().clone();
        site.offset = class.name_span.start();
        outside_effect.original_members.effect(
            tcl_compiler::analyser::types::OriginalSourceMemberEffect::new(
                site,
                MemberSide::ClassObject,
                tcl_compiler::analyser::types::OriginalSourceMemberEffectKind::Visibility(false),
                vec![members[0].original_name_input().clone()],
                members[0].name_purpose(),
            )
            .unwrap(),
        );
        assert!(
            original_definition_members_for_class(
                &analysis,
                &outside_effect,
                MemberSide::ClassObject
            )
            .is_none()
        );

        let foreign = Analyser::new().analyse("oo::class create Other {superclass ::oo::class; self method create {x script} {next $x $script}}", "tcl8.6").clone();
        let foreign_class = foreign
            .all_classes
            .values()
            .find(|class| class.name == "Other")
            .unwrap();
        let mut foreign_parent = class.clone();
        foreign_parent.original_members = foreign_class.original_members.clone();
        assert!(
            original_definition_members_for_class(
                &analysis,
                &foreign_parent,
                MemberSide::ClassObject
            )
            .is_none()
        );
        assert!(
            members[0]
                .original_parameter_names_and_body(&foreign)
                .is_none()
        );
    }

    #[cfg(any())] // P04-TODO
    #[test]
    fn original_registry_metaclass_does_not_bypass_unknown_member_effects() {
        crate::install_surfaces();
        for source in [
            "oo::class create Meta {mystery; superclass ::oo::class}",
            "oo::class create Meta {superclass ::oo::class; mystery}",
            "oo::class create Meta {superclass $unknown}",
            "oo::class create Meta {superclass Missing}",
            "oo::class create Meta {}",
        ] {
            let analysis = Analyser::new().analyse(source, "tcl8.6").clone();
            let context = analysis.resolved_input.as_ref().unwrap().context_registry();
            let class = analysis
                .all_classes
                .values()
                .find(|class| class.name == "Meta")
                .unwrap();
            assert!(
                original_registry_metaclass_provider(&analysis, class, &context).is_none(),
                "{source}"
            );
        }
    }
}
