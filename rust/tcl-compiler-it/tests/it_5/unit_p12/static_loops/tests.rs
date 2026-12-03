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

//! Moved from `tcl-compiler/src/static_loops.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::IfClause;
use tcl_compiler::command_binding::ir::Script;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir::SwitchArm;
use tcl_compiler::command_binding::ir::SwitchMode;
use tcl_compiler::expr_parser::parse_expr;
use tcl_compiler::static_loops::*;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_values::expr::FoldPolicy;
use tcl_values::lattice::ConstValue as StaticValue;

fn registry() -> CommandRegistry {
    CommandRegistry::build_default()
}

fn sp() -> Span {
    Span::new(0, 0)
}

fn empty_script() -> Script {
    Script::new()
}

fn script_of(stmts: Vec<Statement>) -> Script {
    let mut s = Script::new();
    for st in stmts {
        s.statements.push(st);
    }
    s
}

fn assign_const(name: &str, value: &str) -> Statement {
    Statement::AssignConst {
        span: sp(),
        name: name.into(),
        name_braced: false,
        value: value.into(),
        value_span: None,
    }
}

fn incr(name: &str, amount: Option<&str>) -> Statement {
    Statement::Incr {
        span: sp(),
        name: name.into(),
        name_braced: false,
        amount: amount.map(String::from),
        amount_braced: false,
        safe_on_uninit: false,
    }
}

/// The simulator's `incr` is the registry's route: a leading-zero
/// counter reads as octal up to 8.6 and decimal from 9.0, and a profile
/// naming no release (the lenient `tcl`) cannot simulate it at all.
/// `f5-irules` counts as its declared 8.4 base does (ruling 8): tclsh
/// 8.4 to 9.1 all end the loop at 20.
#[test]
fn simulated_incr_reads_the_counter_under_the_release() {
    crate::install_surfaces();
    let for_stmt = Statement::For {
        span: sp(),
        init: script_of(vec![assign_const("i", "010")]),
        init_span: sp(),
        condition: parse_expr("$i < 20", None),
        condition_span: sp(),
        next: script_of(vec![incr("i", None)]),
        next_span: sp(),
        body: empty_script(),
        body_span: sp(),
        raw_args: Vec::new(),
        raw_tokens: None,
        condition_base: None,
    };
    let under = |dialect: &str| {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        summarise_for_statement(
            &for_stmt,
            &StaticEnv::new(),
            100,
            LoopSemantics {
                policy: FoldPolicy::from_registry(registry.facts()),
                registry: registry.facts(),
            },
        )
        .map(|env| env.get("i").cloned())
    };
    assert_eq!(under("tcl8.6"), Some(Some(StaticValue::int(20))));
    assert_eq!(under("tcl9.0"), Some(Some(StaticValue::int(20))));
    assert_eq!(under("f5-irules"), Some(Some(StaticValue::int(20))));
    assert_eq!(under("tcl"), None, "no release: the counter is ambiguous");
}

// summarise_static_for

#[test]
fn summarise_counts_iterations_to_five() {
    crate::install_surfaces();
    // for {set i 0} {$i < 5} {incr i} { /* nothing */ }
    let init = script_of(vec![assign_const("i", "0")]);
    let cond = parse_expr("$i < 5", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = empty_script();
    let env = summarise_static_for(
        &init,
        &cond,
        &next_script,
        &body,
        &StaticEnv::new(),
        1000,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    )
    .expect("summarised");
    assert_eq!(env.get("i"), Some(&StaticValue::int(5)));
}

#[test]
fn summarise_body_accumulates_counter() {
    crate::install_surfaces();
    // for {set i 0; set total 0} {$i < 3} {incr i} { incr total }
    let init = script_of(vec![assign_const("i", "0"), assign_const("total", "0")]);
    let cond = parse_expr("$i < 3", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = script_of(vec![incr("total", None)]);
    let env = summarise_static_for(
        &init,
        &cond,
        &next_script,
        &body,
        &StaticEnv::new(),
        1000,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    )
    .expect("summarised");
    assert_eq!(env.get("total"), Some(&StaticValue::int(3)));
    assert_eq!(env.get("i"), Some(&StaticValue::int(3)));
}

#[test]
fn summarise_respects_iteration_cap() {
    crate::install_surfaces();
    let init = script_of(vec![assign_const("i", "0")]);
    let cond = parse_expr("$i < 10000", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = empty_script();
    let result = summarise_static_for(
        &init,
        &cond,
        &next_script,
        &body,
        &StaticEnv::new(),
        100,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    );
    assert!(result.is_none(), "should exceed the 100-iter cap");
}

#[test]
fn summarise_unsupported_statement_returns_none() {
    crate::install_surfaces();
    // Body contains a `Call` → out of the supported subset.
    let init = script_of(vec![assign_const("i", "0")]);
    let cond = parse_expr("$i < 3", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = script_of(vec![Statement::Call {
        span: sp(),
        command: "puts".into(),
        canonical_command: None,
        args: vec!["$i".into()],
        defs: Vec::new(),
        reads: Vec::new(),
        reads_own_defs: false,
        safe_on_uninit: false,
        tokens: None,
        foreach_groups: None,
    }]);
    assert!(
        summarise_static_for(
            &init,
            &cond,
            &next_script,
            &body,
            &StaticEnv::new(),
            1000,
            LoopSemantics {
                policy: FoldPolicy::default(),
                registry: registry().facts()
            }
        )
        .is_none()
    );
}

/// `switch $mode { a {set v 1} default {set v 9} }` — shared by the
/// switch-dispatch case and its unresolvable-subject counterpart.
fn mode_switch() -> Statement {
    mode_switch_with(&[], SwitchMode::Exact, false, "a")
}

/// `switch <options> $mode { <pattern> {set v 1} default {set v 9} }` as
/// the lowering records it: the words as written with how each was
/// delimited, beside the arms and the mode the options select.
fn mode_switch_with(options: &[&str], mode: SwitchMode, nocase: bool, pattern: &str) -> Statement {
    let list = format!("{pattern} {{set v 1}} default {{set v 9}}");
    let raw_args: Vec<String> = options
        .iter()
        .copied()
        .chain(["$mode", list.as_str()])
        .map(str::to_owned)
        .collect();
    let mut braced = vec![false; raw_args.len()];
    if let Some(last) = braced.last_mut() {
        *last = true;
    }
    Statement::Switch {
        subject_braced: false,
        raw_arg_braced: braced,
        raw_arg_quoted: vec![false; raw_args.len()],
        command: "switch".into(),
        span: sp(),
        subject: "$mode".into(),
        subject_span: sp(),
        arms: vec![SwitchArm {
            pattern: pattern.into(),
            pattern_braced: true,
            pattern_span: sp(),
            body: Some(script_of(vec![assign_const("v", "1")])),
            body_span: Some(sp()),
            fallthrough: false,
        }],
        default_body: Some(script_of(vec![assign_const("v", "9")])),
        default_span: None,
        mode,
        nocase,
        raw_args,
        patterns_braced: true,
    }
}

/// What `v` holds after `switch <options> $mode …` runs once with
/// `mode` set to `value` under Tcl 8.6, or `None` where the simulation
/// gives up.
fn v_after(switch: Statement, value: &str) -> Option<StaticValue> {
    let body = script_of(vec![switch]);
    let init = script_of(vec![assign_const("i", "0"), assign_const("mode", value)]);
    summarise_static_for(
        &init,
        &parse_expr("$i < 1", None),
        &script_of(vec![incr("i", None)]),
        &body,
        &StaticEnv::new(),
        1000,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: tcl_registry::model::ingress::static_context_for("tcl8.6")
                .commands()
                .facts(),
        },
    )?
    .remove("v")
}

#[test]
fn summarise_resolves_if_else_branch_in_body() {
    crate::install_surfaces();
    // for {set i 0} {$i < 3} {incr i} {
    //     if {$i == 1} {set x 10} else {set x 20}
    // }  →  i ends at 3; the last iteration (i = 2) takes the else.
    let init = script_of(vec![assign_const("i", "0")]);
    let cond = parse_expr("$i < 3", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = script_of(vec![Statement::If {
        span: sp(),
        clauses: vec![IfClause {
            condition: parse_expr("$i == 1", None),
            condition_span: sp(),
            body: script_of(vec![assign_const("x", "10")]),
            body_span: sp(),
            condition_base: None,
        }],
        else_body: Some(script_of(vec![assign_const("x", "20")])),
        else_span: None,
    }]);
    let env = summarise_static_for(
        &init,
        &cond,
        &next_script,
        &body,
        &StaticEnv::new(),
        1000,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    )
    .expect("summarised");
    assert_eq!(env.get("i"), Some(&StaticValue::int(3)));
    assert_eq!(env.get("x"), Some(&StaticValue::int(20)));
}

#[test]
fn summarise_resolves_switch_dispatch_in_body() {
    crate::install_surfaces();
    // for {set i 0; set mode a} {$i < 1} {incr i} { switch … } → v = 1.
    let init = script_of(vec![assign_const("i", "0"), assign_const("mode", "a")]);
    let cond = parse_expr("$i < 1", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = script_of(vec![mode_switch()]);
    let env = summarise_static_for(
        &init,
        &cond,
        &next_script,
        &body,
        &StaticEnv::new(),
        1000,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    )
    .expect("summarised");
    assert_eq!(env.get("v"), Some(&StaticValue::int(1)));
}

/// The simulator runs the command's own selection, so the mode its
/// options select is honoured where it had compared every pattern as a
/// string: `-glob` matches `a*`, `-exact` does not, `-nocase` folds
/// case, `-regexp` runs the engine, and a `-` body supplies the next.
#[test]
fn summarise_honours_the_mode_of_a_switch() {
    crate::install_surfaces();
    let taken = Some(StaticValue::int(1));
    let default = Some(StaticValue::int(9));
    let cases = [
        (
            &["-glob", "--"][..],
            SwitchMode::Glob,
            false,
            "a*",
            "abc",
            &taken,
        ),
        (
            &["-exact", "--"],
            SwitchMode::Exact,
            false,
            "a*",
            "abc",
            &default,
        ),
        (
            &["-nocase", "--"],
            SwitchMode::Exact,
            true,
            "ABC",
            "abc",
            &taken,
        ),
        (
            &["-regexp", "--"],
            SwitchMode::Regexp,
            false,
            "^a.c$",
            "abc",
            &taken,
        ),
        (
            &["-regexp", "--"],
            SwitchMode::Regexp,
            false,
            "^b",
            "abc",
            &default,
        ),
    ];
    for (options, mode, nocase, pattern, value, expected) in cases {
        assert_eq!(
            v_after(mode_switch_with(options, mode, nocase, pattern), value),
            *expected,
            "{options:?} {pattern} against {value}"
        );
    }
}

/// A statement whose words the lowering did not record, or whose subject
/// the environment cannot state, is outside the supported subset.
#[test]
fn summarise_bails_where_the_selection_is_not_made() {
    crate::install_surfaces();
    let mut unrecorded = mode_switch();
    if let Statement::Switch { raw_args, .. } = &mut unrecorded {
        raw_args.clear();
    }
    assert_eq!(v_after(unrecorded, "a"), None);
    // The separate-words form: a literal pattern word selects, and a
    // pattern the command would substitute is no value to match.
    let inline = |pattern: &str| {
        let mut statement = mode_switch();
        if let Statement::Switch {
            raw_args,
            raw_arg_braced,
            raw_arg_quoted,
            patterns_braced,
            ..
        } = &mut statement
        {
            *raw_args = ["$mode", pattern, "set v 1", "default", "set v 9"]
                .map(str::to_owned)
                .to_vec();
            *raw_arg_braced = vec![false, false, true, false, true];
            *raw_arg_quoted = vec![false; 5];
            *patterns_braced = false;
        }
        statement
    };
    assert_eq!(v_after(inline("a"), "a"), Some(StaticValue::int(1)));
    assert_eq!(v_after(inline("$pat"), "a"), None);
}

#[test]
fn summarise_bails_on_unresolvable_switch_subject() {
    crate::install_surfaces();
    // `$mode` is never set, so the subject can't resolve → summary bails.
    let init = script_of(vec![assign_const("i", "0")]);
    let cond = parse_expr("$i < 1", None);
    let next_script = script_of(vec![incr("i", None)]);
    let body = script_of(vec![mode_switch()]);
    let result = summarise_static_for(
        &init,
        &cond,
        &next_script,
        &body,
        &StaticEnv::new(),
        1000,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    );
    assert!(result.is_none(), "unresolvable switch subject should bail");
}

#[test]
fn summarise_forwards_for_statement_helper() {
    crate::install_surfaces();
    let for_stmt = Statement::For {
        span: sp(),
        init: script_of(vec![assign_const("i", "0")]),
        init_span: sp(),
        condition: parse_expr("$i < 2", None),
        condition_span: sp(),
        next: script_of(vec![incr("i", None)]),
        next_span: sp(),
        body: empty_script(),
        body_span: sp(),
        raw_args: Vec::new(),
        raw_tokens: None,
        condition_base: None,
    };
    let env = summarise_for_statement(
        &for_stmt,
        &StaticEnv::new(),
        100,
        LoopSemantics {
            policy: FoldPolicy::default(),
            registry: registry().facts(),
        },
    )
    .expect("summarised");
    assert_eq!(env.get("i"), Some(&StaticValue::int(2)));
}
