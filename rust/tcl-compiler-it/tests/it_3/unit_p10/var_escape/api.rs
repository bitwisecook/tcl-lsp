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

//! Moved from `tcl-compiler/src/var_escape/api.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::collections::HashMap; // p10-parent-use
use tcl_compiler::command_binding::ir::Module;
// p10-parent-use
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::var_escape::api::*;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_compiler::var_escape::types::ProcEscapeSummary; // p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_core_types::BodyFrameId; // p10-parent-use
use tcl_registry::CommandRegistry;

/// The shipped catalogue projected for Tcl 8.6, the release these
/// fixtures analyse.
fn release_registry() -> CommandRegistry {
    CommandRegistry::build_default()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap())
}

fn summaries(src: &str) -> (Module, HashMap<BodyFrameId, ProcEscapeSummary>) {
    let module = lower_to_ir(src, release_registry().facts());
    let values = analyse_var_escape(&module, true);
    (module, values)
}

fn fixture_key(module: &Module, display: &str) -> BodyFrameId {
    let mut matching = module
        .procedures
        .iter()
        .filter(|(_, body)| body.qualified_name == display);
    let id = *matching.next().expect("authored fixture body").0;
    assert!(matching.next().is_none(), "ambiguous authored fixture body");
    BodyFrameId::Body(id)
}

#[test]
fn implicit_escape_driver_uses_the_retained_actual_registry() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let module = lower_to_ir("info exists literal", registry.facts());
    let implicit = analyse_var_escape(&module, false);
    let explicit = analyse_var_escape_with_registry(&module, false, registry.facts());
    assert_eq!(implicit, explicit);
    let mut detached = module;
    detached.registry_snapshot = None;
    for statement in &mut detached.top_level.statements {
        if let Some(tokens) = statement.tokens_mut() {
            tokens.facts.source_binding = None;
        }
    }
    detached.top_level.command_binding_sites =
        tcl_compiler::command_binding::ir::CommandBindingSites::default();
    assert!(
        analyse_var_escape(&detached, false)
            .values()
            .all(|summary| { summary.dynamic_barrier() && !summary.pure_leaf })
    );
}

#[test]
fn pure_leaf_proc_is_flagged() {
    crate::install_surfaces();
    // A leaf proc that only does pure value computation is pure-leaf.
    let (module, s) = summaries("proc ::add {a b} { return [expr {$a + $b}] }");
    let add = &s[&fixture_key(&module, "::add")];
    assert!(add.pure_leaf, "pure leaf proc should be flagged");
    assert!(add.safe_to_inline());
    assert!(add.safe_to_dce());
    assert!(add.safe_for_frame_elision());
}

#[test]
fn upvar_proc_is_not_pure_leaf() {
    crate::install_surfaces();
    // `upvar` makes the proc observe a caller frame — not pure-leaf.
    let (module, s) = summaries("proc ::setit {name val} { upvar 1 $name v\n set v $val }");
    assert!(
        !s[&fixture_key(&module, "::setit")].pure_leaf,
        "upvar proc must not be pure-leaf"
    );
}

#[test]
fn caller_of_impure_proc_is_downgraded() {
    crate::install_surfaces();
    // `::wrap` is locally pure but calls `::setit` (upvar) — the
    // transitive fixpoint downgrades `::wrap`.
    let (module, s) = summaries(
        "proc ::setit {name val} { upvar 1 $name v\n set v $val }\n\
         proc ::wrap {} { setit x 1 }",
    );
    assert!(!s[&fixture_key(&module, "::setit")].pure_leaf);
    assert!(
        !s[&fixture_key(&module, "::wrap")].pure_leaf,
        "caller of an impure proc must be downgraded, got {:?}",
        s[&fixture_key(&module, "::wrap")].pure_leaf,
    );
}

#[test]
fn caller_of_frameless_builtin_stays_pure_leaf() {
    crate::install_surfaces();
    // Calling only frameless runtime builtins (`puts`) keeps pure-leaf.
    let (module, s) = summaries("proc ::log {} { puts hi }");
    assert!(
        s[&fixture_key(&module, "::log")].pure_leaf,
        "wrapper of a frameless builtin is pure-leaf"
    );
}

#[test]
fn interprocedural_flag_off_keeps_pure_leaf() {
    crate::install_surfaces();
    // The `interprocedural=false` path still runs the intraprocedural
    // pass, so a genuinely pure leaf is flagged without the fixpoint.
    let module = lower_to_ir(
        "proc ::add {a b} { return [expr {$a + $b}] }",
        release_registry().facts(),
    );
    let raw = analyse_var_escape(&module, false);
    assert!(
        raw[&fixture_key(&module, "::add")].pure_leaf,
        "pure leaf flagged with IPA off"
    );
    // And the top level is present under the canonical key.
    assert!(raw.contains_key(&BodyFrameId::Top(module.procedure_ids.module_id())));
}
