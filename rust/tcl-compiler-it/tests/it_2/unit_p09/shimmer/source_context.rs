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

mod tests {
    use std::sync::Arc;
    use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};
    use tcl_compiler::shimmer::ShimmerContext;

    #[test]
    fn original_representation_context_keeps_complete_availability_and_selected_grammar() {
        crate::install_surfaces();
        // naming.compiler.retained-representation-metadata
        // docs/design/analysis/name-resolution-proofs/retained-representation-metadata.md
        let base =
            tcl_registry::model::ingress::resolve_environment("tcl").default_context_registry();
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        let mut commands = base.commands().project_for_profile(profile);
        commands.insert_ambient_package("example", "1.0");
        let context = Arc::new(base.with_command_store(Arc::new(commands)));
        let config = tcl_lexer::LexerConfig {
            braced_var: tcl_dialect::BracedVarStyle::FirstClose,
            list_parse: tcl_dialect::ListParse::Lenient,
            ..tcl_lexer::LexerConfig::for_profile(Some(profile))
        };
        let registry = context.commands();
        let unit = CompilationUnit::build_with_context_registry(
            "proc f {} {set x 1}",
            UnitBuildOptions {
                registry: registry.facts(),
                dialect: Some(profile),
                defer_top_level: false,
                config,
                declared_commands: None,
                external_call_sites: None,
            },
            None,
            Arc::clone(&context),
        );
        let function = unit.function("::f").unwrap();
        assert!(
            ShimmerContext::for_function(function, registry.facts()).is_some(),
            "genuine retained metadata"
        );
        let mut stale = function.clone();
        stale.source_config.braced_var = tcl_dialect::BracedVarStyle::Tcl9Nesting;
        assert!(ShimmerContext::for_function(&stale, registry.facts()).is_none());
    }

    #[test]
    fn original_representation_consumers_keep_positive_reads_and_refuse_missing_foreign_input() {
        crate::install_surfaces();
        // naming.compiler.retained-representation-metadata
        // docs/design/analysis/name-resolution-proofs/retained-representation-metadata.md
        let registry = tcl_registry::CommandRegistry::build_default();
        let source = "proc f {lst} {set x [llength $lst]; puts [lindex $x 0]}";
        let mut unit = CompilationUnit::build_for(source, registry.facts(), false);
        assert!(
            !super::super::find_shimmer_warnings_for_cu(&unit, registry.facts()).is_empty(),
            "positive actual input must retain typed nested reads"
        );
        let function = unit.function("::f").unwrap();
        let mut missing = function.clone();
        missing.source_metadata_input = None;
        assert!(ShimmerContext::for_function(&missing, registry.facts()).is_none());
        let mut foreign_registry = tcl_registry::CommandRegistry::build_default();
        let mut unrelated = foreign_registry.get("set").unwrap().clone();
        unrelated.name = "unrelated";
        foreign_registry.insert(unrelated);
        assert!(ShimmerContext::for_function(function, foreign_registry.facts()).is_none());
        assert_eq!(
            super::super::find_shimmer_warnings_for_cu(&unit, foreign_registry.facts()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
        assert!(super::super::first_use_commitments_for_cu(&unit, &foreign_registry).is_empty());
        assert_eq!(
            super::super::find_thunking_warnings_for_cu(&unit, foreign_registry.facts()),
            [] as [tcl_compiler::shimmer::ThunkingWarning; 0]
        );
        assert_eq!(
            super::super::find_sharing_warnings_for_cu(&unit, foreign_registry.facts()),
            [] as [tcl_compiler::shimmer::SharingWarning; 0]
        );
        assert_eq!(
            super::super::find_byte_array_warnings_for_cu(&unit, foreign_registry.facts()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
        unit.top_level.source_metadata_input = None;
        for function in unit.procedures.values_mut() {
            function.source_metadata_input = None;
        }
        assert_eq!(
            super::super::find_shimmer_warnings_for_cu(&unit, registry.facts()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
        assert!(super::super::first_use_commitments_for_cu(&unit, &registry).is_empty());
        assert_eq!(
            super::super::find_thunking_warnings_for_cu(&unit, registry.facts()),
            [] as [tcl_compiler::shimmer::ThunkingWarning; 0]
        );
        assert_eq!(
            super::super::find_sharing_warnings_for_cu(&unit, registry.facts()),
            [] as [tcl_compiler::shimmer::SharingWarning; 0]
        );
        assert_eq!(
            super::super::find_byte_array_warnings_for_cu(&unit, registry.facts()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
    }

    #[test]
    fn original_representation_known_replacement_cannot_borrow_stock_conversion_hints() {
        crate::install_surfaces();
        // naming.compiler.retained-representation-metadata
        // docs/design/analysis/name-resolution-proofs/retained-representation-metadata.md
        let registry = tcl_registry::CommandRegistry::build_default();
        let stock = CompilationUnit::build_for(
            "proc f {lst} {set x [llength $lst]; puts [::lindex $x 0]}",
            registry.facts(),
            false,
        );
        assert_ne!(
            super::super::find_shimmer_warnings_for_cu(&stock, registry.facts()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0]
        );
        let shadow = CompilationUnit::build_for(
            "proc lindex args {return 0}; proc f {lst} {set x [llength $lst]; puts [::lindex $x 0]}",
            registry.facts(),
            false,
        );
        assert_eq!(
            super::super::find_shimmer_warnings_for_cu(&shadow, registry.facts()),
            [] as [tcl_compiler::shimmer::ShimmerWarning; 0],
            "known scripted replacement supplies no stock representation contract"
        );
    }
}
