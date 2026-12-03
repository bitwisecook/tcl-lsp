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

//! Moved from `tcl-compiler/src/command_binding/cfg_lookup_context.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::ir::CommandBindingSites;
use tcl_compiler::command_binding::*;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::compilation_unit::UnitBuildOptions;
use tcl_names::command::BindingKind;
//
//
//
//

use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_names::namespace::SourceNamespaceKey;

fn native_fixture(
    source: &str,
) -> (
    tcl_vm::Vm,
    CompilationUnit,
    Arc<tcl_registry::model::ContextRegistry>,
) {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let (owner, captured) =
        crate::unit_support::native_entry::captured_native_entry_with_owner(profile);
    let entry = SourceAnalysisEntry {
        native_entry: Some(Arc::new(captured)),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    };
    let unit = CompilationUnit::build_with_context_registry(
        source,
        UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config: tcl_lexer::LexerConfig::for_dialect("tcl8.6"),
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        Arc::clone(&context),
    );
    (owner, unit, context)
}

#[test]
fn original_cfg_binding_replay_keeps_native_move_and_delete_horizons() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let (_owner, unit, context) = native_fixture(
        "rename set saved_set\nsaved_set result VALUE\nrename saved_set {}\nset other VALUE",
    );
    let cfg = &unit.top_level.cfg;
    let original_index = |head: &str, occurrence: usize| {
        cfg.blocks[&cfg.entry]
            .statements
            .iter()
            .enumerate()
            .filter(|(_, statement)| {
                CommandBindingSites::unanimous_statement_source_tokens(
                    &cfg.command_binding_sites,
                    statement,
                )
                .and_then(|tokens| tokens.source_binding())
                .and_then(
                    tcl_compiler::command_binding::SourceInvocationBinding::evaluated_command_word,
                ) == Some(head)
            })
            .nth(occurrence)
            .unwrap()
            .0
    };
    let renamed = original_index("saved_set", 0);
    let after_delete = original_index("set", 0);
    let flow = analyse_command_binding(cfg, context.commands().facts(), &[]);
    assert_eq!(
        flow.binding_at(cfg.entry, renamed, "set").kind,
        BindingKind::Opaque
    );
    assert_eq!(
        flow.binding_at(cfg.entry, renamed, "saved_set").kind,
        BindingKind::Builtin
    );
    assert_eq!(
        flow.binding_at(cfg.entry, after_delete, "saved_set").kind,
        BindingKind::Opaque
    );
    assert!(flow.rebound_names().contains("::set"));
    assert!(flow.rebound_names().contains("::saved_set"));
}

#[test]
fn original_cfg_lookup_uses_per_point_native_namespace_not_reported_function_name() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let (_owner, unit, context) = native_fixture("set result VALUE");
    let mut cfg = unit.top_level.cfg.clone();
    cfg.name = "::unrelated::display_name".into();
    cfg.namespace_context = Some(Box::new(SourceNamespaceKey::authored("::unrelated")));
    let flow = analyse_command_binding(&cfg, context.commands().facts(), &[]);
    assert!(flow.is_original_builtin_at(cfg.entry, 0, "set"));
    assert!(!flow.has_wildcard());
    assert!(flow.rebound_names().is_empty());
}

#[test]
fn original_cfg_lookup_refuses_missing_foreign_and_changed_source_metadata() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let (_owner, unit, context) = native_fixture("set result VALUE");
    let cfg = &unit.top_level.cfg;
    assert!(
        analyse_command_binding(cfg, context.commands().facts(), &[])
            .is_original_builtin_at(cfg.entry, 0, "set")
    );
    let mut erased = cfg.clone();
    erased.command_binding_sites.clear();
    assert!(erased.executed_source.is_some());
    assert_eq!(
        analyse_command_binding(&erased, context.commands().facts(), &[])
            .binding_at(erased.entry, 0, "set")
            .kind,
        BindingKind::Unknown
    );
}

#[test]
fn original_cfg_logical_lookup_keeps_its_positive_owner_separate_from_native_names() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        Arc::clone(&context),
        config,
    );
    let entry = SourceAnalysisEntry::for_logical_source(&input).unwrap();
    let unit = CompilationUnit::build_with_analysis_input(
        "set result VALUE",
        UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    );
    let mut cfg = unit.top_level.cfg.clone();
    let tokens = CommandBindingSites::unanimous_statement_source_tokens(
        &cfg.command_binding_sites,
        &cfg.blocks[&cfg.entry].statements[0],
    )
    .unwrap();
    let original = tokens.source_binding().unwrap();
    assert!(original.original_head_name_input(tokens).is_none());
    cfg.name = "::unrelated::display_name".into();
    assert!(
        analyse_command_binding(&cfg, context.commands().facts(), &[])
            .is_original_builtin_at(cfg.entry, 0, "set")
    );
}
