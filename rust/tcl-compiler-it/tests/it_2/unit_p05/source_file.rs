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

//! Moved from `tcl-unit/src/command_binding/source_file.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;

use tcl_binding::command_binding::SourceCommandBindings;

use tcl_binding::command_binding::*;
use tcl_dialect::model::Family;
use tcl_model::input::TrustedSourceModuleLoader;

fn analyse(source: &str, files: &[TrustedSourceModuleLoader]) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            trusted_source_modules: files,
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

fn loader(text: &str) -> TrustedSourceModuleLoader {
    TrustedSourceModuleLoader::new(
        Family::Tcl,
        "actual.tcl".to_owned(),
        None,
        "file-implementation".to_owned(),
        &Arc::from(text),
    )
}

#[test]
fn loaded_replacement_keeps_the_computed_heads_actual_reference() {
    crate::install_surfaces();
    let source = "proc greet {} {return local}; source actual.tcl; set cmd greet; $cmd";
    let bindings = analyse(source, &[loader("proc greet {} {return loaded}")]);
    let offset = u32::try_from(source.rfind("$cmd").unwrap()).unwrap();
    let call = bindings.invocation_at_source("$cmd", offset);
    let reference = call
        .command_reference("greet")
        .unwrap_or_else(|| panic!("loaded computed head lost its positioned reference: {call:#?}"));
    let definition = reference
        .definition()
        .expect("actual loaded procedure allocation");
    assert!(matches!(
        definition.allocation().site.source.kind(),
        tcl_names::origin::SourceOriginKind::Loaded { .. }
    ));
    assert_eq!(definition.allocation().command, "::greet");
}

#[test]
fn conflicting_or_unselected_file_contract_retains_unknown_execution() {
    crate::install_surfaces();
    let source = "source actual.tcl; loaded";
    for files in [
        vec![],
        vec![loader("proc loaded {} {}"), loader("proc other {} {}")],
    ] {
        let offset = u32::try_from(source.rfind("loaded").unwrap()).unwrap();
        assert!(
            analyse(source, &files)
                .invocation_at_source("loaded", offset)
                .unknown
        );
    }
}

#[test]
fn selected_file_return_preserves_loaded_commands_and_caller_continuation() {
    crate::install_surfaces();
    let source = "source actual.tcl; loaded";
    let bindings = analyse(
        source,
        &[loader("proc loaded {} {return YES}; return DONE")],
    );
    let offset = u32::try_from(source.rfind("loaded").unwrap()).unwrap();
    let call = bindings.invocation_at_source("loaded", offset);
    assert!(call.proved_handler_target().is_some());
    assert!(!call.unknown);
}

#[test]
fn file_error_keeps_prior_installation_on_captured_error_route() {
    crate::install_surfaces();
    let source = "catch {source actual.tcl}; loaded";
    let bindings = analyse(source, &[loader("proc loaded {} {return YES}; error STOP")]);
    let offset = u32::try_from(source.rfind("loaded").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("loaded", offset);
    assert!(
        binding.proved_handler_target().is_some(),
        "unknown={} absent={} targets={:?}",
        binding.unknown,
        binding.may_be_absent,
        binding.targets,
    );
}

fn definition_in(bindings: &SourceCommandBindings, source: &str, head: &str) -> Option<String> {
    let offset = u32::try_from(source.rfind(head).unwrap()).unwrap();
    let call = bindings.invocation_at_source(head, offset);
    let targets = call.command_reference(head)?.definition()?.clone();
    Some(
        match targets.allocation().site.source.kind() {
            tcl_names::origin::SourceOriginKind::Loaded { .. } => "loaded",
            _ => "own",
        }
        .to_owned(),
    )
}

/// `Pick` runs the global procedure under tclsh 8.6.18, 9.0.5 and 9.1.0:
/// `auto_load` only looks for `::n::Pick` once no `Pick` was found.
#[test]
fn an_index_entry_of_the_namespace_does_not_replace_a_command_that_exists() {
    crate::install_surfaces();
    let indexed =
        loader("proc ::n::Pick {} {return near}").with_autoload(vec!["::n::Pick".to_owned()]);
    let source = "proc Pick {} {return global}\nnamespace eval n {Pick}";
    let bindings = analyse(source, std::slice::from_ref(&indexed));
    assert_eq!(
        definition_in(&bindings, source, "Pick").as_deref(),
        Some("own")
    );
    let source = "namespace eval n {Pick}";
    let bindings = analyse(source, &[indexed]);
    assert_eq!(
        definition_in(&bindings, source, "Pick").as_deref(),
        Some("loaded")
    );
}

/// `oo::define Late …` fails with "Late does not refer to an object" there and
/// loads nothing, so the `Late` after it still runs the loader.
#[test]
fn a_definition_of_an_absent_class_loads_no_index_entry() {
    crate::install_surfaces();
    let indexed = loader("proc ::helper {} {return loaded}\noo::class create ::Late {}")
        .with_autoload(vec!["::Late".to_owned()]);
    let source = "catch {oo::define ::Late method m {} {}}\nhelper";
    let bindings = analyse(source, &[indexed]);
    assert_eq!(definition_in(&bindings, source, "helper"), None);
}
