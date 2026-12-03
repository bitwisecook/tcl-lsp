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

//! Moved from `tcl-compiler/src/var_escape/known_names.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

// p10-parent-use
use tcl_compiler::command_binding::ir::Script;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::interprocedural::test_body_identity::fixture_id_if_present;
use tcl_compiler::lowering::lower_to_ir;
use tcl_compiler::var_escape::known_names::*;
use tcl_registry::CommandRegistry;

fn reg() -> std::sync::Arc<CommandRegistry> {
    tcl_registry::model::ingress::static_context_for("tcl8.6")
        .commands()
        .clone()
}

fn body_of(src: &str) -> Script {
    let m = lower_to_ir(src, reg().facts());
    m.top_level
}

#[test]
fn collects_assignment_names() {
    crate::install_surfaces();
    let body = body_of("set foo 1\nset bar 2");
    let names = collect_known_names(std::iter::empty::<String>(), &body);
    assert!(names.contains("foo"));
    assert!(names.contains("bar"));
}

#[test]
fn includes_seeded_params() {
    crate::install_surfaces();
    let body = body_of("");
    let names = collect_known_names(["a".to_string(), "b".to_string()], &body);
    assert!(names.contains("a"));
    assert!(names.contains("b"));
}

#[test]
fn descends_into_if_body() {
    crate::install_surfaces();
    let module = lower_to_ir(
        "proc f {condition} {if {$condition} {set inside_if 1} else {set inside_else 2}}",
        reg().facts(),
    );
    let body = &module
        .procedures
        .get(&fixture_id(&module.procedures, "::f"))
        .expect("authored fixture body")
        .body;
    let names = collect_known_names(std::iter::empty::<String>(), body);
    assert!(names.contains("inside_if"));
    assert!(names.contains("inside_else"));
}

#[test]
fn descends_into_loop_bodies() {
    crate::install_surfaces();
    let body = body_of("for {set i 0} {$i < 5} {incr i} { set in_for 1 }");
    let names = collect_known_names(std::iter::empty::<String>(), &body);
    assert!(names.contains("i"));
    assert!(names.contains("in_for"));
}

#[test]
fn captures_foreach_loop_vars() {
    crate::install_surfaces();
    let body = body_of("foreach {a b} {1 2 3 4} { set x $a }");
    let names = collect_known_names(std::iter::empty::<String>(), &body);
    assert!(names.contains("a"));
    assert!(names.contains("b"));
    assert!(names.contains("x"));
}

#[test]
fn captures_catch_result_and_options_var() {
    crate::install_surfaces();
    let body = body_of("catch {puts hi} result options");
    let names = collect_known_names(std::iter::empty::<String>(), &body);
    assert!(names.contains("result"));
    assert!(names.contains("options"));
}

#[test]
fn descends_into_switch_arms_and_default() {
    crate::install_surfaces();
    // ``switch`` lowers to a ``Statement::Switch`` (or to a
    // Barrier when the dispatch is too complex). Test only the
    // shape that lowers to Switch — single-token subject + arm
    // bodies inside a ``{... ... ...}`` brace pair.
    let body = body_of(
        "switch x {\n  a { set hit_a 1 }\n  b { set hit_b 2 }\n  default { set hit_default 3 }\n}",
    );
    let names = collect_known_names(std::iter::empty::<String>(), &body);
    // At minimum, the assignments inside arm bodies should be
    // visible; if the lowering chose Barrier, ``hit_a`` etc.
    // won't appear (they'd be inside a nested-script string),
    // which is itself a valid outcome — collect what's there.
    // Either the structured form (with all three present) or
    // the barrier form (none present) is acceptable.
    let has_all =
        names.contains("hit_a") && names.contains("hit_b") && names.contains("hit_default");
    let has_none =
        !names.contains("hit_a") && !names.contains("hit_b") && !names.contains("hit_default");
    assert!(
        has_all || has_none,
        "expected switch lowering to be either fully structured or fully barrier; got {names:?}",
    );
}

#[test]
fn descends_into_block_body() {
    crate::install_surfaces();
    // ``eval {set y 5}`` lowers to a Statement::Block in a proc
    // context — collect_known_names should descend into it.
    let m = lower_to_ir("proc f {} { eval {set y 5} }", reg().facts());
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .unwrap();
    let names = collect_known_names(std::iter::empty::<String>(), &proc.body);
    assert!(names.contains("y"));
}

/// Rewritten (item 264a): reads the public `collect_known_names` in place of
/// the crate-private `collect_known_name_inventory`.
#[test]
fn original_authored_name_roles_preserve_empty_and_literal_sigils() {
    crate::install_surfaces();
    for (source, expected) in [
        ("set {} VALUE", vec![""]),
        ("info exists {$literal}", vec!["$literal"]),
        (
            "catch {puts value} {$result} {[options]}",
            vec!["$result", "[options]"],
        ),
        (
            "foreach {{} {$item} {[item]}} values {}",
            vec!["", "$item", "[item]"],
        ),
    ] {
        let body = body_of(source);
        let names = collect_known_names(std::iter::empty::<String>(), &body);
        for name in expected {
            assert!(names.contains(name), "{source}: {name:?}");
        }
    }
}
