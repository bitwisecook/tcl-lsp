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

//! Moved from `tcl-compiler/src/analyser/types/original_properties.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::analyser::types::*;
mod producer_context_tests {
    use tcl_compiler::analyser::types::MemberSide;
    use tcl_compiler::analyser::types::PropertyDef;
    #[cfg(any())] // P04-TODO
    use tcl_compiler::analyser::types::original_properties::*;
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::signature_scan::original_name::SourceOriginalNameOccurrence;
    use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
    use tcl_registry::commands::tcl::TclOoPropertyKind;

    use tcl_compiler::analyser::Analyser;

    #[cfg(any())] // P04-TODO
    #[test]
    fn property_fold_rejects_foreign_rows_before_same_name_selection() {
        crate::install_surfaces();
        let source = "oo::configurable create C {property size}";
        let current = Analyser::new().analyse(source, "tcl9.0");
        let input = current.resolved_input.as_ref().unwrap();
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
        let foreign = Analyser::new()
            .with_resolved_input(other_input)
            .analyse(source, "tcl9.0");
        let owner = current.original_class_declarations().next().unwrap();
        let other = foreign.original_class_declarations().next().unwrap();
        let valid = &owner.metadata().original_properties;
        let alien = &other.metadata().original_properties;
        assert_eq!(
            valid
                .properties_for_analysis(MemberSide::Instance, &current)
                .unwrap()
                .len(),
            1
        );
        assert!(
            alien
                .properties_for_analysis(MemberSide::Instance, &current)
                .is_none()
        );
        // Exercise identical bytes/input with a deliberately different source owner.
        let mut wrong_origin = valid.declarations().next().unwrap().clone();
        assert!(wrong_origin.matches_producer_input(&current));
        let mut site = wrong_origin.declaration.site().clone();
        site.source = std::sync::Arc::new(tcl_names::origin::SourceOriginId::loaded_image(
            "elsewhere.tcl".into(),
            "different owner".into(),
            wrong_origin.declaration.name_input().source_image().clone(),
        ));
        wrong_origin.declaration =
            tcl_compiler::signature_scan::original_name::SourceOriginalNameOccurrence::new(
                &site,
                wrong_origin.declaration.name_input().clone(),
            )
            .unwrap();
        assert!(!wrong_origin.matches_producer_input(&current));
        let another =
            Analyser::new().analyse("oo::configurable create C {property other}", "tcl9.0");
        let other_class = another.original_class_declarations().next().unwrap();
        let other_property = other_class
            .metadata()
            .original_properties
            .declarations()
            .next()
            .unwrap();
        assert!(!other_property.matches_producer_input(&current));
        for later in [true, false] {
            let mut combined = valid.clone();
            combined.absorb(alien, later);
            assert_eq!(combined.properties(MemberSide::Instance).unwrap().len(), 1);
            assert!(
                combined
                    .properties_for_analysis(MemberSide::Instance, &current)
                    .is_none()
            );
            assert_eq!(
                combined
                    .properties_for_analysis(MemberSide::ClassObject, &current)
                    .unwrap(),
                [] as [&tcl_compiler::analyser::types::original_properties::OriginalSourcePropertyMetadata; 0]
            );
        }
    }
}

mod configuration_provenance_tests {
    use tcl_compiler::analyser::Analyser;
    use tcl_compiler::analyser::types::*;

    #[test]
    fn logical_input_property_row_keeps_its_producer_context() {
        crate::install_surfaces();
        let source = "oo::configurable create C {property size}";
        let mut profile = tcl_dialect::DialectProfile::plain_tcl().clone();
        profile.name = "explicit-logical-property-producer";
        let profile = profile.intern();
        let context =
            tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
        let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
            profile,
            profile,
            context,
            tcl_lexer::LexerConfig::for_profile(Some(profile)),
        );
        let analysis = Analyser::new()
            .with_resolved_input(input)
            .analyse(source, profile.name);
        let class = analysis
            .original_class_declarations()
            .next()
            .expect("logical class receipt");
        let property = class
            .metadata()
            .original_properties
            .declarations()
            .next()
            .expect("logical property receipt");
        assert!(property.matches_producer_input(&analysis));
    }

    #[test]
    fn inherited_source_property_row_keeps_its_producer_context() {
        crate::install_surfaces();
        let parent_source = "source child.tcl";
        let parent = Analyser::new().analyse(parent_source, "tcl9.0");
        let load =
            tcl_compiler::registry_invocation::source_structure::original_project_source_load_at(
                parent_source,
                &parent,
                0,
            )
            .expect("source load receipt");
        let point = load
            .source_point_entry(&parent)
            .expect("source point receipt");
        let source = "oo::configurable create C {property size}";
        let child = Analyser::new()
            .analyse_with_source_point_entry(source, "tcl9.0", &point)
            .expect("inherited analysis");
        let class = child
            .original_class_declarations()
            .next()
            .expect("inherited class receipt");
        let property = class
            .metadata()
            .original_properties
            .declarations()
            .next()
            .expect("inherited property receipt");
        assert!(property.matches_producer_input(&child));
    }

    #[test]
    fn current_configuration_property_rows_keep_their_producer_context() {
        crate::install_surfaces();
        let source = "oo::configurable create C {property initial}; oo::define C {property added}; C create obj; oo::objdefine obj {property own}";
        let analysis = Analyser::new().analyse(source, "tcl9.0");
        let class_rows = analysis
            .original_class_configurations()
            .flat_map(|row| row.properties().declarations())
            .collect::<Vec<_>>();
        assert!(
            !class_rows.is_empty(),
            "expected actual class-configuration property source rows"
        );
        assert!(
            class_rows
                .iter()
                .all(|row| row.matches_producer_input(&analysis))
        );
    }
}
