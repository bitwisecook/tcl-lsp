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
use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_names::command::CommandAllocationSite;

fn namespace_analysis(
    source: &str,
    name: &str,
) -> (
    SourceCommandBindings,
    tcl_lexer::LexerConfig,
    Option<crate::unit_support::native_entry::CapturedNativeEntry>,
) {
    let profile = tcl_registry::model::ingress::resolve_environment(name).analyser_profile();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let frame = tcl_names::variable::VariableExecutionFrame::Procedure {
        namespace: "::".to_owned(),
        identity: "namespace-preparation".to_owned(),
    };
    let entry = (tcl_native_model::InvocationDialect::of_profile(profile).family()
        == Some(tcl_dialect::model::Family::Tcl))
    .then(|| crate::unit_support::native_entry::captured_native_entry(profile));
    let inventory = SourceCommandBindings::analyse_in_frame_with_options(
        source,
        &frame,
        config,
        &registry,
        tcl_compiler::command_binding::SourceAnalysisOptions {
            native_entry: entry
                .as_ref()
                .map(crate::unit_support::native_entry::CapturedNativeEntry::as_entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                frame: tcl_registry::native_compilation::NativeCompilationFrame::ProcedureCode,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    (inventory, config, entry)
}

#[test]
fn original_structured_preparation_retains_native_recipe_and_exact_source_owner() {
    crate::install_surfaces();
    let sources = [
        "if {0} {set skipped 1} else {set kept 1}",
        "while {0} {set skipped 1}",
        "for {set x 0} {$x} {set next 1} {set body 1}",
        "catch {set protected 1} result",
        "foreach x {A} {set body 1}",
        "expr {1 + 2}",
    ];
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in sources {
            let (inventory, _, _owner) = namespace_analysis(source, name);
            let site = CommandAllocationSite {
                source: Arc::clone(inventory.source_origin().unwrap()),
                offset: 0,
            };
            let retained = inventory
                .structured_compilation_at(&site)
                .unwrap_or_else(|| panic!("{name}/{source}: original structured preparation"));
            assert_eq!(retained.compilation_site(), &site);
            assert!(
                !inventory.native_compilation_provider_required_at(0),
                "{name}/{source}"
            );
            let relocated = CommandAllocationSite {
                source: Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
                    format!("{source}\n"),
                ))),
                offset: 0,
            };
            assert!(inventory.structured_compilation_at(&relocated).is_none());
        }
    }
    for name in ["tcl8.6", "tcl9.0", "tcl9.1"] {
        let (inventory, _, _owner) =
            namespace_analysis("try {set protected 1} finally {set cleanup 1}", name);
        let site = CommandAllocationSite {
            source: Arc::clone(inventory.source_origin().unwrap()),
            offset: 0,
        };
        assert!(matches!(
            inventory.structured_compilation_at(&site).unwrap().recipe(),
            tcl_registry::native_instruction_plan::NativeInstructionPlan::Try(_)
        ));
    }
    let source = "if {0} {set skipped 1} else {set kept 1}";
    let (inventory, _, _owner) = namespace_analysis(source, "tcl8.6");
    for (child, visited) in [("set skipped", false), ("set kept", true)] {
        let offset = u32::try_from(source.find(child).unwrap()).unwrap();
        assert_eq!(
            inventory
                .compiler_invocations
                .keys()
                .any(|site| site.offset == offset),
            visited
        );
    }
}

#[test]
fn original_namespace_binding_preparation_keeps_declined_prefix_geometry() {
    crate::install_surfaces();
    use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
    use tcl_registry::native_namespace_binding_compilation::{
        NativeNamespaceBindingOutcome, NativeNamespaceBindingVisit,
    };
    for name in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "variable v [set reached 1] {a)} [set later 2]";
        let (inventory, _, _owner) = namespace_analysis(source, name);
        let site = CommandAllocationSite {
            source: Arc::clone(inventory.source_origin().unwrap()),
            offset: 0,
        };
        let prepared = inventory.namespace_binding_preparation_at(&site).unwrap();
        assert_eq!(
            prepared.recipe().outcome,
            NativeNamespaceBindingOutcome::Generic,
            "{name}"
        );
        assert_eq!(prepared.recipe().bindings.len(), 1, "{name}");
        assert_eq!(prepared.recipe().bindings[0].local, b"v");
        assert_eq!(
            prepared.recipe().visits,
            vec![
                NativeNamespaceBindingVisit::DeclareLocal(b"v".to_vec()),
                NativeNamespaceBindingVisit::Word(NativeCompilerWordOperand::Original(1)),
                NativeNamespaceBindingVisit::Word(NativeCompilerWordOperand::Original(2)),
            ]
        );
        assert!(
            inventory.native_compilation_failure_at(0).is_none(),
            "{name}"
        );
        assert!(
            !inventory.native_compilation_provider_required_at(0),
            "{name}"
        );
        for child in ["set reached", "set later"] {
            let offset = u32::try_from(source.find(child).unwrap()).unwrap();
            assert!(
                inventory
                    .invocation_at_source("set", offset)
                    .admitted_inline_invocation()
                    .is_some(),
                "{name}: original child {child}"
            );
        }
        assert!(
            inventory
                .namespace_binding_preparation_at(&CommandAllocationSite {
                    source: Arc::new(tcl_names::origin::SourceOriginId::authored(&Arc::from(
                        format!("{source}\n")
                    ))),
                    offset: 0,
                })
                .is_none()
        );
    }
}

#[test]
fn original_namespace_dynamic_tail_admission_uses_the_selected_release() {
    crate::install_surfaces();
    use tcl_registry::native_compilation::NativeCompilationSelection;
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        for (source, head) in [
            ("variable ${ns}::v", "variable"),
            ("global ${ns}::v", "global"),
        ] {
            let (inventory, _, _owner) = namespace_analysis(source, name);
            let binding = inventory.invocation_at_source(head, 0);
            assert_eq!(
                matches!(
                    binding.native_compilation_admission_selection(),
                    NativeCompilationSelection::Inline { .. }
                ),
                matches!(name, "tcl8.6" | "tcl9.0" | "tcl9.1"),
                "{name}: {binding:?}"
            );
        }
        for (source, head) in [("variable ${ns}v", "variable"), ("global ${ns}v", "global")] {
            let (without_tail, _, _owner) = namespace_analysis(source, name);
            assert_eq!(
                without_tail
                    .invocation_at_source(head, 0)
                    .native_compilation_admission_selection(),
                NativeCompilationSelection::Generic,
                "{name}"
            );
        }
    }
}
