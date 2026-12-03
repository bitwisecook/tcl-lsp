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
use tcl_compiler::expr_ast::ExprNode;
use tcl_compiler::ir_helpers::*;
use tcl_registry::CommandRegistry;

#[test]
fn standalone_expression_write_names_preserve_literal_operand_data() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    for (source, expected) in [
        ("[set {$literal} 1]", "$literal"),
        ("[set {} 1]", ""),
        ("[catch {set {$literal} 1}]", "$literal"),
    ] {
        let expression = ExprNode::Command {
            text: source.to_owned(),
            start: 0,
            end: u32::try_from(source.len()).unwrap(),
        };
        let names = defs_from_expr(&expression, registry.facts());
        assert!(
            names.iter().any(|name| name == expected),
            "{source}: {names:?}"
        );
        assert!(!names.iter().any(|name| name == "literal"));
    }
    let expression = ExprNode::Command {
        text: "[set $selector 1]".to_owned(),
        start: 0,
        end: 17,
    };
    assert!(
        !defs_from_expr(&expression, registry.facts())
            .iter()
            .any(|name| name == "selector")
    );
}

#[test]
fn defs_from_expr_set_command() {
    crate::install_surfaces();
    let reg = CommandRegistry::build_default();
    let expr = ExprNode::Command {
        text: "[set x 1]".into(),
        start: 0,
        end: 9,
    };
    let d = defs_from_expr(&expr, reg.facts());
    assert!(
        d.contains(&"x".to_string()),
        "should find set's VarWrite; got {d:?}"
    );
}

/// The variables a condition's command substitution may write, through the
/// public `ir_helpers::defs_from_expr` (the `#[cfg(test)]`
/// `condition_command_out_vars` it replaces has no production caller).
fn cond_out_vars(cmd_text: &str) -> Vec<String> {
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let expr = tcl_compiler::ExprNode::Command {
        text: format!("[{cmd_text}]"),
        start: 0,
        end: 0,
    };
    tcl_compiler::ir_helpers::defs_from_expr(&expr, registry.facts())
}

/// The registry's `ArgRole::VarWrite` query must answer for every command
/// a `catch` / `scan` / `gets` / `regexp` name list would cover.
#[test]
fn registry_query_covers_the_deleted_hardcoded_four() {
    crate::install_surfaces();
    for (cmd_text, expected) in [
        ("catch {error x} msg opts", vec!["msg", "opts"]),
        ("scan $t {%d %d} a b", vec!["a", "b"]),
        ("gets $fp line", vec!["line"]),
        ("regexp {(a)(b)} $s m p q", vec!["m", "p", "q"]),
        // The switch-skipping the hand-rolled `regexp` loop did by hand
        // is the registry resolver's job now.
        ("regexp -nocase -- $re $s m", vec!["m"]),
    ] {
        let got = cond_out_vars(cmd_text);
        for name in &expected {
            assert!(
                got.iter().any(|v| v == name),
                "`{cmd_text}` must still yield `{name}`; got {got:?}"
            );
        }
    }
}

/// A `Plain` body (`catch`'s script) runs in the caller's own frame, so
/// its writes are harvested; a destroyer is not a definition.
#[test]
fn condition_out_vars_descends_plain_bodies_but_skips_destroyers() {
    crate::install_surfaces();
    let got = cond_out_vars("catch {set inner 1} msg");
    assert!(got.iter().any(|v| v == "inner"), "got {got:?}");
    assert!(got.iter().any(|v| v == "msg"), "got {got:?}");

    // tclsh 9.0.4 / 8.6.14:
    // `proc t {} {if {[catch {unset gone}]} {puts $gone}}`
    // `catch {t} err` → 1, err → `can't read "gone": no such variable`
    let got = cond_out_vars("catch {unset gone}");
    assert!(
        !got.iter().any(|v| v == "gone"),
        "`unset` destroys rather than defines; got {got:?}"
    );
}

/// A dynamic target contributes no *name* — `push_out_var` only accepts a
/// bare identifier, so `set $n 1` in a condition stays silent rather than
/// inventing a def called `n`.
#[test]
fn condition_out_vars_ignores_a_dynamic_target() {
    crate::install_surfaces();
    let got = cond_out_vars("set $n 1");
    assert_eq!(got.len(), 0, "got {got:?}");
}

/// A command word that is itself a substitution names
/// an unknown command, so nothing may be harvested from it — not even when
/// its *content* spelling collides with a builtin.
///
/// tclsh 9.0.4 / 8.6.14: `proc f {set} {if {[$set length foo]} {puts
/// $length}}; f string` runs `string length foo` and then errors
/// `can't read "length": no such variable`.
#[test]
fn condition_out_vars_ignores_a_substituted_command_head() {
    crate::install_surfaces();
    for cmd_text in ["$set length foo", "$catch {error x} msg", "[pick] $fp line"] {
        let got = cond_out_vars(cmd_text);
        assert_eq!(
            got.len(),
            0,
            "`{cmd_text}` has a computed head; nothing is knowable about \
what it writes, got {got:?}"
        );
    }
}

/// TP control for the pair above: the same words under a *literal* head
/// keep harvesting, so the guard keys on substitution rather than on the
/// spelling.
#[test]
fn condition_out_vars_still_harvests_a_literal_head() {
    crate::install_surfaces();
    assert!(
        cond_out_vars("set length foo")
            .iter()
            .any(|v| v == "length")
    );
    assert!(
        cond_out_vars("catch {error x} msg")
            .iter()
            .any(|v| v == "msg")
    );
    assert!(cond_out_vars("gets $fp line").iter().any(|v| v == "line"));
}

#[test]
fn variable_write_projection_marks_expanded_set_opaque() {
    crate::install_surfaces();
    assert_eq!(cond_out_vars("set {*}{x 99}"), [] as [String; 0]);
}

#[test]
fn variable_write_projection_keeps_all_trailing_regexp_targets() {
    crate::install_surfaces();
    assert_eq!(
        cond_out_vars("regexp {(a)(b)} ab whole first second"),
        ["whole", "first", "second"]
    );
}

#[test]
fn compiled_word_surfaces_only_execute_when_unbraced() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let defs = |braced| {
        tcl_compiler::ir_helpers::defs_from_expr(
            &tcl_compiler::ExprNode::CompiledWord {
                text: "prefix[set x 1]".into(),
                braced,
            },
            registry.facts(),
        )
    };
    assert_eq!(defs(false), ["x"]);
    assert_eq!(defs(true), [] as [String; 0]);
}
