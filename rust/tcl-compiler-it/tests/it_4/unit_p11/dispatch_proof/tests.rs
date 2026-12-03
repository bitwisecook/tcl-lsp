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
use tcl_compiler::dispatch_proof::*;
use tcl_compiler::executable_ir::CompletionCase;
use tcl_compiler::executable_ir::CompletionId;
use tcl_compiler::executable_ir::ExecutableArgvId;
use tcl_compiler::executable_ir::ExecutableBlock;
use tcl_compiler::executable_ir::ExecutableBlockId;
use tcl_compiler::executable_ir::ExecutableFunction;
use tcl_compiler::executable_ir::ExecutableFunctionId;
use tcl_compiler::executable_ir::ExecutableInstruction;
use tcl_compiler::executable_ir::ExecutableTerminator;
use tcl_compiler::executable_ir::GenericInvoke;
use tcl_compiler::registry_invocation::resolve_word_exprs;
use tcl_core_types::Code as CompletionCode;
use tcl_dialect::model::Family;
use tcl_dialect::model::SurfaceQuery;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::DispatchDependencies;
use tcl_registry::model::semantic::SemanticContext;
use tcl_source::words::NodeId;
use tcl_source::words::SourceSite;
use tcl_source::words::WordExpr;

fn source() -> SourceSite {
    SourceSite::source(Span::new(0, 0))
}

fn literal(text: &str) -> WordExpr {
    WordExpr::Literal {
        text: text.to_owned(),
        source: source(),
    }
}

fn registry() -> &'static CommandRegistry {
    static REGISTRY: std::sync::OnceLock<CommandRegistry> = std::sync::OnceLock::new();
    REGISTRY.get_or_init(CommandRegistry::build_default)
}

fn invoke(
    id: ExecutableFunctionId,
    completion: CompletionId,
    words: &[WordExpr],
) -> ExecutableInstruction {
    let resolution = resolve_word_exprs(
        registry().facts(),
        Some(SemanticContext::for_environment("tcl9.0")),
        words,
    )
    .expect("test command resolves through the registry");
    ExecutableInstruction::Invoke(GenericInvoke {
        completion,
        argv: ExecutableArgvId::new(id, completion.index()),
        resolution,
        original_words: words.to_vec(),
        source_binding: None,
        effective_words: None,
        node: NodeId::from_path(vec![
            u32::try_from(completion.index()).expect("completion index fits"),
        ]),
        source: source(),
    })
}

fn literal_invoke(
    id: ExecutableFunctionId,
    completion: CompletionId,
    words: &[&str],
) -> ExecutableInstruction {
    let words: Vec<_> = words.iter().map(|word| literal(word)).collect();
    invoke(id, completion, &words)
}

fn ok_switch(
    completion: CompletionId,
    ok: ExecutableBlockId,
    abrupt: ExecutableBlockId,
) -> ExecutableTerminator {
    ExecutableTerminator::CompletionSwitch {
        completion,
        cases: vec![CompletionCase {
            code: CompletionCode::Ok,
            target: ok,
        }],
        default: abrupt,
    }
}

fn llength_dependencies() -> DispatchDependencies {
    registry()
        .resolve_invocation(
            "llength",
            &["a b"],
            Some(SurfaceQuery::core(Family::Tcl, "9.0")),
        )
        .expect("llength resolves")
        .facts()
        .dispatch_dependencies
}

/// One invoke per block, each block's switch dispatching that invoke's
/// completion: `targets[i]` is `(ok, abrupt)` for block `i`, and any
/// index past the word list becomes a `ReturnCompletion` sink block.
fn chain_function(
    commands: &[&[&str]],
    targets: &[(usize, usize)],
    sink_count: usize,
) -> ExecutableFunction {
    let id = ExecutableFunctionId::new(93);
    let block_ids: Vec<_> = (0..commands.len() + sink_count)
        .map(|index| ExecutableBlockId::new(id, index))
        .collect();
    let mut blocks = Vec::new();
    for (index, words) in commands.iter().enumerate() {
        let completion = CompletionId::new(id, index);
        let (ok, abrupt) = targets[index];
        blocks.push(ExecutableBlock {
            id: block_ids[index],
            instructions: vec![literal_invoke(id, completion, words)],
            terminator: Some(ok_switch(completion, block_ids[ok], block_ids[abrupt])),
        });
    }
    for sink in &block_ids[commands.len()..] {
        blocks.push(ExecutableBlock {
            id: *sink,
            instructions: Vec::new(),
            terminator: Some(ExecutableTerminator::ReturnCompletion(CompletionId::new(
                id, 0,
            ))),
        });
    }
    ExecutableFunction::new(id, block_ids[0], blocks)
}

fn covered(analysis: &DispatchProofAnalysis, block: u32) -> bool {
    analysis
        .site(block, 0)
        .is_some_and(|proof| proof.satisfies(llength_dependencies()))
}

#[test]
fn long_straight_line_functions_analyse_with_shared_states() {
    crate::install_surfaces();
    // A linear CFG converges in one worklist pass with `Arc`-shared edge
    // states; this guards the pass's linear cost contract functionally.
    let commands: Vec<&[&str]> = (0..2000).map(|_| &["llength", "a b"] as &[&str]).collect();
    let targets: Vec<(usize, usize)> = (0..2000).map(|index| (index + 1, 2000)).collect();
    let function = chain_function(&commands, &targets, 1);
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    for block in 0..2000_u32 {
        assert!(covered(&analysis, block), "site {block} must stay proven");
    }
}

#[test]
fn straight_line_trace_add_blocks_and_literal_remove_restores() {
    crate::install_surfaces();
    let function = chain_function(
        &[
            &["llength", "a b"],
            &["trace", "add", "execution", "llength", "enter", "observe"],
            &["llength", "a b"],
            &[
                "trace",
                "remove",
                "execution",
                "llength",
                "enter",
                "observe",
            ],
            &["llength", "a b"],
        ],
        &[(1, 5), (2, 5), (3, 5), (4, 5), (5, 5)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(
        covered(&analysis, 0),
        "pristine entry proves the first site"
    );
    assert!(
        !covered(&analysis, 2),
        "a live execution trace blocks reuse"
    );
    assert!(
        covered(&analysis, 4),
        "literal removal of the last applicable trace restores eligibility on the success edge"
    );
}

#[test]
fn duplicate_trace_add_needs_a_removal_per_registration() {
    crate::install_surfaces();
    let function = chain_function(
        &[
            &["trace", "add", "execution", "llength", "enter", "observe"],
            &["trace", "add", "execution", "llength", "enter", "observe"],
            &[
                "trace",
                "remove",
                "execution",
                "llength",
                "enter",
                "observe",
            ],
            &["llength", "a b"],
            &[
                "trace",
                "remove",
                "execution",
                "llength",
                "enter",
                "observe",
            ],
            &["llength", "a b"],
        ],
        &[(1, 6), (2, 6), (3, 6), (4, 6), (5, 6), (6, 6)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(
        !covered(&analysis, 3),
        "C Tcl registers duplicate traces; one removal leaves one live"
    );
    assert!(covered(&analysis, 5), "the second removal restores absence");
}

#[test]
fn on_ok_only_trace_add_leaves_the_abrupt_edge_unchanged() {
    crate::install_surfaces();
    // Block 0 dispatches the trace add: OK to block 1, abrupt to block 2.
    let function = chain_function(
        &[
            &["trace", "add", "execution", "llength", "enter", "observe"],
            &["llength", "a b"],
            &["llength", "a b"],
        ],
        &[(1, 2), (3, 3), (3, 3)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(
        !covered(&analysis, 1),
        "the OK edge carries the registration"
    );
    assert!(
        covered(&analysis, 2),
        "an OnOkOnly transition must not commit on the abrupt edge"
    );
}

#[test]
fn may_commit_rename_blocks_both_completion_edges() {
    crate::install_surfaces();
    let function = chain_function(
        &[
            &["rename", "llength", "llen"],
            &["llength", "a b"],
            &["llength", "a b"],
        ],
        &[(1, 2), (3, 3), (3, 3)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(!covered(&analysis, 1));
    assert!(
        !covered(&analysis, 2),
        "rename may commit before an abrupt completion, so the abrupt edge joins the change"
    );
}

#[test]
fn rename_of_an_unrelated_command_preserves_the_candidate_proof() {
    crate::install_surfaces();
    let function = chain_function(
        &[&["rename", "lreverse", "lrev"], &["llength", "a b"]],
        &[(1, 2), (2, 2)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    let proof = analysis.site(1, 0).expect("site reached");
    assert!(
        proof.satisfies(llength_dependencies()),
        "binding invalidation is per-subject"
    );
    assert!(
        !proof
            .covers
            .contains(tcl_registry::DispatchDependencyDomain::UnknownHandling),
        "a binding change still invalidates unknown-handling precision"
    );
}

#[test]
fn a_live_trace_keeps_the_trace_only_callback_barrier() {
    crate::install_surfaces();
    // With a command trace live anywhere, a rename may fire its handler,
    // so the registry's trace-only barrier must stay and widen the world.
    let function = chain_function(
        &[
            &["trace", "add", "command", "observe", "delete", "observe"],
            &["rename", "lreverse", "lrev"],
            &["llength", "a b"],
        ],
        &[(1, 3), (2, 3), (3, 3)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    let proof = analysis.site(2, 0).expect("site reached");
    assert!(
        proof.covers.is_empty(),
        "an undischarged trace-only barrier is a full world barrier"
    );
}

#[test]
fn a_trace_on_either_join_predecessor_blocks_after_the_join() {
    crate::install_surfaces();
    // Block 0 branches: OK path installs a trace (block 1, both edges to
    // block 3), abrupt path is clean (block 2).  Block 3 joins.
    let function = chain_function(
        &[
            &["llength", "a b"],
            &["trace", "add", "execution", "llength", "enter", "observe"],
            &["llength", "a b"],
            &["llength", "a b"],
        ],
        &[(1, 2), (3, 3), (3, 3), (4, 4)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(covered(&analysis, 0));
    assert!(
        covered(&analysis, 2),
        "the clean predecessor stays provable"
    );
    assert!(
        !covered(&analysis, 3),
        "a trace present on either predecessor prevents reuse after the join"
    );
}

#[test]
fn loop_back_edges_reach_a_fixpoint_and_block_the_looped_site() {
    crate::install_surfaces();
    // Block 1 is a loop header: entered from block 0 and from block 2's
    // back edge; the body installs a trace each iteration.
    let function = chain_function(
        &[
            &["llength", "a b"],
            &["trace", "add", "execution", "llength", "enter", "observe"],
            &["llength", "a b"],
        ],
        &[(1, 3), (2, 3), (1, 3)],
        1,
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(covered(&analysis, 0), "the pre-loop site stays provable");
    assert!(
        !covered(&analysis, 2),
        "the looped site always follows a registration"
    );
}

#[test]
fn unknown_world_entry_fails_every_site_closed() {
    crate::install_surfaces();
    let function = chain_function(&[&["llength", "a b"]], &[(1, 1)], 1);
    let analysis = analyse_dispatch_stability(&function, DispatchEntryAssumption::UnknownWorld);
    // An unknown world starts at the lattice top and widening is
    // absorbing, so the analysis records no proof at all rather than
    // walking the CFG to produce one that could only fail. An absent
    // proof and a failing proof are the same answer at the use site:
    // `gvn_site_eligibility` declines both.
    assert!(analysis.site(0, 0).is_none());

    // The same function under a pristine entry world does prove its site,
    // so the emptiness above is the entry contract talking, not an
    // unreachable site or a malformed fixture.
    let pristine =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    assert!(
        pristine
            .site(0, 0)
            .expect("site reached")
            .satisfies(llength_dependencies())
    );
}

#[test]
fn an_unresolved_head_widens_every_domain() {
    crate::install_surfaces();
    let id = ExecutableFunctionId::new(94);
    let b0 = ExecutableBlockId::new(id, 0);
    let b1 = ExecutableBlockId::new(id, 1);
    let b2 = ExecutableBlockId::new(id, 2);
    let dynamic_head = invoke(
        id,
        CompletionId::new(id, 0),
        &[WordExpr::Variable {
            spelling: "$command".to_owned(),
            source: source(),
        }],
    );
    let function = ExecutableFunction::new(
        id,
        b0,
        vec![
            ExecutableBlock {
                id: b0,
                instructions: vec![dynamic_head],
                terminator: Some(ok_switch(CompletionId::new(id, 0), b1, b2)),
            },
            ExecutableBlock {
                id: b1,
                instructions: vec![literal_invoke(
                    id,
                    CompletionId::new(id, 1),
                    &["llength", "a b"],
                )],
                terminator: Some(ExecutableTerminator::ReturnCompletion(CompletionId::new(
                    id, 1,
                ))),
            },
            ExecutableBlock {
                id: b2,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::ReturnCompletion(CompletionId::new(
                    id, 0,
                ))),
            },
        ],
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    let proof = analysis.site(1, 0).expect("site reached");
    assert!(
        proof.covers.is_empty(),
        "a computed head runs the resolver, `unknown`, aliases, and traces"
    );
}

#[test]
fn operand_words_gate_admissibility_without_blocking_domain_proofs() {
    crate::install_surfaces();
    let id = ExecutableFunctionId::new(95);
    let b0 = ExecutableBlockId::new(id, 0);
    let b1 = ExecutableBlockId::new(id, 1);
    let with_substitution = invoke(
        id,
        CompletionId::new(id, 0),
        &[
            literal("llength"),
            WordExpr::CommandSubstitution {
                spelling: "[list a b]".to_owned(),
                source: source(),
            },
        ],
    );
    let function = ExecutableFunction::new(
        id,
        b0,
        vec![
            ExecutableBlock {
                id: b0,
                instructions: vec![with_substitution],
                terminator: Some(ok_switch(CompletionId::new(id, 0), b1, b1)),
            },
            ExecutableBlock {
                id: b1,
                instructions: Vec::new(),
                terminator: Some(ExecutableTerminator::ReturnCompletion(CompletionId::new(
                    id, 0,
                ))),
            },
        ],
    );
    let analysis =
        analyse_dispatch_stability(&function, DispatchEntryAssumption::PristineRegistryWorld);
    let proof = analysis.site(0, 0).expect("site reached");
    assert!(
        !proof.operand_words_admissible,
        "a command-substitution operand cannot be proven inert"
    );
    assert!(!proof.satisfies(llength_dependencies()));
}
