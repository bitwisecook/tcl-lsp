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

//! The solver end to end: φ joins, executable edges, constant branches, loop summaries and widening across aliases and up-frames.

use super::*;
use tcl_compiler::command_binding::ir::Statement;
use tcl_values::expr::FoldPolicy;

#[test]
fn sccp_marks_entry_executable_and_propagates_const() {
    crate::install_surfaces();
    // entry: set x 42
    let mut f = Function::new("::top", "entry");
    let entry = f.entry;
    f.blocks.get_mut(&entry).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    let mut ssa = make_ssa(&f, vec![]);
    let stmt = assign_const_stmt(&mut ssa, "x", "42", 1);
    ssa.blocks.get_mut(&entry).unwrap().statements.push(stmt);
    let x = ssa.var_symbol("x").unwrap();

    let r = sccp_no_traces(&f, &ssa, None, FoldPolicy::default());
    assert!(r.executable_blocks.contains(&entry));
    assert_eq!(
        r.values.get(&(x, 1)),
        Some(&LatticeValue::Const(ConstValue::int(42)))
    );
}

#[test]
fn sccp_constant_branch_detected_and_taken_target_marked() {
    crate::install_surfaces();
    // entry: branch on literal "1" → true → "t", false → "e"
    let mut f = Function::new("::top", "entry");
    let entry = f.entry;
    let t = block(&mut f, "t");
    let e = block(&mut f, "e");
    f.blocks.get_mut(&entry).unwrap().terminator = Some(branch(literal("1"), t, e));
    f.blocks.get_mut(&t).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    f.blocks.get_mut(&e).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    let ssa = make_ssa(&f, vec![]);

    let r = sccp_no_traces(&f, &ssa, None, FoldPolicy::default());
    assert!(r.executable_blocks.contains(&t));
    assert!(!r.executable_blocks.contains(&e));
    assert_eq!(r.constant_branches.len(), 1);
    let cb = &r.constant_branches[0];
    assert!(cb.value);
    assert_eq!(cb.taken_target, "t");
    assert_eq!(cb.not_taken_target, "e");
}

#[test]
fn sccp_false_branch_prunes_true_target() {
    crate::install_surfaces();
    let mut f = Function::new("::top", "entry");
    let entry = f.entry;
    let t = block(&mut f, "t");
    let e = block(&mut f, "e");
    f.blocks.get_mut(&entry).unwrap().terminator = Some(branch(literal("0"), t, e));
    f.blocks.get_mut(&t).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    f.blocks.get_mut(&e).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    let ssa = make_ssa(&f, vec![]);

    let r = sccp_no_traces(&f, &ssa, None, FoldPolicy::default());
    assert!(!r.executable_blocks.contains(&t));
    assert!(r.executable_blocks.contains(&e));
}

#[test]
fn sccp_unknown_branch_executes_both_targets() {
    crate::install_surfaces();
    // Var reference — lattice value defaults to Unknown → decision None.
    let mut f = Function::new("::top", "entry");
    let entry = f.entry;
    let t = block(&mut f, "t");
    let e = block(&mut f, "e");
    let cond = ExprNode::Var {
        text: "$z".into(),
        name: "z".into(),
        start: 0,
        end: 2,
    };
    f.blocks.get_mut(&entry).unwrap().terminator = Some(branch(cond, t, e));
    f.blocks.get_mut(&t).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    f.blocks.get_mut(&e).unwrap().terminator = Some(Terminator::Return {
        value: None,
        value_word: None,
        span: None,
        expr: None,
        expr_base: None,
        tokens: None,
        braced: false,
    });
    let ssa = make_ssa(&f, vec![]);

    let r = sccp_no_traces(&f, &ssa, None, FoldPolicy::default());
    assert!(r.executable_blocks.contains(&t));
    assert!(r.executable_blocks.contains(&e));
    assert_eq!(
        r.constant_branches,
        [] as [tcl_compiler::sccp::ConstantBranch; 0]
    );
}

/// A condition resolves a nested pure command through the driver's
/// services: with `acc` the constant `foobar`, `[string length $acc] ==
/// 6` is true (tclsh 8.4 to 9.1 take the branch); with `acc` a
/// parameter nothing is known and the branch stays open.
#[test]
fn evaluate_branch_resolves_a_nested_command() {
    crate::install_surfaces();
    let known = "proc ::p {} {\n set acc foobar\n if {[string length $acc] == 6} { return 1 } else { return 0 }\n}";
    let unit = cu(known);
    let f = unit.function("::p").unwrap();
    let result = sccp_pristine(&f.cfg, &f.ssa, FoldPolicy::default());
    assert!(
        result
            .constant_branches
            .iter()
            .any(|branch| branch.value && branch.condition.contains("string length")),
        "{:?}",
        result.constant_branches
    );
    let open =
        "proc ::p {acc} {\n if {[string length $acc] == 6} { return 1 } else { return 0 }\n}";
    let unit = cu(open);
    let f = unit.function("::p").unwrap();
    let result = sccp_pristine(&f.cfg, &f.ssa, FoldPolicy::default());
    assert!(
        result.constant_branches.is_empty(),
        "{:?}",
        result.constant_branches
    );
}

#[test]
fn sccp_folds_post_loop_branch_via_static_summary() {
    crate::install_surfaces();
    // After `for {set i 0} {$i < 10} {incr i} {}` tclsh leaves `i == 10`,
    // so the following `if {$i == 10}` is statically true. SCCP cannot fold
    // a loop-carried phi, but the static-loop summary simulates the loop
    // and folds the branch. Verified against tclsh 8.4-9.0 (i == 10, and
    // the accumulator j == 5, hold after the loops).
    let c = cu(
        "proc ::p {} { for {set i 0} {$i < 10} {incr i} {}\n if {$i == 10} { return yes } else { return no } }",
    );
    let fu = c.function("::p").unwrap();
    let r = sccp_no_traces(&fu.cfg, &fu.ssa, None, FoldPolicy::default());
    let cb = r
        .constant_branches
        .iter()
        .find(|cb| cb.condition.contains("$i == 10"))
        .expect("post-loop branch must fold via the static-loop summary");
    assert!(cb.value, "i == 10 after the loop, so the branch is true");

    // Body side effects are simulated too: j accumulates to 5.
    let ca = cu(
        "proc ::a {} { set j 0\n for {set k 5} {$k > 0} {incr k -1} { incr j }\n if {$j == 5} { return yes } else { return no } }",
    );
    let fa = ca.function("::a").unwrap();
    let ra = sccp_no_traces(&fa.cfg, &fa.ssa, None, FoldPolicy::default());
    let cba = ra
        .constant_branches
        .iter()
        .find(|cb| cb.condition.contains("$j == 5"))
        .expect("accumulator branch must fold via the static-loop summary");
    assert!(cba.value, "j == 5 after the loop");

    // A loop with an unknown (parameter) bound cannot be summarised, so the
    // post-loop branch stays unfolded (conservative).
    let cq = cu(
        "proc ::q {n} { for {set i 0} {$i < $n} {incr i} {}\n if {$i == 10} { return yes } else { return no } }",
    );
    let fq = cq.function("::q").unwrap();
    let rq = sccp_no_traces(&fq.cfg, &fq.ssa, None, FoldPolicy::default());
    assert!(
        !rq.constant_branches
            .iter()
            .any(|cb| cb.condition.contains("$i == 10")),
        "an unknown loop bound must not fold the post-loop branch"
    );
}

#[test]
fn sccp_foreach_nested_braced_list_constset_not_corrupted() {
    crate::install_surfaces();
    // End to end: `foreach v {{a b} {c d}}` lowers `list_arg` to the
    // segmenter-stripped text `{a b} {c d}` (only the word's own outer
    // braces are gone). Peeling a *second* level of bracing off this
    // already-stripped text corrupts `v`'s CONSTSET to the two elements
    // `a` and `b}` (from the lenient split of `a b} {c d`) and wrongly
    // proves `if {$v eq "c d"}` false. It must fold to the two correct
    // elements `a b` and `c d` instead.
    let c = cu(
        "proc ::p {} { foreach v {{a b} {c d}} { if {$v eq \"c d\"} { set r yes } else { set r no } } }",
    );
    let fu = c.function("::p").unwrap();
    let r = sccp_pristine(&fu.cfg, &fu.ssa, FoldPolicy::default());
    let v = fu.ssa.var_symbol("v").expect("v must be an SSA symbol");
    let const_sets: Vec<_> = r
        .values
        .iter()
        .filter(|((sym, _), _)| *sym == v)
        .filter_map(|(_, val)| match val {
            LatticeValue::ConstSet(vs) => Some(vs.clone()),
            _ => None,
        })
        .collect();
    assert!(
        !const_sets
            .iter()
            .any(|vs| vs.contains(&ConstValue::String("b}".into()))),
        "v's CONSTSET must not contain the corrupted element \"b}}\": {const_sets:?}"
    );
    assert!(
        const_sets.iter().any(|vs| vs.len() == 2
            && vs.contains(&ConstValue::String("a b".into()))
            && vs.contains(&ConstValue::String("c d".into()))),
        "expected a CONSTSET {{\"a b\", \"c d\"}} among v's lattice values, got {const_sets:?}"
    );
}

#[test]
fn sccp_widens_global_aliased_var_to_overdefined() {
    crate::install_surfaces();
    // A `global`-aliased variable is shared mutable state: SCCP must not
    // fold a constant through it, so the `if {$g == 5}` branch stays
    // unresolved (both arms executable, no constant branch). The matching
    // *local* program does fold — proving the widening is what makes the
    // difference, not an unrelated failure to evaluate.
    let global_src =
        "proc ::p {} { global g\n set g 5\n if {$g == 5} { return 1 } else { return 0 } }";
    let local_src = "proc ::p {} { set x 5\n if {$x == 5} { return 1 } else { return 0 } }";

    let cg = cu(global_src);
    let fg = cg.function("::p").unwrap();
    let rg = sccp_no_traces(&fg.cfg, &fg.ssa, None, FoldPolicy::default());
    assert!(
        rg.constant_branches.is_empty(),
        "global var must not fold a constant branch"
    );

    let cl = cu(local_src);
    let fl = cl.function("::p").unwrap();
    let rl = sccp_no_traces(&fl.cfg, &fl.ssa, None, FoldPolicy::default());
    assert!(
        !rl.constant_branches.is_empty(),
        "local var should still fold the constant branch"
    );
}

/// Regression: a literal-body `uplevel #0 {…}` (the CFG shape `Statement::
/// UpFrame`) evaluates its body in the absolute global frame, which can
/// reassign any name visible there — including one with no `global`/
/// `variable`/`upvar`/`trace` declaration at all. SCCP must widen every
/// tracked value across it exactly as it already does for a plain
/// `Statement::Barrier`. Confirmed against tclsh 8.6/9.0: `set n 5;
/// uplevel #0 {set n 99}; if {$n == 5} {…}` takes the *else* branch
/// (`n` is 99), so SCCP must not fold this to a constant-true branch.
#[test]
fn sccp_widens_across_upframe_from_literal_uplevel() {
    crate::install_surfaces();
    let with_upframe =
        cu("set n 5\nuplevel #0 { set n 99 }\nif {$n == 5} { set r yes } else { set r no }\n");
    let f = with_upframe.function("::top").unwrap();
    let r = sccp_no_traces(&f.cfg, &f.ssa, None, FoldPolicy::default());
    assert!(
        r.constant_branches.is_empty(),
        "a value reachable through an UpFrame must not fold a constant branch, got {:?}",
        r.constant_branches,
    );
}

/// Rewritten (item 264a): a barrier (e.g. `dict for {x y} $d {}`) defines
/// its own variables, and those defs settle Overdefined so they take part in
/// a downstream phi join. Settled through the public SCCP
/// (`evaluate_pristine`) in place of the private `sccp_process_statements`.
#[test]
fn barrier_own_defs_become_overdefined() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let x = ssa.intern_var("x");
    let mut defs: HashMap<Symbol, tcl_compiler::ssa::Version> = HashMap::new();
    defs.insert(x, 2);
    let barrier = SsaStatement {
        statement: Statement::Barrier {
            span: Span::new(0, 0),
            reason: "dict-for".into(),
            command: "::tcl::dict::for".into(),
            canonical_command: None,
            args: vec!["d".into()],
            tokens: None,
        },
        uses: HashMap::new(),
        defs,
        may_defs: std::collections::HashSet::new(),
        destruction_defs: std::collections::HashSet::new(),
        quoted_uses: std::collections::HashSet::new(),
        name_only_uses: std::collections::HashSet::new(),
    };
    assert_eq!(
        evaluate_pristine(&barrier, &HashMap::new(), &ssa, FoldPolicy::default()),
        LatticeValue::Overdefined,
        "a barrier-defined variable must be Overdefined, not absent/Unknown"
    );
}
