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
    #[allow(unused_imports)]
    use self::src_scope::*;
    #[allow(unused_imports)]
    mod src_scope {
        pub use std::collections::HashMap;
        pub use tcl_compiler::compilation_unit::FunctionUnit;
        pub use tcl_compiler::ir::CommandBindingSites;
        pub use tcl_compiler::ir::CommandTokens;
        pub use tcl_compiler::ir::Module;
        pub use tcl_compiler::registry_invocation::{
            EffectiveCommandWords, EffectiveInvocationWord,
        };
        pub use tcl_compiler::ssa::{SsaSourceView, ValueKey};
        pub use tcl_compiler::taint::*;
        pub use tcl_compiler::taint::{TaintColour, TaintLattice, TaintWarning};
        pub use tcl_registry::{
            CommandRegistry, resolved_invocation::AuthoredSourceDestructivePathArguments,
        };
        pub use tcl_source::words::SourceSite;
        pub use tcl_source::words::WordExpr;
        pub use tcl_source::words::WordPart;
    }
    use std::sync::Arc;
    use tcl_compiler::analyser::ResolvedAnalysisInput;
    use tcl_compiler::compilation_unit::{CompilationUnit, UnitBuildOptions};

    fn unit(source: &str, input: &ResolvedAnalysisInput) -> CompilationUnit {
        CompilationUnit::build_with_analysis_input(
            source,
            UnitBuildOptions {
                registry: input.borrowed_context_registry().commands(),
                defer_top_level: false,
                config: input.lexer_config(),
                dialect: Some(input.unit_profile()),
                external_call_sites: None,
                declared_commands: None,
            },
            None,
            input,
        )
    }

    fn logical_input(
        context: Arc<tcl_registry::model::ContextRegistry>,
        config: tcl_lexer::LexerConfig,
    ) -> ResolvedAnalysisInput {
        let profile = tcl_dialect::DialectProfile::plain_tcl();
        ResolvedAnalysisInput::new(profile, profile, context, config)
    }

    fn destructive(unit: &CompilationUnit, registry: &CommandRegistry) -> Vec<TaintWarning> {
        find_destructive_file_warnings_for_module_function(
            &unit.top_level,
            &unit.ir_module,
            registry,
            &HashMap::<ValueKey, TaintLattice>::new(),
        )
    }

    #[test]
    fn original_source_warnings_keep_alias_operands_and_full_variable_grammar() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let owner =
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
        let mut config = tcl_lexer::LexerConfig::for_file_grammar(
            tcl_dialect::DialectProfile::plain_tcl().grammar,
        );
        config.braced_var = tcl_dialect::BracedVarStyle::FirstClose;
        config.strict_quoting = !config.strict_quoting;
        let input = logical_input(Arc::clone(&owner), config);
        let source = "interp alias {} remove {} file delete --; remove ${a{b}c}";
        let actual = unit(source, &input);
        let warnings = destructive(&actual, owner.commands());
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].variable, "a{b");
        assert_eq!(
            warnings[0].code,
            tcl_compiler::compiler_checks::DiagCode::W313
        );
        assert_eq!(
            &source[warnings[0].span.start() as usize..warnings[0].span.end() as usize],
            "${a{b}c}"
        );
        let replaced = unit("proc file args {return STUB}; file delete -- $path", &input);
        assert_eq!(
            destructive(&replaced, owner.commands()),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        let uncertain = unit("file delete -unknown $path", &input);
        assert_eq!(
            destructive(&uncertain, owner.commands()),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        assert_eq!(
            destructive(&unit("file delete $missing", &input), owner.commands()).len(),
            1
        );
    }

    #[test]
    fn original_source_warnings_require_current_module_function_and_point_owners() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        let baseline =
            tcl_registry::model::ingress::resolve_environment("tcl9.1").default_context_registry();
        let mut catalogue = CommandRegistry::build_default();
        let mut descriptor = catalogue.get("file").unwrap().clone();
        descriptor.name = "purge";
        descriptor.surface = Some(tcl_dialect::model::SpecSurface::TCL86_PLUS);
        catalogue.insert(descriptor);
        let registry = Arc::new(catalogue);
        let current = Arc::new(baseline.with_command_store(Arc::clone(&registry)));
        let older = Arc::new(
            tcl_registry::model::ingress::resolve_environment("tcl8.4")
                .default_context_registry()
                .with_command_store(Arc::clone(&registry)),
        );
        let config = tcl_lexer::LexerConfig::for_file_grammar(
            tcl_dialect::DialectProfile::plain_tcl().grammar,
        );
        let input = logical_input(current, config);
        let old_input = logical_input(older, config);
        let source = "purge delete -- $path";
        let mut actual = unit(source, &input);
        assert_eq!(destructive(&actual, &registry).len(), 1);
        assert_eq!(
            destructive(&unit(source, &old_input), &registry),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        actual.ir_module.source_metadata_input = None;
        assert_eq!(
            destructive(&actual, &registry),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        actual.ir_module.source_metadata_input = Some(input.clone());
        actual.top_level.source_metadata_input = None;
        assert_eq!(
            destructive(&actual, &registry),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        actual.top_level.source_metadata_input = Some(input.clone());
        actual.ir_module.lexer_config.strict_quoting = !config.strict_quoting;
        assert_eq!(
            destructive(&actual, &registry),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        actual.ir_module.lexer_config = config;
        actual.top_level.source_config.strict_quoting = !config.strict_quoting;
        assert_eq!(
            destructive(&actual, &registry),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        actual.top_level.source_config = config;
        actual.ir_module.dialect_profile =
            Some(tcl_registry::model::ingress::resolve_environment("jim").unit_profile());
        assert_eq!(
            destructive(&actual, &registry),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        actual.ir_module.dialect_profile = Some(input.unit_profile());
        let mut foreign = CommandRegistry::build_default();
        let mut foreign_descriptor = foreign.get("file").unwrap().clone();
        foreign_descriptor.name = "foreign_source_warning_store";
        foreign.insert(foreign_descriptor);
        assert_eq!(
            destructive(&actual, &foreign),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        assert_eq!(
            destructive(&actual, &registry).len(),
            1,
            "restored genuine owner remains positive"
        );
    }

    #[test]
    fn original_cu_warning_compatibility_requires_explicit_standalone_tags() {
        crate::install_surfaces();
        // naming.compiler.original-analysis-metadata-context
        // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
        // This public compatibility producer has no supplied source authority.
        // Its source warnings remain conditional, without Native execution.
        let registry = CommandRegistry::build_default();
        let source = "file delete $path";
        let mut standalone = CompilationUnit::build_for(source, &registry, false);
        assert!(
            standalone
                .ir_module
                .source_entry
                .metadata_context
                .is_standalone()
        );
        assert!(standalone.top_level.cfg.metadata_context.is_standalone());
        let warnings = |unit: &CompilationUnit| {
            tcl_compiler::taint::find_taint_warnings_for_cu(unit, &registry, None)
                .into_iter()
                .filter(|warning| warning.code == tcl_compiler::compiler_checks::DiagCode::W313)
                .collect::<Vec<_>>()
        };
        assert_eq!(warnings(&standalone).len(), 1);
        standalone.ir_module.source_entry.metadata_context =
            tcl_compiler::registry_invocation::OwnedInvocationMetadataContext::Unavailable;
        assert_eq!(
            warnings(&standalone),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );

        let environment = tcl_registry::model::ingress::resolve_environment("tcl9.1");
        let context = Arc::new(
            environment
                .default_context_registry()
                .with_command_store(registry.snapshot().shared_registry()),
        );
        let input = logical_input(context, standalone.ir_module.lexer_config);
        let mut supplied = unit(source, &input);
        assert!(
            !supplied
                .ir_module
                .source_entry
                .metadata_context
                .is_standalone()
        );
        assert!(!supplied.top_level.cfg.metadata_context.is_standalone());
        assert_eq!(warnings(&supplied).len(), 1);
        supplied.ir_module.source_metadata_input = None;
        assert_eq!(
            warnings(&supplied),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
        supplied.ir_module.source_metadata_input = Some(input);
        assert_eq!(warnings(&supplied).len(), 1);
        supplied.top_level.source_metadata_input = None;
        assert_eq!(
            warnings(&supplied),
            [] as [tcl_compiler::taint::TaintWarning; 0]
        );
    }

    #[test]
    fn original_setter_warnings_use_the_independent_hosted_source_schema() {
        crate::install_surfaces();
        // naming.consumer.hosted-source-taint-descriptor
        // docs/design/analysis/name-resolution-proofs/hosted-source-taint-descriptor.md
        let environment = tcl_registry::model::ingress::resolve_environment("f5-irules");
        let owner = environment.default_context_registry();
        let profile = environment.unit_profile();
        let input = ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&owner),
            tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        );
        for (source, expected) in [
            ("HTTP::path bad", 1),
            ("HTTP::path /safe", 0),
            ("HTTP::path $missing", 1),
        ] {
            let actual = unit(source, &input);
            let warnings = find_setter_constraint_warnings_for_module_function(
                &actual.top_level,
                &actual.ir_module,
                owner.commands(),
                &HashMap::<ValueKey, TaintLattice>::new(),
            );
            assert_eq!(warnings.len(), expected, "{source}: {warnings:?}");
            if let Some(warning) = warnings.first() {
                assert_eq!(
                    warning.code,
                    tcl_compiler::compiler_checks::DiagCode::Irule3101
                );
                assert_eq!(warning.sink_command, "HTTP::path");
            }
            let mut missing = actual;
            missing.ir_module.source_metadata_input = None;
            assert_eq!(
                find_setter_constraint_warnings_for_module_function(
                    &missing.top_level,
                    &missing.ir_module,
                    owner.commands(),
                    &HashMap::<ValueKey, TaintLattice>::new(),
                ),
                [] as [tcl_compiler::taint::TaintWarning; 0]
            );
        }
    }
}
