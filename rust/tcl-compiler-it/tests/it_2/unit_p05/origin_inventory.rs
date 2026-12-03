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

//! Moved from `tcl-compiler/src/command_binding/origin_inventory.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_compiler::command_binding::SourceExpressionPreparation;
use tcl_names::command::CommandAllocationSite;
use tcl_names::origin::ExecutedScriptSource;

#[test]
fn unknown_selected_namespace_preserves_only_absolute_command_lookup() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let frame = tcl_names::variable::VariableExecutionFrame::Selected {
        selector: tcl_registry::FrameLevel::Relative(1),
        namespace: None,
    };
    for (source, absolute) in [("::set ::fixed 1", true), ("set ::fixed 1", false)] {
        let analysis = SourceCommandBindings::analyse(
            source,
            tcl_lexer::LexerConfig::default(),
            registry.facts(),
        );
        let selected = analysis
            .analyse_script_at_site(
                source,
                0,
                0,
                &frame,
                tcl_lexer::LexerConfig::default(),
                registry.facts(),
            )
            .unwrap();
        let binding = selected.invocation_at_source("", 0);
        assert!(!binding.variable_context.namespace_known);
        assert_eq!(binding.proved_execution_target().is_some(), absolute);
    }
}

#[test]
fn catch_output_cells_are_written_after_the_body_completes() {
    crate::install_surfaces();
    let source = "set r OLD; catch {unset r} r; list [info exists r]";
    let analysis = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    let offset = u32::try_from(source.rfind("list").unwrap()).unwrap();
    let binding = analysis.invocation_at_source("list", offset);
    assert_eq!(
        binding.evaluated_argument_values,
        vec![Some("1".to_owned())].into()
    );
}

#[test]
fn frozen_eval_script_keeps_its_own_selected_command() {
    crate::install_surfaces();
    let source = "set script {list retained}; eval $script";
    let config = tcl_lexer::LexerConfig::default();
    let registry = tcl_registry::CommandRegistry::build_default();
    let analysis = SourceCommandBindings::analyse(source, config, registry.facts());
    let parent = CommandAllocationSite {
        source: Arc::clone(analysis.source_origin().unwrap()),
        offset: u32::try_from(source.find("eval").unwrap()).unwrap(),
    };
    let script = analysis.executed_script_at(&parent, 0).unwrap();
    assert_eq!(script.text.bytes(), b"list retained");
    assert_ne!(script.origin, parent.source);
    assert!(
        analysis
            .invocation_at_origin(&script.origin, script.base())
            .proved_execution_target()
            .is_some_and(|target| target.command == "::list")
    );
    assert!(
        analysis
            .invocation_at_source("", 0)
            .proved_execution_target()
            .is_some_and(|target| target.command == "::set")
    );
}

#[test]
fn entered_namespace_keeps_constructed_colon_owner() {
    crate::install_surfaces();
    let source = "namespace eval : {proc p {} {set x VALUE}}";
    let registry = tcl_registry::CommandRegistry::build_default();
    let profile = tcl_registry::model::ingress::resolve_environment("tcl9.0").analyser_profile();
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
        },
    );
    let invocation = bindings.invocation_at_source("namespace", 0);
    let site = invocation.invocation_site().unwrap();
    assert!(bindings.executed_script_at(site, 2).is_some());
    let proc_offset = u32::try_from(source.find("proc p").unwrap()).unwrap();
    let procedure = bindings.invocation_at_source("proc", proc_offset);
    assert_eq!(procedure.lookup_namespace, ":::");
}

#[test]
fn entered_lambda_body_resolves_in_its_own_namespace() {
    crate::install_surfaces();
    let source = "namespace eval other {proc helper {} {return OTHER}}\nproc helper {} {return ROOT}\nset x [apply {{} {proc dormant {} {::helper}; helper} ::other}]\nset inert {helper}\n";
    let registry = tcl_registry::CommandRegistry::build_default();
    let analysis =
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), registry.facts());
    let offset = u32::try_from(source.find("; helper}").unwrap() + 2).unwrap();
    let call = analysis.invocation_at_source("helper", offset);
    let targets: Vec<_> = call
        .execution_targets()
        .chain(call.targets.iter())
        .filter(|target| !target.registry_backed)
        .map(|target| target.command.as_str())
        .collect();
    assert!(targets.contains(&"::other::helper"), "{targets:?}");
    assert!(!targets.contains(&"::helper"), "{targets:?}");
}

#[test]
fn namespace_selection_filters_changed_points_and_preserves_original_views() {
    crate::install_surfaces();
    // Implementation contract: naming.source.namespace-inventory-selection-sharing
    // docs/design/analysis/name-resolution-proofs/source-namespace-inventory-selection-sharing.md
    // Genuine mixed namespaces remain filtered. An unrelated namespace
    // obtains no dispatch or expression preparation from a shared view.
    let source = "namespace eval a {expr {1 + 2}}; namespace eval b {expr {3 + 4}}";
    let analysis = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    let script =
        ExecutedScriptSource::contiguous(Arc::clone(analysis.source_origin().unwrap()), source, 0)
            .unwrap();
    let preparations = analysis.expression_preparations_for_script(&script);
    assert_eq!(preparations.len(), 2);
    let namespace = &preparations[0].namespace_key;
    let selected = analysis
        .selected_source_in_context(&script, namespace)
        .unwrap();
    assert_eq!(
        selected.expression_preparations_for_script(&script),
        vec![preparations[0].clone()]
    );
    let again = selected
        .selected_source_in_context(&script, namespace)
        .unwrap();
    assert_eq!(
        again.expression_preparations_for_script(&script),
        vec![preparations[0].clone()]
    );
    let unrelated = tcl_names::namespace::SourceNamespaceKey::authored("::unrelated");
    let absent = analysis
        .selected_source_in_context(&script, &unrelated)
        .unwrap();
    assert!(absent.invocation_at_source("", 0).unknown);
    assert_eq!(
        absent.expression_preparations_for_script(&script),
        [] as [SourceExpressionPreparation; 0]
    );
    assert_eq!(
        analysis.expression_preparations_for_script(&script),
        preparations
    );
}

#[test]
fn selected_body_keeps_expression_preparation_in_its_original_namespace() {
    crate::install_surfaces();
    let source = "namespace eval a {expr {1 + 2}}; namespace eval b {expr {3 + 4}}";
    let analysis = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    let script =
        ExecutedScriptSource::contiguous(Arc::clone(analysis.source_origin().unwrap()), source, 0)
            .unwrap();
    let preparations = analysis.expression_preparations_for_script(&script);
    assert_eq!(preparations.len(), 2, "{preparations:?}");
    assert_ne!(preparations[0].namespace_key, preparations[1].namespace_key);
    for original in &preparations {
        let selected = analysis
            .selected_source_in_context(&script, &original.namespace_key)
            .unwrap();
        assert_eq!(
            selected.expression_preparations_for_script(&script),
            vec![original.clone()]
        );
    }
    let unrelated = tcl_names::namespace::SourceNamespaceKey::authored("::unrelated");
    assert_eq!(
        analysis
            .selected_source_in_context(&script, &unrelated)
            .unwrap()
            .expression_preparations_for_script(&script),
        [] as [SourceExpressionPreparation; 0]
    );
    assert_eq!(
        analysis.expression_preparations_for_script(&script),
        preparations
    );
}

#[test]
fn decoded_body_points_remain_in_their_actual_source_instance() {
    crate::install_surfaces();
    let source = "eval \"set x\\x20VALUE\"; list $x";
    let analysis = SourceCommandBindings::analyse(
        source,
        tcl_lexer::LexerConfig::default(),
        tcl_registry::CommandRegistry::build_default().facts(),
    );
    let parent = CommandAllocationSite {
        source: Arc::clone(analysis.source_origin().unwrap()),
        offset: 0,
    };
    let script = analysis
        .executed_script_at(&parent, 0)
        .expect("executed eval operand");
    assert_eq!(script.text.try_text().unwrap(), "set x VALUE");
    assert!(matches!(
        script.mapping,
        tcl_names::origin::ExecutedScriptMapping::Materialised
    ));
    let selected = analysis.selected_source(script).unwrap();
    assert!(
        selected
            .invocation_at_source("set", 0)
            .proved_execution_target()
            .is_some_and(|target| target.registry_backed)
    );
    assert!(
        analysis
            .invocation_at_origin(&script.origin, 0)
            .proved_execution_target()
            .is_some()
    );
    assert_ne!(script.origin, parent.source);
}
