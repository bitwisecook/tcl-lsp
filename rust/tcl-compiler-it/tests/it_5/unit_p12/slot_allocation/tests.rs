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

//! Moved from `tcl-unit/src/slot_allocation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashSet;
use tcl_binding::command_binding::cfg;
use tcl_lowering::slot_allocation::*;
use tcl_lowering::ssa::SsaFunction;
use tcl_registry::CommandRegistry;

/// Lower `src`, build the analysis CFG for the named proc and its SSA.
/// `proc` uniquely labels the authored body fixture.
fn function(src: &str, proc: &str) -> (cfg::Function, SsaFunction, &'static CommandRegistry) {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let (context, unit) = supplied_function(src);
    assert!(std::sync::Arc::ptr_eq(registry, context.commands()));
    let body = unit
        .procedures
        .values()
        .find(|body| body.name == proc)
        .unwrap_or_else(|| panic!("proc {proc} not lowered"));
    let cfg = tcl_core_types::Shared::into_inner(body.cfg.clone());
    let ssa = tcl_core_types::Shared::into_inner(body.ssa.clone());
    (cfg, ssa, registry)
}

fn supplied_function(
    source: &str,
) -> (
    std::sync::Arc<tcl_registry::model::ContextRegistry>,
    tcl_unit::compilation_unit::CompilationUnit,
) {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let unit = tcl_unit::compilation_unit::CompilationUnit::build_with_analysis_input(
        source,
        tcl_unit::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    (context, unit)
}

/// Names live out of any block of `::p` in `src`, through the public
/// `live_out_by_name`. The fixtures branch before their `return`, so what
/// the return terminator reads is live out of the blocks that reach it.
fn live_out_names(src: &str) -> HashSet<String> {
    let (cfg, ssa, registry) = function(src, "::p");
    live_out_by_name(&cfg, &ssa, registry.facts())
        .into_values()
        .flatten()
        .collect()
}

#[test]
fn retained_terminator_read_selects_the_original_ssa_cell() {
    crate::install_surfaces();
    let live = live_out_names(
        "proc p {} {set value DATA; set unrelated OTHER; if {$::c} {puts x}; return $value}",
    );
    assert!(live.contains("value"), "{live:?}");
    assert!(!live.contains("unrelated"), "{live:?}");
}

#[test]
fn retained_array_root_read_keeps_its_known_members_live() {
    crate::install_surfaces();
    let live = live_out_names(
        "proc p {} {set a(k) FIRST; set a(j) SECOND; if {$::c} {puts x}; return [array get a]}",
    );
    assert!(
        live.iter().any(|name| name == "a" || name == "a(k)"),
        "{live:?}"
    );
    assert!(
        live.iter().any(|name| name == "a" || name == "a(j)"),
        "{live:?}"
    );
}
