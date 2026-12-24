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

#[test]
fn phi_join_widens_version_zero_livein_to_overdefined() {
    // A phi merging a version-0 live-in (a proc parameter / global /
    // other caller-supplied root) with a defined-arm constant must widen
    // to Overdefined — the caller's value cannot vanish from the merge.
    // Otherwise `if {$c} { set x 5 }; if {$x == 5} {A} else {B}` folds the
    // second test always-true and deletes the else arm. Mirrors the
    // interval pass joining TOP for `inc == 0` (intervals.rs:570-574).
    let mut ssa = bare_ssa();
    let x = ssa.intern_var("x");
    let mut block = empty_ssa_block("merge");
    block.phis.push(tcl_lowering::ssa::Phi {
        name: x,
        version: 2,
        incoming: HashMap::from([(BlockId(1), 0), (BlockId(2), 1)]),
    });
    // `seed_live_in_roots` pins the version-0 root Overdefined.
    let mut values: HashMap<ValueKey, LatticeValue> = HashMap::new();
    values.insert((x, 0), LatticeValue::Overdefined);
    values.insert((x, 1), LatticeValue::Const(ConstValue::int(5)));
    assert!(sccp_process_phis(
        &mut values,
        &block,
        &[BlockId(1), BlockId(2)]
    ));
    assert_eq!(values.get(&(x, 2)), Some(&LatticeValue::Overdefined));
}

#[test]
fn phi_join_defaults_missing_version_zero_feed_to_overdefined() {
    // Defence in depth: even if a version-0 feed was never seeded, the
    // join must treat it as Overdefined rather than skipping it (which
    // would leave the phi holding the defined-arm constant).
    let mut ssa = bare_ssa();
    let x = ssa.intern_var("x");
    let mut block = empty_ssa_block("merge");
    block.phis.push(tcl_lowering::ssa::Phi {
        name: x,
        version: 2,
        incoming: HashMap::from([(BlockId(1), 0), (BlockId(2), 1)]),
    });
    let mut values: HashMap<ValueKey, LatticeValue> = HashMap::new();
    values.insert((x, 1), LatticeValue::Const(ConstValue::int(5)));
    assert!(sccp_process_phis(
        &mut values,
        &block,
        &[BlockId(1), BlockId(2)]
    ));
    assert_eq!(values.get(&(x, 2)), Some(&LatticeValue::Overdefined));
}

#[test]
fn block_sweep_joins_new_edges_before_transfer() {
    use crate::sccp::block_sweep::BlockSweepState;
    let mut cfg = Function::new("::top", "entry");
    let entry = cfg.entry;
    let late = block(&mut cfg, "late");
    let merge = block(&mut cfg, "merge");
    let mut ssa = make_ssa(&cfg, vec![]);
    let x = ssa.intern_var("x");
    ssa.blocks
        .get_mut(&merge)
        .unwrap()
        .phis
        .push(tcl_lowering::ssa::Phi {
            name: x,
            version: 2,
            incoming: HashMap::from([(entry, 1), (late, 0)]),
        });
    let predecessors = HashMap::from([(merge, HashSet::from([entry, late]))]);
    let value = LatticeValue::Const(ConstValue::int(5));
    let mut state = BlockSweepState::new(&cfg, HashMap::from([((x, 1), value.clone())]));
    let mut observed = Vec::new();
    state.settle(
        (&cfg, &ssa, &predecessors),
        &[entry, late, merge],
        || {},
        |block, state| {
            if block.id == merge {
                observed.push((block.finalizing, state.values[&(x, 2)].clone()));
                return false;
            }
            let target = if block.id == entry && block.finalizing {
                late
            } else {
                merge
            };
            state.executable_edges.insert((block.id, target))
                | state.executable_blocks.insert(target)
        },
    );
    assert_eq!(
        observed,
        [
            (false, value.clone()),
            (false, value),
            (true, LatticeValue::Overdefined),
            (true, LatticeValue::Overdefined),
        ]
    );
}

#[test]
fn branch_deferrable_optimism() {
    let cond = ExprNode::Var {
        text: "$x".into(),
        name: "x".into(),
        start: 0,
        end: 2,
    };
    let mut ssa = bare_ssa();
    let x = ssa.intern_var("x");
    let mut sb = empty_ssa_block("b");
    sb.exit_versions.insert(x, 1);
    let mut values: HashMap<ValueKey, LatticeValue> = HashMap::new();

    // Defined operand (version 1) not yet computed → defer.
    assert!(branch_deferrable(
        &sb,
        &cond,
        &values,
        &ssa,
        tcl_dialect::LexerGrammar::default()
    ));
    values.insert((x, 1), LatticeValue::Unknown);
    assert!(branch_deferrable(
        &sb,
        &cond,
        &values,
        &ssa,
        tcl_dialect::LexerGrammar::default()
    ));

    // An `Overdefined` operand proves the condition genuinely
    // non-constant → never defer.
    values.insert((x, 1), LatticeValue::Overdefined);
    assert!(!branch_deferrable(
        &sb,
        &cond,
        &values,
        &ssa,
        tcl_dialect::LexerGrammar::default()
    ));

    // A constant operand folds via `evaluate_branch`, so the `None`
    // arm is never reached → not deferrable here.
    values.insert((x, 1), LatticeValue::Const(ConstValue::int(1)));
    assert!(!branch_deferrable(
        &sb,
        &cond,
        &values,
        &ssa,
        tcl_dialect::LexerGrammar::default()
    ));

    // Version-0 operands (parameters / globals / live-in roots) are
    // already `Overdefined` and excluded from the deferral test.
    let mut sb0 = empty_ssa_block("b");
    sb0.exit_versions.insert(x, 0);
    assert!(!branch_deferrable(
        &sb0,
        &cond,
        &HashMap::new(),
        &ssa,
        tcl_dialect::LexerGrammar::default()
    ));
}

/// A contradiction drops the state of the loop whose state the settled
/// run contradicts and keeps every other loop's: the run is made again
/// with the other loop's refinements alone, and the result records that
/// loop alone. Two loops leave to blocks 3 and 7; the second run
/// contradicts the first's state.
#[test]
fn a_contradiction_drops_only_its_own_loop() {
    let record = |end: u32| EnumeratedLoop {
        exit_block: BlockId(end),
        span: Span::new(0, 0),
        iterations: 1,
        exit: tcl_registry::value_transfer::ExitRule::Exhaustion,
        published: Vec::new(),
        completes: true,
    };
    let refinement = |end: u32| EdgeRefinement {
        edge: (BlockId(end - 1), BlockId(end)),
        key: (Symbol(0), 1),
        domain: FactDomain::ExactValue,
        fact: FactView::Exact(ExactValue::int(1), None),
        evidence: DependencyEvidence::default(),
        loop_exit: true,
    };
    let mut rounds = Vec::new();
    let result = drive(|round| {
        let published = match round {
            Round::First => None,
            Round::Published(exits) => Some(
                exits
                    .iter()
                    .map(|refinement| refinement.edge.1)
                    .collect::<Vec<_>>(),
            ),
        };
        rounds.push(published.clone());
        match published {
            None => Solved::Enumerated(
                vec![record(3), record(7)],
                vec![refinement(3), refinement(7)],
            ),
            Some(ends) if ends.contains(&BlockId(3)) => {
                Solved::Contradicted(HashSet::from([BlockId(3)]))
            }
            Some(_) => Solved::Settled(Box::default()),
        }
    });
    assert_eq!(
        rounds,
        [
            None,
            Some(vec![BlockId(3), BlockId(7)]),
            Some(vec![BlockId(7)])
        ]
    );
    assert_eq!(
        result
            .loop_enumerations
            .iter()
            .map(|record| record.exit_block)
            .collect::<Vec<_>>(),
        [BlockId(7)]
    );
}
