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

//! Moved from `tcl-compiler/src/command_binding/source_transition_advice/registered_instance.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_compiler::analyser::ResolvedAnalysisInput;
use tcl_compiler::analyser::state::Analyser;
use tcl_compiler::registry_invocation::source_structure::source_registered_instance_words_at;
use tcl_registry::Arity;
use tcl_registry::CommandSpec;
use tcl_registry::SubCommand;
use tcl_registry::spec::ObjectClassSpec;

fn assert_registered_instance_diagnostics_and_stale_source(
    analysis: &tcl_compiler::analyser::AnalysisResult,
    source: &str,
    offset: u32,
    selected: bool,
) {
    assert_eq!(
        analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "E002"),
        selected
    );
    assert_eq!(
        analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "W001"),
        !selected
    );
    assert!(
        source_registered_instance_words_at(
            &source.replace("payload", "changed"),
            analysis,
            offset
        )
        .is_none()
    );
}

#[test]
fn original_registered_inherited_provider_controls_schema_table_and_diagnostic_arity() {
    crate::install_surfaces();
    static METHODS: [SubCommand; 1] = [SubCommand {
        name: "late",
        lifecycle: tcl_registry::lifecycle::Lifecycle::introduced_in("5.0"),
        arity: Arity::exact(1),
        arity_windows: &[tcl_registry::arity::ArityWindow {
            lifecycle: tcl_registry::lifecycle::Lifecycle::introduced_in("7.0"),
            arity: Arity::exact(2),
        }],
        ..SubCommand::DEFAULT
    }];
    static CHILD: ObjectClassSpec = ObjectClassSpec {
        class_name: "floorfactory",
        instance_methods: &[],
        superclasses: &["floorparent"],
        allow_unknown_methods: false,
        method_prefix_matching: tcl_registry::abbrev::PrefixMatching::Enabled,
    };
    static PARENT: ObjectClassSpec = ObjectClassSpec {
        class_name: "floorparent",
        instance_methods: &METHODS,
        superclasses: &[],
        allow_unknown_methods: false,
        method_prefix_matching: tcl_registry::abbrev::PrefixMatching::Strict,
    };
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    for (factory_package, provider_package, selected) in
        [("Itcl", "Tk", true), ("Tk", "Itcl", false)]
    {
        let source = &format!(
            "package require {factory_package}; floorfactory .t; interp alias {{}} invoke {{}} .t; invoke lat payload"
        );
        let offset = u32::try_from(source.rfind("invoke lat").unwrap()).unwrap();
        let mut registry = tcl_registry::CommandRegistry::build_default();
        let mut factory = registry.get("ttk::treeview").unwrap().clone();
        factory.name = "floorfactory";
        factory.required_package = Some(factory_package);
        factory.object_class = Some(&CHILD);
        registry.insert(factory);
        registry.insert(CommandSpec {
            name: "floorparent",
            required_package: Some(provider_package),
            object_class: Some(&PARENT),
            ..CommandSpec::DEFAULT
        });
        let generation = tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(Arc::new(registry));
        let context = Arc::new(generation);
        let analysis = Analyser::new()
            .with_resolved_input(ResolvedAnalysisInput::new(
                profile,
                profile,
                Arc::clone(&context),
                config,
            ))
            .analyse(source, profile.name);
        let words = source_registered_instance_words_at(source, &analysis, offset)
            .expect("genuine original named factory and alias lineage");
        assert_eq!(words.instance().lineage().len(), 1);
        assert!(words.obligations().contains(
            &tcl_compiler::command_binding::SourceCommandTransitionObligation::RegisteredFactoryApplicability
        ));
        assert_eq!(
            words
                .method_selection_status(&context)
                .unwrap()
                .unwrap()
                .unique()
                .is_some(),
            selected
        );
        assert_eq!(
            words
                .methods(&context)
                .unwrap()
                .iter()
                .any(|method| method.name == "late"),
            selected
        );
        let provider = words
            .with_source_schema_status(&context, |schema| {
                let (owner, availability) =
                    schema.authored_source_instance_method_provider().unwrap();
                (
                    owner.owning_package(),
                    availability.package_version.map(str::to_owned),
                )
            })
            .unwrap();
        assert_eq!(provider.is_some(), selected);
        if selected {
            assert_eq!(provider, Some((Some("Tk"), Some("8.6".to_owned()))));
        }
        assert_registered_instance_diagnostics_and_stale_source(
            &analysis, source, offset, selected,
        );
    }
}

#[test]
fn original_registered_unavailable_superclass_never_donates_unknown_method_warning() {
    crate::install_surfaces();
    static CLASS: ObjectClassSpec = ObjectClassSpec {
        class_name: "incompletefactory",
        instance_methods: &[],
        superclasses: &["absentProvider"],
        allow_unknown_methods: false,
        method_prefix_matching: tcl_registry::abbrev::PrefixMatching::Strict,
    };
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let mut registry = tcl_registry::CommandRegistry::build_default();
    let mut factory = registry.get("ttk::treeview").unwrap().clone();
    factory.name = "incompletefactory";
    factory.object_class = Some(&CLASS);
    registry.insert(factory);
    let context = Arc::new(
        tcl_registry::model::ingress::static_context_for("tcl8.6")
            .with_command_store(Arc::new(registry)),
    );
    let source = "package require Tk; incompletefactory .t; .t missing";
    let analysis = Analyser::new()
        .with_resolved_input(ResolvedAnalysisInput::new(
            profile,
            profile,
            Arc::clone(&context),
            config,
        ))
        .analyse(source, profile.name);
    let words = source_registered_instance_words_at(
        source,
        &analysis,
        u32::try_from(source.rfind(".t missing").unwrap()).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        words.method_selection_status(&context),
        Err(
            tcl_registry::registry::InstanceMethodContextUnavailable::SuperclassSelection(
                "absentProvider"
            )
        )
    ));
    assert!(words.methods(&context).is_none());
    assert!(
        !analysis
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "W001")
    );
}
