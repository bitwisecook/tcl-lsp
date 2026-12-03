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

//! Moved from `tcl-compiler/src/var_escape/cfg_propagation/known_names.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p10-parent-use
use tcl_compiler::cfg_builder::build_cfg_function_with_upvars_and_config;
use tcl_compiler::cfg_builder::prepare_cfg_context_with_registry;
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::ssa::SsaFunction; // p10-parent-use
use tcl_compiler::ssa::build_ssa;
use tcl_compiler::var_escape::cfg_propagation::known_names::*;
use tcl_registry::CommandRegistry;

fn ssa_of(src: &str) -> SsaFunction {
    let registry = CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let m = lower_to_ir(src, registry.facts());
    let context = prepare_cfg_context_with_registry(&m, registry.facts());
    let cfg = build_cfg_function_with_upvars_and_config(
        "::top",
        &m.top_level,
        true,
        registry.facts(),
        m.plain_command_dispatch,
        context,
        tcl_lexer::LexerConfig::default(),
    );
    build_ssa(&cfg, registry.facts())
}

#[test]
fn collects_names_from_assigns() {
    crate::install_surfaces();
    let s = ssa_of("set foo 1\nset bar 2");
    let names = collect_known_names_from_cfg(std::iter::empty::<String>(), &s);
    assert!(names.contains("foo"));
    assert!(names.contains("bar"));
}

#[test]
fn includes_seeded_params() {
    crate::install_surfaces();
    let s = ssa_of("");
    let names = collect_known_names_from_cfg(["a".to_string(), "b".to_string()], &s);
    assert!(names.contains("a"));
    assert!(names.contains("b"));
}

#[test]
fn captures_branch_uses() {
    crate::install_surfaces();
    // ``if {$x > 0}`` uses ``x``; ``set y 1`` defines ``y``.
    let s = ssa_of("set x 1\nif {$x > 0} { set y 1 }");
    let names = collect_known_names_from_cfg(std::iter::empty::<String>(), &s);
    assert!(names.contains("x"));
    assert!(names.contains("y"));
}

#[test]
fn includes_phi_names_after_merge() {
    crate::install_surfaces();
    // ``$x`` with two writers across the merge block produces a
    // phi at the join — its name should appear in known_names.
    let s = ssa_of("if {1} { set x 1 } else { set x 2 }\nputs $x");
    let names = collect_known_names_from_cfg(std::iter::empty::<String>(), &s);
    assert!(names.contains("x"));
}

#[test]
fn empty_function_only_includes_params() {
    crate::install_surfaces();
    let s = ssa_of("");
    let names = collect_known_names_from_cfg(["only".to_string()], &s);
    assert_eq!(names.len(), 1);
    assert!(names.contains("only"));
}
