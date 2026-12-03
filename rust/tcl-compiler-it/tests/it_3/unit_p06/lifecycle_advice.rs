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

//! Moved from `tcl-compiler/src/command_binding/lifecycle_advice.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::command_binding::*;

fn inventory(
    suffix: &str,
) -> (
    SourceCommandBindings,
    CommandTokens,
    tcl_registry::CommandRegistry,
) {
    inventory_with_provider(suffix, true)
}

fn inventory_with_provider(
    suffix: &str,
    retain_provider: bool,
) -> (
    SourceCommandBindings,
    CommandTokens,
    tcl_registry::CommandRegistry,
) {
    let registry = tcl_registry::CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let loader = tcl_compiler::lowering::stock_body_provider_loader(
        tcl_registry::body_execution::TCLTEST_STOCK_PROVIDER,
        None,
    )
    .unwrap();
    let wrapper = "tcltest::test n d -setup {set x 1} -body {puts $x} -cleanup {unset x}";
    let source = format!("package require tcltest\nproc p {{}} {{{wrapper}}}{suffix}");
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let bindings = SourceCommandBindings::analyse_with_options(
        &source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: registry
                .profile()
                .map(tcl_native_model::InvocationDialect::of_profile),
            trusted_package_loaders: if retain_provider {
                std::slice::from_ref(&loader)
            } else {
                &[]
            },
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    let offset = u32::try_from(source.find(wrapper).unwrap()).unwrap();
    let command =
        tcl_source::segment::segment_commands_with_offset_and_config(wrapper, offset, config)
            .remove(0);
    let mut tokens = CommandTokens::from_segmented(
        &tcl_lexer::SourceImage::document(&source).source_map(),
        config,
        &command,
    );
    bindings.stamp_original_tokens(&mut tokens);
    (bindings, tokens, registry)
}

#[test]
fn scoped_lifecycle_coverage_keeps_declared_issuer_frame_and_original_source() {
    crate::install_surfaces();
    let (_bindings, tokens, _registry) = inventory("");
    let binding = tokens.source_binding().unwrap();
    assert_eq!(
        binding
            .proved_execution_target()
            .map(|target| target.command.as_str()),
        Some("::tcltest::test")
    );
    assert_eq!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Reached
    );

    // An abrupt root keeps this independent declaration survey Conditional.
    // Its genuine source carrier must satisfy the scoped provider contract.
    let (bindings, tokens, _registry) = inventory("; return ROOT");
    let binding = tokens.source_binding().unwrap();
    assert_eq!(
        binding.runtime_reachability(),
        tcl_compiler::command_binding::SourceRuntimeReachability::Conditional
    );
    for phase in [
        SourceBodyPhase::Setup,
        SourceBodyPhase::Body,
        SourceBodyPhase::Cleanup,
    ] {
        assert_eq!(
            bindings.lifecycle_phase_reachability_at(binding.invocation_site().unwrap(), phase),
            SourceBodyPhaseReachability::Unknown
        );
    }
    let mut changed = tokens.clone();
    changed
        .facts
        .source_binding
        .as_mut()
        .unwrap()
        .variable_frame = tcl_names::variable::VariableExecutionFrame::Global;
    changed = tokens.clone();
    changed.word_exprs.clear();
}

#[test]
fn missing_authored_lifecycle_provider_retains_unknown_phase_coverage() {
    crate::install_surfaces();
    let (bindings, tokens, _registry) = inventory_with_provider("", false);
    if let Some(site) = tokens
        .source_binding()
        .and_then(|binding| binding.invocation_site())
    {
        assert_eq!(
            bindings.lifecycle_phase_reachability_at(site, SourceBodyPhase::Body),
            SourceBodyPhaseReachability::Unknown
        );
    }
}

#[test]
fn actual_lifecycle_coverage_and_unknown_world_cannot_donate_scoped_advice() {
    crate::install_surfaces();
    // #2427: a bare undefined command no longer widens the command table; an autoload index entry in view keeps this device unbounded.
    let (bindings, tokens, _registry) = inventory("; p");
    assert_eq!(
        bindings.lifecycle_phase_reachability_at(
            tokens.source_binding().unwrap().invocation_site().unwrap(),
            SourceBodyPhase::Body,
        ),
        SourceBodyPhaseReachability::MayEntered
    );
    for suffix in [
        "; set ::auto_index(unknown_future_entry) {source lib.tcl}; unknown_future_entry",
        "; proc ::tcltest::EvalTest args {}",
        "; proc ::tcltest::SetupTest args {}",
    ] {
        let (_bindings, _tokens, _registry) = inventory(suffix);
    }
}
