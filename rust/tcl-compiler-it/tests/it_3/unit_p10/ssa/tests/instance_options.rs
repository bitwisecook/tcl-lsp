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

//! Option writes linked to variables: selected, taint and instance options, and what catalogue roles may not donate.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

fn logical_option_metadata_fixture(
    source: &str,
) -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    tcl_compiler::compilation_unit::CompilationUnit,
) {
    static OPTIONS: &[tcl_registry::hover::OptionSpec] = &[
        tcl_registry::hover::OptionSpec {
            name: "-global",
            value: tcl_registry::hover::OptionValue::global_var_name(),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-local",
            value: tcl_registry::hover::OptionValue::var_name(),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
        tcl_registry::hover::OptionSpec {
            name: "-new",
            value: tcl_registry::hover::OptionValue::global_var_name(),
            surface: Some(tcl_dialect::model::SpecSurface::TCL90_PLUS),
            ..tcl_registry::hover::OptionSpec::DEFAULT
        },
    ];
    let baseline = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let mut registry = baseline
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    registry.insert(tcl_registry::CommandSpec {
        name: "scope-owner",
        options: OPTIONS,
        arity: tcl_registry::Arity::any(),
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let context = std::sync::Arc::new(baseline.with_command_store(std::sync::Arc::new(registry)));
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let entry =
        tcl_compiler::command_binding::SourceAnalysisEntry::for_logical_source(&input).unwrap();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            config,
            dialect: Some(profile),
            defer_top_level: false,
            external_call_sites: None,
            declared_commands: None,
        },
        Some(&entry),
        &input,
    );
    (context, unit)
}

#[test]
fn catalogue_widget_option_roles_do_not_donate_physical_store_proof() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tk").commands();
    let arguments = [".e", "-textvariable", "value"];
    let option = registry
        .get("entry")
        .unwrap()
        .options
        .iter()
        .find(|option| option.name == "-textvariable")
        .unwrap();
    assert!(
        matches!(option.value, tcl_registry::hover::OptionValue::Takes(argument)
            if argument.role == tcl_registry::ArgRole::VarWrite)
    );
    assert_eq!(
        registry.option_variable_scope("entry", &arguments, 2, registry.own_surface_query()),
        Some(tcl_registry::VariableScope::Global)
    );
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        "entry .e -textvariable value",
        registry.facts(),
        false,
    );
    assert!(
        unit.top_level
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .all(|statement| statement.defs.is_empty())
    );
}

#[test]
fn catalogue_instance_options_do_not_manufacture_live_widget_handlers() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tk").commands();
    let invocation = registry
        .resolve_instance_invocation(
            "entry",
            ".e",
            &["configure", "-textvariable", "value"],
            registry.own_surface_query(),
        )
        .expect("catalogue instance assistance");
    assert!(
        invocation
            .semantics
            .traits
            .contains(tcl_registry::Traits::CONFIGURES_INSTANCE_OPTIONS)
    );
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        "entry .e; .e configure -textvariable value",
        registry.facts(),
        false,
    );
    assert!(
        unit.top_level
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .all(|statement| statement.defs.is_empty())
    );
}

#[test]
fn build_ssa_top_level_ordinary_global_set_has_no_bare_alias() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut func = Function::new("::top", "entry");
    let entry = func.entry;
    func.blocks
        .get_mut(&entry)
        .unwrap()
        .statements
        .push(Statement::AssignConst {
            span: Span::new(0, 13),
            name: "::value".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        });
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

    let ssa = build_ssa(&func, reg.facts());
    let absolute = ssa.var_symbol("::value").expect("global spelling interned");
    assert_eq!(
        ssa.blocks[&entry].statements[0].defs.get(&absolute),
        Some(&1)
    );
    assert_eq!(ssa.var_symbol("value"), None);
}

#[test]
fn qualified_catalogue_option_keeps_scope_assistance_without_a_store() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tk").commands();
    let arguments = [".e", "-textvariable", "::ns::value"];
    assert_eq!(
        registry.option_variable_scope("entry", &arguments, 2, registry.own_surface_query()),
        Some(tcl_registry::VariableScope::Global)
    );
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        "namespace eval ns {}; entry .e -textvariable ::ns::value",
        registry.facts(),
        false,
    );
    assert!(
        unit.top_level
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .all(|statement| statement.defs.is_empty())
    );
    assert_eq!(unit.top_level.ssa.var_symbol("value"), None);
}

#[test]
fn build_ssa_global_option_without_absolute_def_has_no_bare_alias() {
    crate::install_surfaces();
    let reg = default_registry();
    let mut func = Function::new("::top", "entry");
    let entry = func.entry;
    func.blocks.get_mut(&entry).unwrap().statements.push(call(
        Span::new(0, 34),
        "entry",
        &[".e", "-textvariable", "value"],
        &[],
    ));
    func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

    let ssa = build_ssa(&func, reg.facts());
    assert_eq!(ssa.var_symbol("::value"), None);
    assert_eq!(ssa.var_symbol("value"), None);
}

#[test]
fn procedure_widget_catalogue_does_not_write_global_or_local_values() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tk").commands();
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_standalone_for(
        "proc make_entry {} {entry .e -textvariable value; .e configure -textvariable value}",
        registry.facts(),
        false,
    );
    let function = unit.function("::make_entry").unwrap();
    assert!(
        function
            .ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .all(|statement| statement.defs.is_empty())
    );
}

/// Rewritten (item 264a): a Tk widget's linked `-textvariable` option names
/// a variable, but the source option schema supplies no physical store, so
/// the built SSA defines nothing for it — directly, through an alias that
/// curries the option, or with the variable captured in the alias. The
/// private `original_instance_option_writes` ordinals and refusals and the
/// private `SsaInvocationContext::normal` check are dropped.
#[test]
fn selected_instance_option_writes_keep_genuine_factory_and_written_receiver() {
    crate::install_surfaces();
    for source in [
        "entry .e; .e configure -textvariable value",
        "entry .e; interp alias {} configureEntry {} .e configure -textvariable; configureEntry value",
        "entry .e; interp alias {} fixed {} .e configure -textvariable captured; fixed",
    ] {
        let (_context, unit) = logical_option_metadata_fixture(source);
        assert!(
            unit.top_level
                .ssa
                .blocks
                .values()
                .flat_map(|block| &block.statements)
                .all(|statement| statement.defs.is_empty()),
            "source option schema supplies no physical store: {source}"
        );
    }
}

/// Rewritten (item 264a): the original name word of a linked option keeps a
/// NUL in its byte key, and the qualified-name recipe selects a different
/// root from it. The private `linked_option_definition_name` and
/// `SsaInvocationContext::normal` checks are dropped.
#[test]
fn logical_linked_option_unicode_nul_retains_complete_qualified_name_data() {
    crate::install_surfaces();
    for source in [
        "info exists \"original_scope::literal\\u0000tail\"",
        "info exists \"original_scope::items\\u0000tail(key)\"",
    ] {
        let (_context, unit) = logical_metadata_fixture(source);
        let tokens = unit.ir_module.top_level.statements[0].tokens().unwrap();
        let binding = tokens.source_binding().unwrap();
        let input = binding.original_written_name_input(tokens, 2).unwrap();
        let key = input.original_word_key().unwrap();
        assert!(key.bytes().contains(&0), "{source}");
        assert_ne!(
            key.policy()
                .recipe()
                .combined_variable_input(key.bytes())
                .root()
                .selected(),
            key.bytes(),
            "{source}"
        );
    }
}
