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
    use tcl_compiler::analyser::types::*;
    use tcl_compiler::signature_scan::original_name::SourceOriginalNameOccurrence;
    use tcl_compiler::signature_scan::scope::SignatureSourceNameInput;
    use tcl_registry::commands::tcl::TclOoPropertyKind;

    use tcl_compiler::analyser::Analyser;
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
