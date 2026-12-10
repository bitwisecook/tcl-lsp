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

//! Control- and data-flow diagnostics derived from the per-function CFG and
//! SSA form.
//!
//! These checks run from the per-function dispatcher over the compilation
//! unit: dead stores (W220), unused variables (W211) and parameters (W214),
//! read-before-set (W210) including the phi-from-undef and provably-unset
//! variants, unset-on-possibly-undefined (W213), a paste-error fingerprint
//! (H300), constant branches and switch arms (I230/I231), channel-argument
//! validation (W126), divide-by-zero (W233), interval-bounds violations, an
//! invalid IP-address literal at its def site (W124), the racy `static::`
//! cross-event flow (IRULE4005), and the flow-sensitive renamed-command
//! check (W128).

use std::collections::HashSet;
use tcl_core_types::DiagCode;
use tcl_dialect::model::SurfaceQuery;
use tcl_registry::value_transfer::{DomainFact, Existence, FactView};

use rustc_hash::{FxHashMap, FxHashSet};

use super::helpers::{
    PhiUndefMemo, UndefSuppression, build_phi_undef_index, find_dotted_quads, is_word_byte,
    phi_can_undef, source_slice,
};
use crate::analyser::bounds_checks::HeaderFact;
use crate::analyser::state::Analyser;
use crate::analyser::types::Severity;
use crate::analyser::utils::param_name_spans;
use crate::compilation_unit::ExistencePoint;
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::expr_ast::ExprNode;
use crate::unseen_effects::{Policy, UnseenView};

mod same_frame_links;

/// The solver's decision at the loop header whose condition word spans
/// `span` in `fu`, from its `Applied` branch fact: `None` where the unit did
/// not decide it (the header is not reached, or its condition varies). The
/// branch of a rotated `for` that bears the span is the test after the step,
/// its entry test being proven true, so a false decision there is one pass.
fn header_fact(
    fu: &crate::compilation_unit::FunctionUnit,
    span: tcl_lexer::Span,
) -> Option<HeaderFact> {
    let branch = fu.sccp.constant_branches.iter().find(|branch| {
        branch.kind == crate::sccp::BranchFactKind::Applied
            && branch.span.map(|found| fu.abs_span(found)) == Some(span)
    })?;
    if !branch.value {
        let true_at_entry = branch
            .span
            .and_then(|found| fu.cfg.condition_owners.get(&found))
            .is_some_and(|owner| owner.true_at_entry);
        return Some(if true_at_entry {
            HeaderFact::Once
        } else {
            HeaderFact::Never
        });
    }
    Some(HeaderFact::Always {
        exits: loop_exit_is_executable(fu, &branch.taken_target, &branch.not_taken_target),
    })
}

/// The loop `fu` holds whose condition word spans `span`, with the block it
/// leaves to.
fn held_loop(
    fu: &crate::compilation_unit::FunctionUnit,
    span: tcl_lexer::Span,
) -> Option<(crate::cfg::BlockId, &crate::cfg::LoopNode)> {
    use crate::ir::Statement;
    fu.cfg
        .loop_nodes
        .iter()
        .find(|(_, node)| match &node.statement {
            Statement::For { condition_span, .. } | Statement::While { condition_span, .. } => {
                fu.abs_span(*condition_span) == span
            }
            _ => false,
        })
        .map(|(&end, node)| (end, node))
}

/// The blocks a loop's passes may run: every block reachable from the block
/// its passes start from ([`crate::cfg::LoopNode::start`]) without passing
/// the block it leaves to, over the exception edges too — so a handler a pass
/// may reach, and what follows it, is counted, which only adds to what may
/// write.
fn loop_blocks(
    fu: &crate::compilation_unit::FunctionUnit,
    start: crate::cfg::BlockId,
    end: crate::cfg::BlockId,
) -> HashSet<crate::cfg::BlockId> {
    let mut seen = HashSet::new();
    let mut pending = fu.cfg.block_successors(start);
    while let Some(block) = pending.pop() {
        if block != end && seen.insert(block) {
            pending.extend(fu.cfg.block_successors(block));
        }
    }
    seen
}

/// What may write `var` over a loop's passes, its `blocks`
/// ([`crate::analyser::bounds_checks::LoopWrites`]): each statement of the
/// blocks whose SSA definitions name it — a cell update, a write a
/// substitution makes, a binder, a destructuring target, an opaque
/// statement's or an arm marker's may-definition, a procedure's write the
/// call states — and, as unseen, code the module cannot see running in the
/// blocks, a write to a computed name in the function, and a callback script
/// or variable trace of the module that names it. The unseen code is read
/// under [`Policy::Lenient`]; where it runs is no policy question, and any
/// such code in the loop may end it with `return -code break` or an error,
/// whatever frame it reaches (`docs/design/compiler/unseen-effects.md`).
fn loop_writes(
    fu: &crate::compilation_unit::FunctionUnit,
    blocks: &HashSet<crate::cfg::BlockId>,
    var: &str,
    module: &crate::analyser::bounds_checks::ModuleUnseenWrites,
) -> crate::analyser::bounds_checks::LoopWrites {
    let symbol = fu.ssa.var_symbol(var);
    let statements = blocks
        .iter()
        .filter_map(|block| fu.ssa.blocks.get(block))
        .flat_map(|block| &block.statements);
    let definitions = statements
        .filter(|statement| symbol.is_some_and(|symbol| statement.defs.contains_key(&symbol)))
        .count();
    let unseen_code = fu.unseen_effects.view(Policy::Lenient);
    crate::analyser::bounds_checks::LoopWrites {
        definitions,
        unseen: unseen_code.may_write_by_name()
            || module.may_write(var)
            || unseen_code.runs_in(blocks),
    }
}

/// The integer `var` holds where `node`'s passes start — the end of a
/// `for`'s start script, the block before any other loop
/// ([`crate::cfg::LoopNode::start`]) — when the unit's solver proves it
/// there, on a path that reaches the loop.
fn loop_start_integer(
    fu: &crate::compilation_unit::FunctionUnit,
    node: &crate::cfg::LoopNode,
    var: &str,
) -> Option<i64> {
    use crate::analyses::{ConstValue, LatticeValue};
    if !fu.sccp.executable_blocks.contains(&node.start) {
        return None;
    }
    let symbol = fu.ssa.var_symbol(var)?;
    let version = fu
        .ssa
        .blocks
        .get(&node.start)?
        .exit_versions
        .get(&symbol)
        .copied()
        .unwrap_or(0);
    match fu.sccp.value_at(node.start, (symbol, version))? {
        LatticeValue::Const(ConstValue::Int(start)) => Some(*start),
        _ => None,
    }
}

/// Whether an executable path leaves the loop whose body starts at block
/// `body` and whose exit is block `end`: a `break` reaches `end` (the
/// header's own false edge is never taken, the branch being decided), or a
/// block of the loop ends the procedure — a `return`, `error`, `exit` or
/// `throw`. A block the graph cannot name is taken to exit.
fn loop_exit_is_executable(
    fu: &crate::compilation_unit::FunctionUnit,
    body: &str,
    end: &str,
) -> bool {
    let (Some(start), Some(end)) = (fu.cfg.block_id(body), fu.cfg.block_id(end)) else {
        return true;
    };
    if fu.sccp.executable_blocks.contains(&end) {
        return true;
    }
    let mut successors: std::collections::HashMap<crate::cfg::BlockId, Vec<crate::cfg::BlockId>> =
        std::collections::HashMap::new();
    for &(from, to) in &fu.sccp.executable_edges {
        successors.entry(from).or_default().push(to);
    }
    let mut seen = HashSet::from([start]);
    let mut pending = vec![start];
    while let Some(block) = pending.pop() {
        let ends_the_procedure = fu.cfg.blocks.get(&block).is_some_and(|block| {
            matches!(
                block.terminator,
                Some(crate::cfg::Terminator::Return { .. })
            )
        });
        if ends_the_procedure {
            return true;
        }
        for &next in successors.get(&block).into_iter().flatten() {
            if seen.insert(next) {
                pending.push(next);
            }
        }
    }
    false
}

/// The read-only name/guard/suppression context for the `return`-value
/// phi-from-undef W210 pass ([`Analyser::emit_return_phi_undef_w210`]):
/// the proc parameters, dominating existence guards, scope aliases, the
/// caller-supplied known-defined / defined-var sets, the executable block
/// set, and the undef-suppression model.  Bundled to keep the emitter under
/// the argument limit.
/// The phi-from-undef indices ([`build_phi_undef_index`] output) borrowed for
/// one W210 pass, so the per-read check can be split into its own helper.
struct PhiUndefIndex<'a> {
    phi_def: &'a super::helpers::PhiDefMap,
    phi_block: &'a super::helpers::PhiBlockMap,
    killed: &'a FxHashSet<(String, crate::ssa::Version)>,
    may_defs: &'a super::helpers::MayDefMap,
}

/// The read-only scope and suppression facts for the version-0 / statement
/// W210 pass. Keeping this alongside [`ReturnUndefCtx`] prevents the two W210
/// emitters from acquiring separate, subtly divergent entry-scope contracts.
pub(super) struct ReadBeforeSetCtx<'a> {
    pub initial_global: bool,
    pub global_aliases: &'a HashSet<String>,
    pub defined_vars: &'a HashSet<String>,
    pub scope_aliases: &'a HashSet<String>,
    pub extra_known_defined: &'a HashSet<String>,
    pub supp: &'a UndefSuppression,
    /// Code the module cannot see that may have set a name the function
    /// reads ([`super::helpers::w210_unseen`]).
    pub unseen: UnseenView<'a>,
}

pub(super) struct ReturnUndefCtx<'a> {
    /// The variables the read pass already reported: W210 is one per
    /// variable, so a `return` read of one of them adds nothing.
    pub already_reported: &'a HashSet<String>,
    /// The analyser's registry, whose special-variable faces answer the
    /// startup facts, pack rows included.
    pub registry: &'a tcl_registry::CommandRegistry,
    pub initial_global: bool,
    pub global_aliases: &'a HashSet<String>,
    pub dialect: Option<SurfaceQuery<'a>>,
    pub params: &'a HashSet<&'a str>,
    pub scope_aliases: &'a HashSet<String>,
    pub extra_known_defined: &'a HashSet<String>,
    pub defined_vars: &'a HashSet<String>,
    pub considered: &'a HashSet<crate::cfg::BlockId>,
    pub supp: &'a UndefSuppression,
    /// As [`ReadBeforeSetCtx::unseen`].
    pub unseen: UnseenView<'a>,
}

/// Registry-owned startup lifecycle facts for one SSA variable version.
#[derive(Clone, Copy)]
struct StartupReadFacts {
    readable: bool,
    initially_bound: bool,
    lazy_read: bool,
}

fn startup_read_facts(
    name: &str,
    (version, killed): (crate::ssa::Version, bool),
    (initial_global, global_aliases): (bool, &HashSet<String>),
    registry: &tcl_registry::CommandRegistry,
    dialect: Option<SurfaceQuery<'_>>,
) -> StartupReadFacts {
    let global_binding =
        super::helpers::has_global_startup_binding(name, initial_global, global_aliases);
    let startup_name = super::helpers::startup_var_name(name);
    StartupReadFacts {
        readable: global_binding
            && version == 0
            && !killed
            && registry.is_readable_at_startup(startup_name, dialect),
        initially_bound: global_binding
            && version == 0
            && registry.is_initially_bound(startup_name, dialect),
        lazy_read: global_binding && registry.is_lazily_readable(startup_name, dialect),
    }
}

/// The command of the case-list statement that holds the `Selected` fact
/// `arm`, as the source spells it, less a leading `::`, and capitalised to
/// open a message: `Switch`, or `Case` for the statement a `case` spells.
fn case_list_command(
    fu: &crate::compilation_unit::FunctionUnit,
    arm: &crate::sccp::ConstantBranch,
) -> String {
    let command = arm
        .span
        .zip(fu.cfg.block_by_name(&arm.block))
        .and_then(|(pattern, block)| {
            block
                .statements
                .iter()
                .find_map(|statement| match statement {
                    crate::ir::Statement::Switch { span, command, .. }
                        if span.start() <= pattern.start() && pattern.end() <= span.end() =>
                    {
                        Some(command.as_str())
                    }
                    _ => None,
                })
        })
        .unwrap_or("switch");
    let mut letters = command.trim_start_matches(':').chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The existence fact the read at `index` of `block` finds at `var`'s place:
/// the statement's own read, or — for the terminator, `index` -1
/// — the block's exit, as the unit's typed view
/// ([`crate::compilation_unit::FunctionUnit::existence`]): `Pending`
/// where the run never reached it, and `Unavailable` below the deep tier or
/// past the complexity ceiling, neither of which is bound or unbound.
fn place_fact(
    fu: &crate::compilation_unit::FunctionUnit,
    block: &str,
    index: i32,
    var: &str,
) -> FactView {
    let (Some(block), Some(symbol)) = (fu.cfg.block_id(block), fu.ssa.var_symbol(var)) else {
        return FactView::Pending;
    };
    let point = match usize::try_from(index) {
        Ok(index) => ExistencePoint::Before(block, index),
        Err(_) => ExistencePoint::Exit(block),
    };
    fu.existence(symbol, point)
}

/// Whether one of the `info exists` tests guarding `block` found `var`
/// possibly bound ([`crate::sccp::SccpResult::guard_tests`]).
fn guard_tested_possibly_bound(
    fu: &crate::compilation_unit::FunctionUnit,
    var: &str,
    block: crate::cfg::BlockId,
) -> bool {
    fu.sccp
        .guard_tests(&fu.ssa, var, block)
        .into_iter()
        .any(|test| {
            reportable(&place_fact(fu, fu.cfg.block_name(test), -1, var))
                != Some(Existence::Unbound)
        })
}

/// The existence fact a W210 or W213 read reports on: an unbound or a
/// may-bound place. A bound one, one the run never reached, and one it
/// computed nothing for — `Unavailable` below the deep tier or past the
/// complexity ceiling — report nothing.
fn reportable(fact: &FactView) -> Option<Existence> {
    match fact {
        FactView::Domain(DomainFact::Existence(
            fact @ (Existence::Unbound | Existence::MayBound),
        )) => Some(*fact),
        _ => None,
    }
}

fn reportable_link_or_place(
    fu: &crate::compilation_unit::FunctionUnit,
    site: &crate::def_use::UseSite,
    name: &str,
    link: Option<Existence>,
) -> Option<Existence> {
    link.map_or_else(
        || reportable(&place_fact(fu, &site.block, site.statement_index, name)),
        |fact| reportable(&FactView::Domain(DomainFact::Existence(fact))),
    )
}

/// Whether the command the source spells `command` destroys a variable
/// (`Traits::DESTROYS_VARIABLE`), looked up under that exact spelling: a
/// rooted `::unset` or an alias is not canonicalised onto it here.
fn destroys_variable(registry: Option<&tcl_registry::CommandRegistry>, command: &str) -> bool {
    registry
        .unwrap_or_else(|| tcl_registry::default_registry())
        .get_exact(command)
        .is_some_and(|spec| {
            spec.traits
                .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
        })
}

/// Facts used while recording the read sites of one undef def-use chain.
struct W210ChainCtx<'a> {
    supp: &'a UndefSuppression,
    unseen: UnseenView<'a>,
    startup: StartupReadFacts,
    killed_element: bool,
    links: &'a same_frame_links::ReadFacts,
    link_only: bool,
    /// Report only the reads the rung holds the element unbound at.
    element_point: bool,
}

impl Analyser {
    /// **W128.** Flag a call to a command that was
    /// renamed or deleted earlier in the same file — it falls through to
    /// the `unknown` handler.
    ///
    /// Backed by the flow-sensitive command-binding lattice
    /// ([`crate::command_binding`]).  The lattice is seeded with every
    /// module procedure (canonically qualified) as `Proc` so a proc
    /// defined inside a `namespace eval` block — whose top-level CFG never
    /// sees the full qname — is still known, matching the optimiser's
    /// gating view.  A call fires W128 only when its resolved binding is
    /// `Opaque` *and* its name was actually perturbed somewhere in this
    /// file (`rebound_names`); a merely-undefined external command (always
    /// opaque, never rebound) does not.  A dynamic mutation collapses the
    /// lattice to the wildcard ⊤, under which every binding resolves to
    /// `Unknown` (not `Opaque`), so W128 conservatively goes quiet.
    pub(super) fn emit_w128_renamed_command(
        &mut self,
        cu: &crate::compilation_unit::CompilationUnit,
        registry: &tcl_registry::CommandRegistry,
    ) {
        use crate::command_binding::{Binding, BindingKind, analyse_command_binding};
        use crate::ir::Statement;
        use crate::naming::normalise_qualified_name as nqn;

        let cfg = &cu.top_level.cfg;
        let seed: Vec<(String, Binding)> = cu
            .ir_module
            .procedures
            .keys()
            .map(|q| {
                (
                    q.clone(),
                    Binding {
                        kind: BindingKind::Proc,
                        target: Some(q.clone()),
                    },
                )
            })
            .collect();
        let binding = analyse_command_binding(cfg, registry, &seed);
        let rebound = binding.rebound_names();
        if rebound.is_empty() {
            return;
        }
        // Reverse-postorder for deterministic diagnostic ordering.
        for block_id in cfg.reverse_postorder() {
            let Some(block) = cfg.blocks.get(&block_id) else {
                continue;
            };
            for (idx, stmt) in block.statements.iter().enumerate() {
                let Statement::Call { command, span, .. } = stmt else {
                    continue;
                };
                // The mutation commits after this invocation's successful
                // completion, so the point-wise binding query naturally sees
                // the command's incoming binding here.  No mutator-name
                // exclusion is required.
                if command.is_empty() {
                    continue;
                }
                if binding.binding_at(block_id, idx, command).kind != BindingKind::Opaque {
                    continue;
                }
                if !rebound.contains(&nqn(command)) {
                    continue; // never bound here → an ordinary external command
                }
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::W128,
                        *span,
                        format!(
                            "Command '{command}' was renamed or deleted earlier in this \
file; this call falls through to the 'unknown' handler."
                        ),
                        Severity::Warning,
                    ));
            }
        }
    }

    /// Statements whose dead-store **W220** hint should be **suppressed**
    /// because their array-element / dict-path def place is observed by some
    /// read in the function.
    ///
    /// Name-level SSA folds `a(k)` / `a(j)` / `$a` to the base name `a`, so a
    /// later `set a(j) 2` looks like it overwrites `set a(k) 1` before any read
    /// — a false dead store when `a(k)` is in fact read.  Delegates to the
    /// shared [`crate::place_bridge::element_writes_observed_by_reads`] (also
    /// used by the optimiser's O109), which resolves each element write to a
    /// [`Place`](crate::place::Place) and consults the over-approximating
    /// [`overlap`](crate::place::overlap).  Scalars keep the precise name-level
    /// verdict (they don't fold), so a genuine `set x 1; set x 2; puts $x` dead
    /// store still fires.  Empty when no registry is bound (e.g. the bare
    /// `emit_cfg_ssa_diagnostics` test path).
    fn place_suppressed_dead_stores(
        &self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) -> std::collections::HashSet<(String, i32)> {
        self.registry
            .as_deref()
            .map_or_else(Default::default, |reg| {
                crate::place_bridge::element_writes_observed_by_reads(&fu.cfg, &fu.name, reg)
            })
    }

    /// Variable names read inside positions the version-precise SSA `used`
    /// set can't see — `[…]` command substitutions in command arguments,
    /// `expr` values, and `if`/`while`/`for` branch conditions. A write to
    /// such a name is not a dead store even when its SSA version looks
    /// unused.
    fn substitution_hidden_reads(
        &self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) -> FxHashSet<String> {
        self.registry
            .as_deref()
            .as_ref()
            .map_or_else(FxHashSet::default, |reg| {
                Self::substitution_hidden_reads_of(fu, reg)
            })
    }

    /// `self`-free core of [`Self::substitution_hidden_reads`] so the explorer's
    /// liveness dead-store pass (which has no `Analyser`) can reuse it.
    pub(crate) fn substitution_hidden_reads_of(
        fu: &crate::compilation_unit::FunctionUnit,
        registry: &tcl_registry::CommandRegistry,
    ) -> FxHashSet<String> {
        use crate::var_refs::{VarReferenceScanner, VarScanOptions};
        let mut out = FxHashSet::default();
        // Command-argument + AssignValue substitutions (deep RMW scan minus
        // shallow), already factored out for the optimiser's elimination pass.
        out.extend(crate::optimiser::elimination::collect_rmw_hidden_reads(
            fu, registry,
        ));
        // Branch conditions and expr-valued statements carry their `[…]` in an
        // `ExprNode`, not a word. Walk the AST for `Command` nodes (bracketed
        // substitution text) and scan each — their inner reads are invisible to
        // the version-precise `used` set, so they keep every write alive. A
        // bare `$x` in `if {$x}` is already a version-precise condition use, so
        // it is not collected here.
        let mut deep = VarReferenceScanner::for_registry(
            VarScanOptions {
                include_var_read_roles: true,
                recurse_cmd_substitutions: true,
                include_reads_before_write: true,
                element_qualified: false,
            },
            registry,
        );
        let mut cmd_texts: Vec<String> = Vec::new();
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                if let crate::ir::Statement::AssignExpr { expr, .. }
                | crate::ir::Statement::ExprEval { expr, .. } = stmt
                {
                    collect_expr_command_texts(expr, &mut cmd_texts);
                    cmd_texts.extend(
                        crate::ir_helpers::expression_command_substitutions(expr, registry, None)
                            .in_frame_texts,
                    );
                }
            }
            if let Some(crate::cfg::Terminator::Branch { condition, .. }) = &block.terminator {
                collect_expr_command_texts(condition, &mut cmd_texts);
                cmd_texts.extend(
                    crate::ir_helpers::expression_command_substitutions(condition, registry, None)
                        .in_frame_texts,
                );
            }
        }
        for text in &cmd_texts {
            out.extend(deep.scan_word(text, registry));
        }
        out
    }

    /// W220 — dead-store hint.
    ///
    /// A *dead store* is an
    /// assignment whose value is overwritten before being read —
    /// some other SSA version of the same variable is live, so
    /// this version's value never reaches a user.
    ///
    /// Walks every dead [`Statement`](crate::ir::Statement) chain
    /// in `fu.def_use`, checks that another version of the same
    /// variable has live uses, and emits a Hint at the dead
    /// statement's span.  When the variable's name has a
    /// case-insensitive twin among `defined_vars`, the message
    /// includes a "did you mean…?" suggestion.
    ///
    /// Filters applied:
    ///
    /// 1. **SCCP-unreachable blocks** — definitions in blocks
    ///    SCCP proved unreachable are reported as O107 by the
    ///    optimiser and intentionally suppressed here so we
    ///    don't double-up on dead-code calls.
    /// 2. **Scope aliases** (`global` / `upvar`) — writes are
    ///    visible in another scope; the local "no use" verdict
    ///    is unsafe.
    /// 3. **Cross-event vars** — for `pkgIndex.tcl` `$dir` and
    ///    iRules `::when::*` cross-event defs/imports, a write
    ///    in one event may be read in another at runtime.
    /// 4. **Globals (`::`-prefixed)** — externally consumed.
    /// 5. **Side-effecting stores** — only `AssignConst`,
    ///    `AssignValue` without `[`, and `AssignExpr` without a
    ///    command call are considered.  `Call.defs`, `Incr`, and
    ///    other side-effecting writes shouldn't be flagged
    ///    because removing the assignment would also drop the
    ///    side effect.
    pub(super) fn emit_dead_store_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        defined_vars: &HashSet<String>,
        scope_aliases: &HashSet<String>,
        cross_event_vars: &HashSet<String>,
    ) {
        use crate::def_use::DefKind;
        use crate::ir::Statement;
        use crate::ir_helpers::expr_has_command;
        use std::fmt::Write as _;
        // A dynamic read (`[set $name]`, `subst $tmpl`) can observe *any*
        // store, so "this assignment is never read" is unprovable anywhere in
        // the function.  Abstain toward silence.
        if fu.unseen_effects.view(Policy::Lenient).may_read_by_name() {
            return;
        }
        let hidden_reads = self.substitution_hidden_reads(fu);
        // Array-element / dict-path writes the
        // name-level SSA mis-folds but that a read actually observes.
        let place_suppressed = self.place_suppressed_dead_stores(fu);
        for chain in fu.def_use.chains.values() {
            if !chain.is_dead() || chain.definition.kind != DefKind::Statement {
                continue;
            }
            let (var, version) = &chain.key;
            // A name read inside a command substitution / expr / branch
            // condition the version-precise `used` set can't see keeps every
            // write of it alive (`set i 0` before `[incr i $j]`). Suppress at
            // name level.
            if hidden_reads.contains(var) {
                continue;
            }
            // Globals (``::``-prefixed) are externally consumed.
            if var.starts_with("::") {
                continue;
            }
            // Interpreter-provided special variables (``auto_path``, ``env``,
            // ``tcl_precision``, …) are read by the runtime / auto-loader even
            // when the script never reads them back, so ``set auto_path …`` is
            // not a dead store.  Dialect-aware: the iRules set differs.
            if self.externally_read(var) {
                continue;
            }
            // A synthetic may-def (base refresh / element fan) is not a
            // write the user made — never a reportable dead store.
            if fu.ssa.is_synthetic_def(
                &chain.definition.block,
                chain.definition.statement_index,
                var,
            ) {
                continue;
            }
            // A call to a command the module cannot see may read the name the
            // store leaves, as it may read a `::`-qualified one.
            if fu.ssa.name_is_observed_by_unseen_call(var, *version) {
                continue;
            }
            // The *direct* base def of a dynamic-key element write
            // (`set a($k) 9` defs base `a` directly): its liveness is
            // carried by the fanned element chains, which exact-name
            // liveness can't see — never report the base.
            if !var.contains('(') && def_is_element_write(fu, &chain.definition) {
                continue;
            }
            // Aliases and cross-event names can be read outside this scope.
            // Other observations, such as a scalar used by an element store,
            // are also absent from the SSA def-use chains.
            let var_base = crate::naming::normalise_var_name(var);
            if [var.as_str(), var_base].into_iter().any(|name| {
                scope_aliases.contains(name)
                    || fu.cfg.alias_observed_vars.contains(name)
                    || cross_event_vars.contains(name)
            }) || crate::optimiser::elimination::store_observed_outside_ssa(fu, var)
            {
                continue;
            }
            // Suppress dead stores in SCCP-unreachable blocks —
            // O107 already reports the whole block as dead, and
            // re-flagging individual stores inside it adds noise.
            if !fu
                .cfg
                .block_id(&chain.definition.block)
                .is_some_and(|id| fu.sccp.executable_blocks.contains(&id))
            {
                continue;
            }
            // A dead assignment is W220 whether or not the variable is also
            // unused overall: the assignment-level dead store (W220) and,
            // when the variable is never read at all, the variable-level
            // unused hint (W211) are distinct diagnostics with distinct
            // fixes (drop this assignment vs. drop the variable).  Fires
            // on any dead store regardless of other live versions.
            let Some(block) = fu.cfg.block_by_name(&chain.definition.block) else {
                continue;
            };
            let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
                continue;
            };
            let Some(stmt) = block.statements.get(idx) else {
                continue;
            };
            // IR-statement type filter.
            // Only pure assignments are reportable; side-effecting
            // writes (``Call``, ``Incr``, command-substitution
            // values, expressions invoking commands) are skipped
            // because dropping them would also drop the side
            // effect.
            match stmt {
                Statement::AssignConst { .. } => {}
                Statement::AssignValue { value, .. } => {
                    if value.contains('[') {
                        continue;
                    }
                }
                Statement::AssignExpr { expr, .. } => {
                    if expr_has_command(expr) {
                        continue;
                    }
                }
                _ => continue,
            }
            // Suppress when this element write is observed by a read the
            // name-level SSA can't see (place-model overlap).
            if place_suppressed.contains(&(
                chain.definition.block.clone(),
                chain.definition.statement_index,
            )) {
                continue;
            }
            let cmd_span = fu.abs_span(stmt.span());
            if cmd_span.is_empty() {
                continue;
            }
            // Anchor at the variable name (the assignment target), not the
            // command-start column.
            let span = self.narrow_to_assigned_name(cmd_span).unwrap_or(cmd_span);
            let mut message = format!("Assignment to '{var}' is never read");
            if let Some(similar) = find_case_mismatch(var, defined_vars) {
                let _ = write!(message, "; did you mean '{similar}'?");
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W220,
                    span,
                    message,
                    Severity::Hint,
                ));
        }
    }

    /// Whether the statement at `stmt_span` substitutes a command in its
    /// words. The place fact before the statement does not hold what that
    /// command does first: `puts "[eval {set a(j) 1}] $a(j)"` reads the element
    /// the substitution sets. A statement that does not lex counts as one.
    fn substitutes_a_command(&self, stmt_span: tcl_lexer::Span) -> bool {
        let Some(slice) = source_slice(&self.source, stmt_span) else {
            return true;
        };
        tcl_lexer::Lexer::with_source_map(tcl_lexer::SourceMap::new(&slice), self.lexer_config())
            .tokenise_all()
            .map_or(true, |tokens| {
                tokens
                    .iter()
                    .any(|token| token.kind == tcl_lexer::TokenType::Cmd)
            })
    }

    /// Narrow a whole-command span to its assignment-target token (the
    /// second word, `argv[1]`), returning that token's absolute span — or
    /// `None` when it can't be located, so callers fall back to the command
    /// span.  W211 / W220 anchor at the variable-name column, not the command
    /// start.  Re-lexes the command's own source slice (token-based) and
    /// takes the first non-separator word after the command name.
    fn narrow_to_assigned_name(&self, stmt_span: tcl_lexer::Span) -> Option<tcl_lexer::Span> {
        let base = stmt_span.start();
        let slice = source_slice(&self.source, stmt_span)?;
        let toks = tcl_lexer::Lexer::with_source_map(
            tcl_lexer::SourceMap::new(&slice),
            self.lexer_config(),
        )
        .tokenise_all()
        .ok()?;
        let name = toks
            .iter()
            .filter(|t| {
                !matches!(
                    t.kind,
                    tcl_lexer::TokenType::Sep
                        | tcl_lexer::TokenType::Eol
                        | tcl_lexer::TokenType::Comment
                )
            })
            .nth(1)?;
        Some(tcl_lexer::Span::new(
            name.span.start() + base,
            name.span.end() + base,
        ))
    }

    /// Narrow a whole-command span to the `$var` read token for *var*,
    /// returning that token's absolute span — or `None` when no matching
    /// `Var` token is found anywhere in the statement (the caller falls
    /// back to the command span).  W210 anchors at the variable read, not
    /// the command-start column.
    ///
    /// The read is frequently nested inside a command substitution
    /// (`set x [cmd $var]`, `if {[llength $var]} …`), so the scan descends
    /// into `Cmd` tokens' inner scripts rather than stopping at the
    /// top-level word walk.  Braced (`Str`) words are literal text — a
    /// `$var` inside one is not a read — so they are never descended.
    fn narrow_to_read_var(&self, stmt_span: tcl_lexer::Span, var: &str) -> Option<tcl_lexer::Span> {
        // De-sigil + drop any array-index suffix so `$a(k)` / `${a}` / `$a`
        // all compare equal to the chain's scalar/element base name.
        fn base(text: &str) -> &str {
            let inner = text.strip_prefix("${").map_or_else(
                || text.strip_prefix('$').unwrap_or(text),
                |i| i.strip_suffix('}').unwrap_or(i),
            );
            inner.split('(').next().unwrap_or(inner)
        }
        /// First `$target` `Var` token within `slice` (whose absolute start
        /// is `abs_base`), descending into command-substitution contents.
        /// `depth` bounds pathological nesting.
        fn find_var(
            slice: &str,
            abs_base: u32,
            target: &str,
            config: tcl_lexer::LexerConfig,
            depth: u8,
        ) -> Option<tcl_lexer::Span> {
            if depth > 4 {
                return None;
            }
            let sm = tcl_lexer::SourceMap::new(slice);
            let toks = tcl_lexer::Lexer::with_source_map(tcl_lexer::SourceMap::new(slice), config)
                .tokenise_all()
                .ok()?;
            for t in &toks {
                match t.kind {
                    tcl_lexer::TokenType::Var if base(sm.token_text(*t)) == target => {
                        return Some(tcl_lexer::Span::new(
                            t.span.start() + abs_base,
                            t.span.end() + abs_base,
                        ));
                    }
                    // A `[…]` word: recurse into its inner script (the span
                    // covers `[inner` and excludes the closing `]`; the
                    // content starts past the opening bracket).
                    tcl_lexer::TokenType::Cmd => {
                        let content_start = t.span.start() as usize + usize::from(t.content_offset);
                        let content_end = t.span.end() as usize;
                        if let Some(inner) = slice.get(content_start..content_end)
                            && inner.contains('$')
                            && let Some(found) = find_var(
                                inner,
                                abs_base + t.span.start() + u32::from(t.content_offset),
                                target,
                                config,
                                depth + 1,
                            )
                        {
                            return Some(found);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        let target = base(var);
        let slice = source_slice(&self.source, stmt_span)?;
        find_var(&slice, stmt_span.start(), target, self.lexer_config(), 0)
    }

    /// Whether the runtime reads `var` when the script does not — a special
    /// variable such as `auto_path`, whose write the host observes — under
    /// the analyser's registry, pack-declared rows included.
    fn externally_read(&self, var: &str) -> bool {
        self.registry
            .as_deref()
            .unwrap_or_else(|| tcl_registry::default_registry())
            .is_externally_read(
                crate::naming::normalise_var_name(var),
                Some(self.analysis_context().context().authoring_query()),
            )
    }

    /// W211 — unused-variable hint.
    ///
    /// Fires when an
    /// assignment's variable has no live uses **and** no other
    /// SSA version is live (so the variable is entirely unused
    /// — distinct from W220's overwritten-before-read case).
    ///
    /// Three filters apply:
    ///
    /// 1. **Scope aliases** (``global`` / ``upvar``) — writes
    ///    are visible in the aliased scope, so a "no local use"
    ///    verdict is unsafe.
    /// 2. **Textual references** — variable names that appear
    ///    inside a ``"$x"`` string interpolation or a
    ///    ``Return`` value are kept live; the def-use builder
    ///    doesn't track those reads.
    /// 3. **Empty spans** — synthetic IR statements with no
    ///    user-visible source text.
    ///
    /// "Did you mean…?" suggestions use case-insensitive
    /// matching against the function's defined-variable set.
    pub(super) fn emit_unused_variable_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        defined_vars: &HashSet<String>,
        scope_aliases: &HashSet<String>,
        textually_referenced: &HashSet<String>,
    ) {
        use crate::def_use::DefKind;
        use std::fmt::Write as _;
        // A dynamic read (`foreach v [info locals] {… [set $v] …}`) reaches
        // every local by a name no literal `$x` token spells, so "set but
        // never used" is unprovable.  Abstain toward silence.
        if fu.unseen_effects.view(Policy::Lenient).may_read_by_name() {
            return;
        }
        // W211 is a per-variable verdict ("the variable is set but never
        // used"), not per-assignment: a variable set several times and never
        // read fires once, at its earliest definition. Collect the earliest
        // reportable span per variable, then emit a single W211 per unused
        // variable.
        let mut earliest: std::collections::HashMap<String, tcl_lexer::Span> =
            std::collections::HashMap::new();
        let observed_by_unseen_calls = names_observed_by_unseen_calls(fu);
        for chain in fu.def_use.chains.values() {
            if !chain.is_dead() || chain.definition.kind != DefKind::Statement {
                continue;
            }
            let (var, version) = &chain.key;
            // Namespace variables and aliases may have readers outside the
            // variable's own SSA chains, as do reads found only in source.
            if var.contains("::")
                || scope_aliases.contains(var)
                || fu.cfg.alias_observed_vars.contains(var)
                || fu
                    .cfg
                    .alias_observed_vars
                    .contains(crate::naming::normalise_var_name(var))
                || textually_referenced.contains(var)
                || observed_by_unseen_calls.contains(var.as_str())
                || crate::optimiser::elimination::store_observed_outside_ssa(fu, var)
            {
                continue;
            }
            // A synthetic may-def (base refresh / element fan) is not a
            // write the user made — the element's own chain reports.
            if fu.ssa.is_synthetic_def(
                &chain.definition.block,
                chain.definition.statement_index,
                var,
            ) {
                continue;
            }
            // Interpreter-provided special variables (``auto_path``, ``env``,
            // …) are consumed by the runtime even when the script never reads
            // them, so a bare ``set auto_path …`` is not an unused variable.
            // Dialect-aware via the special-variable registry.
            if self.externally_read(var) {
                continue;
            }
            // Only emit when no other SSA version of this var is
            // live — the W220 path handles overwritten cases.
            let any_other_live = fu
                .def_use
                .chains
                .iter()
                .any(|(k, c)| k.0 == *var && k.1 != *version && !c.is_dead());
            if any_other_live {
                continue;
            }
            let Some(block) = fu.cfg.block_by_name(&chain.definition.block) else {
                continue;
            };
            let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
                continue;
            };
            let Some(stmt) = block.statements.get(idx) else {
                continue;
            };
            // Only pure assignments are reportable as "set but never used".
            // A variable written by a command (`scan` / `binary scan` /
            // `regexp -> capture`, etc.) or a barrier is a command output the
            // user may legitimately ignore; `Statement::Call` /
            // `Statement::Barrier` defs are skipped.  This is deliberate
            // policy, not a gap: a destructuring writer's surplus output
            // (`binary scan $d H2H* type rest` with
            // `rest` unread) is how Tcl spells "ignore the remainder" — there
            // is no `_` placeholder — so flagging it would punish the idiom.
            if matches!(
                stmt,
                crate::ir::Statement::Call { .. } | crate::ir::Statement::Barrier { .. }
            ) {
                continue;
            }
            // The CFG span is relative to the unit's `base_offset`.
            let cmd_span = fu.abs_span(stmt.span());
            if cmd_span.is_empty() {
                continue;
            }
            // Anchor at the variable name (the assignment target), not the
            // command-start column.
            let span = self.narrow_to_assigned_name(cmd_span).unwrap_or(cmd_span);
            earliest
                .entry(var.clone())
                .and_modify(|s| {
                    if span.start() < s.start() {
                        *s = span;
                    }
                })
                .or_insert(span);
        }
        let mut entries: Vec<(String, tcl_lexer::Span)> = earliest.into_iter().collect();
        entries.sort_by_key(|(_, span)| span.start());
        // A variable that is set-but-never-used gets a W211 at its assignment's
        // name token. The dead-store pass (W220), which ran first, already
        // anchored a "never read" hint at the *same* token for that single
        // assignment — a redundant double-emit. W211 ("never used at all") is
        // the more informative message, so drop the co-located W220. Keyed on
        // the exact span, so a genuinely distinct dead store of a
        // multiply-assigned variable is untouched.
        let w211_spans: std::collections::HashSet<tcl_lexer::Span> =
            entries.iter().map(|(_, span)| *span).collect();
        self.result
            .diagnostics
            .retain(|d| !(d.code == DiagCode::W220 && w211_spans.contains(&d.span)));
        for (var, span) in entries {
            let mut message = format!("Variable '{var}' is set but never used");
            if let Some(similar) = find_case_mismatch(&var, defined_vars) {
                let _ = write!(message, "; did you mean '{similar}'?");
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W211,
                    span,
                    message,
                    Severity::Hint,
                ));
        }
    }

    /// H300 — possible paste error (duplicate dead-store with
    /// identical literal).
    ///
    /// When two consecutive
    /// statements in the same block are both dead stores AND
    /// share the same paste-fingerprint
    /// (same variable name + same trimmed literal value), emit
    /// a Hint at the *second* statement's span — the duplicate
    /// is the one that's almost certainly a paste error.
    ///
    /// Variables whose names start with ``_`` are excluded from
    /// the heuristic on the assumption that the leading
    /// underscore signals the user has flagged them as
    /// intentional.
    pub(super) fn emit_possible_paste_error_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) {
        use crate::def_use::DefKind;

        // Pre-compute, per block, the set of statement indices
        // that are dead stores.  Walk every dead Statement-kind
        // chain in def_use, bucket by block.
        let mut dead_idx: FxHashMap<&str, FxHashSet<usize>> = FxHashMap::default();
        for chain in fu.def_use.chains.values() {
            if !chain.is_dead() || chain.definition.kind != DefKind::Statement {
                continue;
            }
            let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
                continue;
            };
            dead_idx
                .entry(chain.definition.block.as_str())
                .or_default()
                .insert(idx);
        }

        for block in fu.cfg.blocks.values() {
            let Some(dead_indices) = dead_idx.get(block.name.as_str()) else {
                continue;
            };
            // Walk consecutive pairs (idx, idx + 1).  Only the
            // first must be dead — the second's
            // dead-status is irrelevant; what matters is whether
            // the value being assigned matches.
            for idx in 0..block.statements.len().saturating_sub(1) {
                if !dead_indices.contains(&idx) {
                    continue;
                }
                let Some(first) = super::utils::possible_paste_fingerprint(&block.statements[idx])
                else {
                    continue;
                };
                let Some(second) =
                    super::utils::possible_paste_fingerprint(&block.statements[idx + 1])
                else {
                    continue;
                };
                if first != second {
                    continue;
                }
                let (var_name, literal) = first;
                if var_name.starts_with('_') {
                    continue;
                }
                let span = fu.abs_span(block.statements[idx + 1].span());
                if span.is_empty() {
                    continue;
                }
                let pretty = super::utils::format_literal_for_message(&literal);
                let message = format!(
                    "Possible paste error: repeated assignment to '{var_name}' \
                     with static value '{pretty}'; \
                     did you mean to assign a different variable?"
                );
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::H300,
                        span,
                        message,
                        Severity::Hint,
                    ));
            }
        }
    }

    /// Absolute source spans of each formal parameter's *name*, in
    /// declaration order and index-aligned with `ir_proc.params`.
    ///
    /// The parameter-list word is the first word after the proc-name token
    /// (recovered from the recorded [`crate::analyser::types::ProcDef::name_span`]);
    /// its name spans are delegated to [`param_name_spans`] — the same helper
    /// go-to-definition/rename use, so W214's range matches them exactly.
    /// Returns an empty vec when the proc isn't in `all_procs` or the word
    /// can't be isolated, so the caller falls back to the whole-def span.
    fn param_name_spans_for(&self, ir_proc: &crate::ir::Procedure) -> Vec<tcl_lexer::Span> {
        let Some(pdef) = self.result.all_procs.get(&ir_proc.qualified_name) else {
            return Vec::new();
        };
        let bytes = self.source.as_bytes();
        // Skip whitespace between the proc name and the parameter-list word.
        let mut i = pdef.name_span.end() as usize;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        let end = if bytes.get(i) == Some(&b'{') {
            // Braced list — advance to the matching close brace.
            let mut level = 0u32;
            let mut j = i;
            while j < bytes.len() {
                match bytes[j] {
                    b'{' => level += 1,
                    b'}' => {
                        level -= 1;
                        if level == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            j
        } else {
            // Bare single-word parameter list — to the next whitespace.
            let mut j = i;
            while j < bytes.len() && !bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            j
        };
        let Some(raw) = self.source.get(start..end) else {
            return Vec::new();
        };
        param_name_spans(raw, u32::try_from(start).unwrap_or(u32::MAX))
    }

    /// Whether `ir_proc` is a definition the analyser could not read: lowering
    /// recovers a procedure from an unterminated command the analyser walks
    /// past as partial, so it has no `ProcDef` and its span holds the
    /// partial-command error. Its parameter list cannot be located, and an
    /// unfinished body is no evidence that a parameter goes unused.
    fn is_unread_partial_definition(&self, ir_proc: &crate::ir::Procedure) -> bool {
        if self.result.all_procs.contains_key(&ir_proc.qualified_name) {
            return false;
        }
        let range = ir_proc.span.as_range();
        self.result.diagnostics.iter().any(|d| {
            matches!(
                d.code,
                DiagCode::E103 | DiagCode::E200 | DiagCode::E201 | DiagCode::E202 | DiagCode::E203
            ) && range.contains(&(d.span.start() as usize))
        })
    }

    /// W214 — unused-parameter hint.
    ///
    /// For every parameter
    /// declared in `ir_proc.params`, check whether any def-use
    /// chain for the parameter (any SSA version) has live uses.
    /// When all chains are dead, the parameter is unused —
    /// emit a Hint at the parameter's *name* span (falling back to the
    /// proc's span when the name can't be located), so each unused param
    /// gets its own tight squiggle instead of stacking on the whole proc.
    pub(super) fn emit_unused_param_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        ir_proc: &crate::ir::Procedure,
    ) {
        // Empty-body procs (``proc foo {a b} {}``) are signature
        // placeholders — stubs declaring an API whose implementation
        // lives elsewhere.  Every parameter is necessarily "unused"
        // since there is no body to use it, so flagging is pure noise.
        if ir_proc.body.statements.is_empty() {
            return;
        }
        if self.is_unread_partial_definition(ir_proc) {
            return;
        }
        // Per-parameter name spans (index-aligned with `ir_proc.params`); an
        // empty result means we couldn't isolate the list and fall back to the
        // whole-definition span below.
        let param_spans = self.param_name_spans_for(ir_proc);
        let mut unused: Vec<(usize, String)> = Vec::new();
        for (idx, param) in ir_proc.params.iter().enumerate() {
            // Tcl's variadic ``args`` parameter is conventionally
            // declared even when unused (as a "consume the rest"
            // marker).  Skip it from W214.
            if param == "args" {
                continue;
            }
            // Positional keyword markers: a param *written* as a quoted
            // literal (snit-style ``{"as" ""}``) is a syntactic placeholder
            // consumed by being PRESENT in the call form, not read as a
            // variable.  Flagging it is noise.  The marker lives in the source
            // spelling, not the name: Tcl decodes the quotes away (tclsh 9.0
            // — ``proc p {"as" v} {}`` → ``info args p`` is ``as v``), so the
            // test is on the declaration text the name span covers.
            // Conservative: only a spelling that starts AND ends with ``"``.
            if param_spans
                .get(idx)
                .and_then(|span| self.source.get(span.as_range()))
                .is_some_and(|spelling| {
                    spelling.len() >= 2 && spelling.starts_with('"') && spelling.ends_with('"')
                })
            {
                continue;
            }
            let any_live = fu
                .def_use
                .chains
                .iter()
                .any(|(k, c)| k.0 == *param && !c.is_dead());
            if any_live {
                continue;
            }
            // Fallback: the def-use builder doesn't track variable
            // references inside ``[expr {...}]`` command
            // substitutions or arbitrary nested ``[cmd ...]``
            // bodies that don't lower into a structured IR.
            // If the body source contains a ``$param`` /
            // ``${param}`` reference anywhere, treat the parameter
            // as used and skip W214.  Saves the W214 over-emit on
            // ``proc f {x} { return [expr {$x + 1}] }``-style bodies.
            if let Some(body_source) = ir_proc.body_source.as_deref()
                && body_references_param(body_source, param, self.lexer_config())
            {
                continue;
            }
            unused.push((idx, param.clone()));
        }
        if unused.is_empty() {
            return;
        }
        // Dispatch-protocol suppression: when ≥3 peer procs in this
        // namespace share this proc's leading-param signature AND an
        // arity-compatible variable-command dispatcher exists, the leading
        // params are an external contract, not genuinely unused.  Computed
        // only when there is something to report.
        let ns = namespace_of(&ir_proc.qualified_name);
        let leading: Vec<String> = ir_proc
            .params
            .iter()
            .take_while(|p| *p != "args")
            .cloned()
            .collect();
        let protocol_params: HashSet<String> = if !leading.is_empty()
            && self
                .dispatch_protocol_signatures()
                .contains(&(ns, leading.clone()))
        {
            leading.into_iter().collect()
        } else {
            HashSet::new()
        };
        for (idx, param) in unused {
            if protocol_params.contains(&param) {
                continue;
            }
            let message = format!(
                "Parameter '{param}' of proc '{name}' is unused",
                name = ir_proc.qualified_name,
            );
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W214,
                    param_spans.get(idx).copied().unwrap_or(ir_proc.span),
                    message,
                    Severity::Hint,
                ));
        }
    }

    /// Identify `(namespace, leading-param-list)` pairs that look like a
    /// **dispatch protocol** — ≥3 peer procs in the same namespace sharing a
    /// leading-param signature dictated by an arity-compatible
    /// variable-command dispatcher.
    fn dispatch_protocol_signatures(&self) -> HashSet<(String, Vec<String>)> {
        // Group user procs by (namespace, leading-param-tuple stopping at `args`).
        let mut groups: FxHashMap<(String, Vec<String>), usize> = FxHashMap::default();
        for (qname, pdef) in &self.result.all_procs {
            let leading: Vec<String> = pdef
                .params
                .iter()
                .take_while(|p| p.name != "args")
                .map(|p| p.name.clone())
                .collect();
            if leading.is_empty() {
                continue;
            }
            *groups.entry((namespace_of(qname), leading)).or_insert(0) += 1;
        }
        let peer_protos: HashSet<(String, Vec<String>)> = groups
            .into_iter()
            .filter(|(_, n)| *n >= 3)
            .map(|(k, _)| k)
            .collect();
        if peer_protos.is_empty() {
            return HashSet::new();
        }
        // Dispatcher evidence: map each dispatcher namespace → the argument
        // counts observed at its variable-command sites.
        let mut dispatcher_ns_argc: FxHashMap<String, FxHashSet<usize>> = FxHashMap::default();
        for site in &self.var_command_sites {
            let off = site.cmd_span.start();
            let dns = self
                .result
                .all_procs
                .iter()
                .find(|(_, p)| p.body_span.start() <= off && off <= p.body_span.end())
                .map_or_else(|| "::".to_string(), |(q, _)| namespace_of(q));
            dispatcher_ns_argc.entry(dns).or_default().insert(site.argc);
        }
        peer_protos
            .into_iter()
            .filter(|(ns_key, params)| {
                let min_argc = params.len();
                dispatcher_ns_argc.iter().any(|(dns, argcs)| {
                    (dns == ns_key || dns.starts_with(&format!("{ns_key}::")))
                        && argcs.iter().any(|&a| a >= min_argc)
                })
            })
            .collect()
    }

    /// W210 + W213 — read-before-set / unset on possibly-undefined.
    ///
    /// Walks every
    /// version-0 chain (`DefKind::Parameter`) in `fu.def_use`
    /// — those are the synthetic defs the def-use builder
    /// emits when a variable is used without a preceding def.
    ///
    /// Distinguishes real proc parameters from synthetic RBS
    /// reads via `ir_proc.params`.  Only emits inside procedures
    /// (i.e. when `ir_proc` is `Some`) — top-level RBS needs the
    /// `globals_written_by_procs` filter.
    ///
    /// Per use site:
    ///
    /// - **Phi-incoming uses** are skipped — they sit at block
    ///   boundaries and don't anchor on a real statement.
    /// - **`unset` without `-nocomplain`** emits W213 (the more
    ///   specific code) instead of W210.  W213 message tells
    ///   the user to add `-nocomplain` rather than initialise
    ///   the variable.
    /// - **`safe_on_uninit` calls** that initialise the variable
    ///   themselves (it's in their `defs`) are skipped —
    ///   commands like `lappend` / `incr` / `dict set` safely
    ///   initialise an uninitialised variable.
    /// - Everything else emits W210 with the canonical
    ///   "read before set" message + optional "did you mean…?"
    ///   suggestion.
    pub(super) fn emit_read_before_set_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        ir_proc: Option<&crate::ir::Procedure>,
        ctx: &ReadBeforeSetCtx<'_>,
    ) -> HashSet<String> {
        use crate::def_use::DefKind;
        use std::fmt::Write as _;

        // A dynamic write (`set $name value`) defines a variable this pass
        // cannot name, so *no* local can still be proved unset (tclsh 9.0.4 /
        // 8.6.14: `proc g {n} {set $n 1; puts $foo}; g foo` prints `1`).
        // Abstain toward silence for the whole function.
        if ctx.unseen.may_write_by_name() {
            return HashSet::new();
        }

        // Top-level RBS uses the ``extra_known_defined`` set
        // (computed from ``globals_written_by_procs``) to suppress
        // W210 on globals that helper procs write.  Inside procs the
        // set is empty.
        let params_owned: HashSet<&str> = match ir_proc {
            Some(p) => p.params.iter().map(String::as_str).collect(),
            None => HashSet::new(),
        };
        let params = &params_owned;

        // W210 fires **once per variable**, at the earliest read-before-set.
        // The def-use walk below
        // visits *every* version-0 use, so record the earliest passing span
        // per variable here and emit after the walk (W213, a distinct code,
        // stays inline).
        let mut w210_min: std::collections::HashMap<String, tcl_lexer::Span> =
            std::collections::HashMap::new();
        let array_defaults = ArrayDefaults::new(fu, self.registry.clone());
        let links = self.same_frame_link_reads(fu, ir_proc, params, ctx);

        for chain in fu.def_use.chains.values() {
            // Version-0 synthetic defs are the undef origin; an
            // `unset`-killed real version, and a phi version that can reach
            // an undef origin (one-branch `set` / try-handler merge), are
            // undef at their reads too — all flow through the same
            // suppression + emission logic below.
            let (var, version) = &chain.key;
            let element_unbound = unbound_element_base(fu, var, *version)
                .is_some_and(|base| array_defaults.none_for(base));
            let explicit_kill = ctx.supp.killed.contains(&chain.key);
            let link_read = links.tracks(var);
            let killed = explicit_kill || element_unbound;
            let link_only = chain.definition.kind != DefKind::Parameter
                && !killed
                && !ctx.supp.can_undef.contains(&chain.key);
            if link_only && !link_read {
                continue;
            }
            if params.contains(var.as_str()) && !link_read {
                continue;
            }
            // Tcl 8.x's registry-declared `tcl_precision` read trace
            // recreates its value after `unset`; an eager startup binding
            // (for example argv) deliberately does not get this exemption.
            let startup = startup_read_facts(
                var,
                (*version, ctx.supp.killed.contains(&chain.key)),
                (ctx.initial_global, ctx.global_aliases),
                self.registry
                    .as_deref()
                    .unwrap_or_else(|| tcl_registry::default_registry()),
                Some(self.analysis_context().context().authoring_query()),
            );
            if startup.lazy_read && ctx.supp.killed.contains(&chain.key) {
                continue;
            }
            // `SPECIAL_VARS` distinguishes recognised runtime-sensitive names
            // from the subset the default host actually makes readable before
            // user code. That entry fact belongs only to this document's
            // initial global frame and version zero: local shadows and a
            // version killed by `unset` are still genuine W210 reads.
            // An element read (`$arr(a)`) of an array whose *base* is
            // defined, aliased, or a parameter anywhere in the function
            // stays silent: which elements a dynamic write / whole-array
            // command created is not statically knowable. An element
            // proven absent at its new version overrides this exemption,
            // and so does a literal element the rung holds unbound where it
            // is read: the rung clobbers every element a whole-array or
            // computed write may make, so an element it holds unbound no
            // write made (#2374). Policy sets are base-keyed.
            let element_point = !link_read
                && !element_unbound
                && array_base_may_be_defined(fu, var, params, ctx, explicit_kill);
            if element_point && !array_defaults.literal_element(var) {
                continue;
            }
            // A fully-qualified read (`$::myVar`, `$ns::var`) explicitly
            // targets the global / a named namespace scope, whose definition
            // may live in another proc, another namespace, or — for a
            // multi-file project — another file entirely.  Single-unit
            // dataflow cannot see those writers, so an otherwise-unresolved
            // qualified read is conservatively exempt. A same-unit `unset`
            // records a killed chain, however, so it must still be reported.
            if var.contains("::") && !killed {
                continue;
            }
            // A scope-aliased local (`global` / `variable` / `upvar` /
            // `namespace upvar` — literal *or* dynamic target) is bound to a
            // variable in another scope, so reading it is not read-before-set.
            // `upvar 1 $name local` and `upvar 1 outer local` are semantically
            // identical: both raise `can't read` only when the *caller*
            // variable is missing — a runtime condition, not a static one — so
            // the dynamic target is suppressed exactly like the literal one
            // (matching C Tcl and the "assume the may-run path does run" stance
            // the loop / cross-event passes already take). A known `unset` of
            // the alias wins over that conservative assumption; a genuinely
            // unrelated local is absent from `scope_aliases` and still fires.
            if ctx.scope_aliases.contains(var) && !killed && !link_read {
                continue;
            }
            if ctx.extra_known_defined.contains(var) {
                continue;
            }
            // `dict with`/`dict update` unpacking + qualified-`variable`
            // alias tails suppress version-0 reads of the unpacked / aliased
            // names (the `puts $a` inside `dict with d {…}` is not RBS).
            // Interproc constant propagation resolves an empty caller dict to
            // CONST("") (keys = ∅, not unknown), so the blanket variant fires
            // on a genuine missing-key read while still suppressing an
            // unknown-shape (mixed-caller / no-caller) dict.
            if ctx.supp.suppresses_read(&chain.key) {
                continue;
            }
            self.record_chain_w210_uses(
                fu,
                chain,
                &W210ChainCtx {
                    supp: ctx.supp,
                    unseen: ctx.unseen,
                    startup,
                    killed_element: element_unbound,
                    links: &links,
                    link_only: link_only || (!killed && ctx.scope_aliases.contains(var)),
                    element_point,
                },
                &mut w210_min,
            );
        }

        let mut entries: Vec<(String, tcl_lexer::Span)> = w210_min.into_iter().collect();
        entries.sort_by_key(|(_, s)| s.start());
        let reported = entries.iter().map(|(var, _)| var.clone()).collect();
        for (var, span) in entries {
            let mut message = format!("Variable '{var}' is read before it is set");
            if let Some(similar) = undefined_var_suggestion(&var, ctx.defined_vars) {
                let _ = write!(message, "; did you mean '{similar}'?");
            }
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W210,
                    span,
                    message,
                    Severity::Warning,
                ));
        }
        reported
    }

    fn same_frame_link_reads(
        &self,
        fu: &crate::compilation_unit::FunctionUnit,
        ir_proc: Option<&crate::ir::Procedure>,
        params: &HashSet<&str>,
        ctx: &ReadBeforeSetCtx<'_>,
    ) -> same_frame_links::ReadFacts {
        if ir_proc.is_none() || ctx.initial_global {
            return same_frame_links::ReadFacts::default();
        }
        same_frame_links::ReadFacts::build(
            fu,
            self.registry.as_deref(),
            params,
            ctx.extra_known_defined,
            &self.head_identities,
        )
    }

    /// Record the earliest read-before-set span for one undef def-use chain
    /// (and emit any W213 `unset`-without-`-nocomplain`).  Walks the chain's
    /// uses, skipping phi-incoming pseudo-uses, auto-creating read-modify-write
    /// targets, existence-guarded reads, and use sites that safely initialise
    /// the variable; survivors update `w210_min` with the earliest read span.
    #[allow(clippy::too_many_lines)] // one pass keeps W210's ordered exemptions and evidence together
    fn record_chain_w210_uses(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        chain: &crate::def_use::DefUseChain,
        ctx: &W210ChainCtx<'_>,
        w210_min: &mut std::collections::HashMap<String, tcl_lexer::Span>,
    ) {
        use crate::def_use::UseKind;
        use crate::ir::Statement;

        let (var, version) = &chain.key;
        for use_site in &chain.uses {
            if matches!(use_site.kind, UseKind::PhiIncoming) {
                continue;
            }
            // A `UseClass::Quoted` use is carried only by a brace-quoted word
            // the statement does not substitute (`puts {$y}` prints `$y` and
            // reads nothing). The use exists so liveness stays conservative
            // about a word that may be evaluated later; it is not a read
            // here, so it can never be read-*before*-set.
            if use_site.class == crate::ssa::UseClass::Quoted {
                continue;
            }
            // A definition its statement left untouched holds the prior
            // version on the paths the solver's outcome runs, and only there:
            // a read in a block that outcome makes unreachable — the match
            // arm of a `regexp` that never matches — reads a written value.
            if ctx.supp.preserved_undef.contains(&chain.key)
                && fu
                    .cfg
                    .block_id(&use_site.block)
                    .is_none_or(|id| !fu.sccp.executable_blocks.contains(&id))
            {
                continue;
            }
            // An after-loop read of a variable the loop body defines on every
            // iteration is not read-before-set (see
            // `UndefSuppression::loop_entry_only_undef`): we assume a may-run
            // loop runs, matching C Tcl. A read *inside* the loop body still
            // fires.
            if ctx.supp.after_loop_defined(&chain.key, &use_site.block) {
                continue;
            }
            // A read at or after an `expr` substitution's write of the name.
            if fu.cfg.block_id(&use_site.block).is_some_and(|block| {
                ctx.supp.written_by_substitution_before(
                    var,
                    &fu.ssa,
                    block,
                    use_site.statement_index,
                ) || (!ctx.killed_element
                    && !ctx.supp.killed.contains(&chain.key)
                    && ctx.supp.written_by_dictionary_before(
                        var,
                        &fu.ssa,
                        block,
                        use_site.statement_index,
                    ))
            }) {
                continue;
            }
            // A name nothing in the function assigns, read after code the module
            // cannot see: the code may have set it, as a sourced file or a
            // command the module does not define may set a global.
            if *version == 0
                && fu.cfg.block_id(&use_site.block).is_some_and(|block| {
                    ctx.unseen
                        .ran_before_must(&fu.ssa, block, use_site.statement_index)
                })
            {
                continue;
            }
            let Some(block) = fu.cfg.block_by_name(&use_site.block) else {
                continue;
            };
            let (span, stmt_opt): (tcl_lexer::Span, Option<&Statement>) =
                if use_site.statement_index == -1 {
                    let Some(span) = block
                        .terminator
                        .as_ref()
                        .and_then(crate::cfg::Terminator::span)
                    else {
                        continue;
                    };
                    (fu.abs_span(span), None)
                } else {
                    let Ok(idx) = usize::try_from(use_site.statement_index) else {
                        continue;
                    };
                    let Some(stmt) = block.statements.get(idx) else {
                        continue;
                    };
                    (fu.abs_span(stmt.span()), Some(stmt))
                };
            if span.is_empty() {
                continue;
            }
            let linked = ctx.links.at(&use_site.block, use_site.statement_index, var);
            if ctx.link_only && linked != Some(Existence::Unbound) {
                continue;
            }
            if ctx.element_point
                && (may_define_at(fu, use_site, var)
                    || self.substitutes_a_command(span)
                    || reportable_link_or_place(fu, use_site, var, linked)
                        != Some(Existence::Unbound))
            {
                continue;
            }
            if (ctx.killed_element || ctx.element_point)
                && reads_only_array_base(
                    stmt_opt,
                    var,
                    self.registry.as_deref(),
                    self.lexer_config(),
                )
            {
                continue;
            }
            // A `$var` read inside an opaque body-role script that also
            // defines `var` earlier in the same script reads that script's
            // *own* local, not the outer variable — so it is not a read of an
            // undefined outer name. `interp eval PATH { set x 1; expr {$x + 1}
            // }` runs its body in a child interpreter whose statements are
            // never flattened into this function's CFG, leaving the whole
            // script scanned as one `Statement::Barrier` value: the `$x` read
            // and the body-local `set x` collapse onto that single statement,
            // so the version-0 chain shows a read with no visible def and
            // W210 would false-fire. This is the only place the body-local
            // write is visible.
            if barrier_body_locally_sets(
                stmt_opt,
                var,
                self.registry.as_deref(),
                self.lexer_config(),
                (&self.head_identities, span.start()),
            ) {
                continue;
            }
            // A statement the lowering synthesised to carry an effect — the
            // `<cond>` placeholder holding a branch condition's substitution
            // reads, or `<word-effects>` holding a word's — has no source
            // word to anchor a read at: its span is the whole `if` or the whole
            // host statement. And the reads it carries are precisely the
            // existence-tolerant ones — `[info exists x]` is the idiom for a
            // name that may be unset, `[incr n]` creates its target on 8.5+ —
            // so a read recorded there is not evidence of a read-before-set.
            // Recording them made W210 fire on
            // `if {[info exists q]} {…} else {…}`, which tclsh runs cleanly
            // (#2132).
            if stmt_opt.is_some_and(statement_is_synthetic_effect) {
                continue;
            }
            // Skip the existence-query word itself and reads in the region
            // an enclosing `[info exists X]` guard proves `X` bound, save a
            // read the rung holds unbound where the guard's test found it
            // possibly bound: the guard proves the version it tested, not the
            // one an `unset` in its region leaves (#2371). A place unbound at
            // every test leaves the region dead, so nothing in it is reported.
            if is_existence_query_word(stmt_opt, var, self.registry.as_deref(), self.lexer_config())
                || self.tolerates_absent_read(stmt_opt, var, span)
                || self.expression_guards_use(stmt_opt, block.terminator.as_ref(), var, span)
                || fu.cfg.block_id(&use_site.block).is_some_and(|block| {
                    fu.sccp.guarded(&fu.ssa, var, block)
                        && (reportable_link_or_place(fu, use_site, var, linked)
                            != Some(Existence::Unbound)
                            || !guard_tested_possibly_bound(fu, var, block))
                })
            {
                continue;
            }
            // An unbind of the place — a command the registry declares
            // `DESTROYS_VARIABLE`, under the spelling the source uses —
            // reads the existence fact where it runs: W213 is
            // definite on an unbound place, "may not exist" on a may-bound
            // one, and nothing on a bound one or where the run computed no
            // fact. The `-nocomplain` form raises nothing, so it reports
            // neither W213 nor, since destroying is no read, W210.
            if let Some(Statement::Call {
                command,
                args,
                tokens,
                ..
            }) = stmt_opt
                && destroys_variable(self.registry.as_deref(), command)
            {
                if args.iter().any(|a| a == "-nocomplain") {
                    continue;
                }
                let Some(fact) = reportable_link_or_place(fu, use_site, var, linked) else {
                    continue;
                };
                // Eager startup bindings (`argv`, `tcl_version`, …) already
                // exist when their first `unset` runs. A lazy read trace is
                // different: its first `unset` still errors until an earlier
                // actual read has materialised its value in this block.
                if ctx.startup.initially_bound
                    || (ctx.startup.lazy_read
                        && chain.uses.iter().any(|prior| {
                            prior.block == use_site.block
                                && prior.statement_index >= 0
                                && prior.statement_index < use_site.statement_index
                                && prior.class != crate::ssa::UseClass::Quoted
                        }))
                {
                    continue;
                }
                let message = if fact == Existence::Unbound {
                    format!(
                        "Variable '{var}' does not exist here; \
                         use 'unset -nocomplain' to suppress the error",
                    )
                } else {
                    format!(
                        "Variable '{var}' may not exist; \
                         use 'unset -nocomplain' to suppress the error",
                    )
                };
                // Narrow the squiggle to the offending variable word (so
                // `unset a b c` flags only the missing name), and attach a
                // quick fix that inserts `-nocomplain` right after `unset` —
                // the same fix the LSP layer synthesises, carried on the
                // diagnostic itself so every editor surfaces it uniformly.
                let (diag_span, fixes) = w213_span_and_fix(fu, tokens.as_ref(), var, span);
                self.result.diagnostics.push(
                    crate::analyser::types::Diagnostic::new(
                        DiagCode::W213,
                        diag_span,
                        message,
                        Severity::Warning,
                    )
                    .with_fixes(fixes),
                );
                continue;
            }
            // A use site that itself safely initialises the variable
            // (`safe_on_uninit` calls like `lappend`/`dict set`, or an
            // `incr` of its own target) is not read-before-set, and neither
            // is an embedded cell update's read.
            if use_site_safe_initialises(stmt_opt, var) || embedded_cell_update_read(stmt_opt, var)
            {
                continue;
            }
            // This is an ordinary initial read, not the destructive `unset`
            // target handled above.  Its startup fact is registry-owned and
            // applies to the initial global frame, a qualified global, or a
            // registry-declared global alias — never a same-named local.
            if ctx.startup.readable {
                continue;
            }
            // The existence rung has the last word: a read at a place
            // bound there, or where the run computed no fact, is no
            // read-before-set.
            if reportable_link_or_place(fu, use_site, var, linked).is_none() {
                continue;
            }
            // Anchor at the `$var` read token; fall back to the command
            // span when the read is nested inside a quoted/compound word.
            let read_span = self.narrow_to_read_var(span, var).unwrap_or(span);
            w210_min
                .entry(var.clone())
                .and_modify(|s| {
                    if read_span.start() < s.start() {
                        *s = read_span;
                    }
                })
                .or_insert(read_span);
        }
    }

    /// An absent-tolerant name argument still counts as a read for liveness.
    /// Exempt its W210 only if every read of the same name here is tolerant.
    fn tolerates_absent_read(
        &self,
        stmt: Option<&crate::ir::Statement>,
        name: &str,
        span: tcl_lexer::Span,
    ) -> bool {
        let (Some(stmt), Some(registry)) = (stmt, self.registry.as_deref()) else {
            return false;
        };
        let embedded = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        let nested = embedded.all_commands().filter_map(|words| {
            let (command, args) = words.split_first()?;
            let command = self
                .head_identities
                .resolve(command.literal()?, span.start());
            Some((
                command.spec_name(),
                args.iter()
                    .map(crate::ir_helpers::CommandWord::invocation_word)
                    .collect::<Vec<_>>(),
            ))
        });
        let config = self.lexer_config();
        let direct = statement_invocation_words(stmt, config);
        let direct_head = self
            .head_identities
            .resolve(stmt.canonical_command_or_source(), span.start());
        let reads = nested.chain(direct.as_ref().map(|args| {
            (
                direct_head.spec_name(),
                args.iter()
                    .map(crate::registry_invocation::EffectiveInvocationWord::as_registry_word)
                    .collect(),
            )
        }));
        let mut tolerant = false;
        for (command, args) in reads {
            match absent_read_policy(command, &args, name, registry) {
                Some(false) => return false,
                Some(true) => tolerant = true,
                None => {}
            }
        }
        tolerant && !statement_substitutes_name(stmt, name, registry, config)
    }

    fn expression_guards_use(
        &self,
        stmt: Option<&crate::ir::Statement>,
        terminator: Option<&crate::cfg::Terminator>,
        name: &str,
        span: tcl_lexer::Span,
    ) -> bool {
        use crate::cfg::Terminator;
        use crate::ir::Statement;
        use crate::tcl_expr_eval::{ConditionReading, FoldPolicy};
        use crate::var_refs::{VarReferenceScanner, VarScanOptions};

        let expr = match stmt {
            Some(
                Statement::ExprEval { expr, .. }
                | Statement::AssignExpr { expr, .. }
                | Statement::Return {
                    expr: Some(expr), ..
                },
            ) => expr,
            None => match terminator {
                Some(Terminator::Branch { condition, .. }) => condition,
                Some(Terminator::Return {
                    expr: Some(expr), ..
                }) => expr,
                _ => return false,
            },
            Some(stmt) => return self.nested_expressions_guard_use(stmt, name, span),
        };
        let registry = self
            .registry
            .as_deref()
            .unwrap_or_else(|| tcl_registry::default_registry());
        let config = self.lexer_config();
        let trusted =
            |head: &str| self.head_identities.resolve(head, span.start()).spec_name() == head;
        let reading = ConditionReading {
            registry,
            config,
            policy: FoldPolicy::from_registry(registry),
            trusted: &trusted,
        };
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: true,
                element_qualified: true,
                ..Default::default()
            },
            config,
        );
        if let Some(Statement::AssignExpr {
            name: target,
            name_braced: false,
            ..
        }) = stmt
            && scanner.scan_word(target, registry).contains(name)
        {
            return false;
        }
        scanner.expression_guards_read(expr, name, reading)
    }

    fn nested_expressions_guard_use(
        &self,
        stmt: &crate::ir::Statement,
        name: &str,
        span: tcl_lexer::Span,
    ) -> bool {
        use crate::ir::Statement;
        use crate::tcl_expr_eval::{ConditionReading, FoldPolicy};
        use crate::var_refs::{VarReferenceScanner, VarScanOptions};
        let Some(registry) = self.registry.as_deref() else {
            return false;
        };
        let config = self.lexer_config();
        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: true,
                element_qualified: true,
                ..Default::default()
            },
            config,
        );
        let tokens = match stmt {
            Statement::Call {
                command,
                canonical_command,
                args,
                tokens,
                defs,
                ..
            } => {
                let lookup = canonical_command.as_deref().unwrap_or(command);
                let args_ref: Vec<&str> = args.iter().map(String::as_str).collect();
                let by_name = registry.arg_indices_for_role(
                    lookup,
                    &args_ref,
                    tcl_registry::ArgRole::VarRead,
                );
                if defs.iter().any(|place| place == name)
                    || by_name.into_iter().any(|idx| {
                        args.get(idx).is_some_and(|argument| {
                            scanner.canonical_name_braced(
                                argument,
                                tokens
                                    .as_ref()
                                    .is_some_and(|t| t.arg_is_braced_literal(idx)),
                            ) == name
                        })
                    })
                    || scanner.scan_word(command, registry).contains(name)
                    || args
                        .iter()
                        .any(|word| scanner.scan_word(word, registry).contains(name))
                {
                    return false;
                }
                tokens.as_ref()
            }
            Statement::AssignValue {
                name: target,
                name_braced,
                value,
                tokens,
                ..
            } => {
                if (!*name_braced && scanner.scan_word(target, registry).contains(name))
                    || scanner.scan_word(value, registry).contains(name)
                {
                    return false;
                }
                tokens.as_ref()
            }
            _ => return false,
        };
        let trusted =
            |head: &str| self.head_identities.resolve(head, span.start()).spec_name() == head;
        let reading = ConditionReading {
            registry,
            config,
            policy: FoldPolicy::from_registry(registry),
            trusted: &trusted,
        };
        let mut guarded = false;
        for (head, expr) in crate::ssa::nested_word_expressions(tokens, registry, config) {
            if !scanner.scan_expression(&expr, registry).contains(name) {
                continue;
            }
            if !trusted(&head) || !scanner.expression_guards_read(&expr, name, reading) {
                return false;
            }
            guarded = true;
        }
        guarded
    }

    /// W210 on `return $v` reads where `v`'s reaching version can be
    /// undefined on some executable path (phi-from-undef / `unset`-killed).
    /// Companion to [`Self::emit_read_before_set_diagnostics`]; see its
    /// trailing call site for why the def-use-chain pass cannot catch
    /// these (return values are terminator reads, not recorded uses).
    pub(super) fn emit_return_phi_undef_w210(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        ctx: &ReturnUndefCtx<'_>,
    ) {
        use crate::var_refs::{VarReferenceScanner, VarScanOptions};
        use std::fmt::Write as _;

        // `defined_vars` / `considered` are used directly here; the remaining
        // sets are consulted by `return_read_fires_w210` through `ctx`.
        let defined_vars = ctx.defined_vars;
        let considered = ctx.considered;

        let Some(registry) = self.registry.as_deref() else {
            return;
        };

        let maps = build_phi_undef_index(fu, considered, Some(registry), &ctx.supp.call_steps);
        let phi_idx = PhiUndefIndex {
            phi_def: &maps.phi_def,
            phi_block: &maps.phi_block,
            killed: &maps.killed,
            may_defs: &maps.may_defs,
        };
        // Every `return_read_fires_w210` call below traces the same phi graph
        // with the same context, so they share one memo (issue #2021).
        let mut memo = PhiUndefMemo::default();

        let mut scanner = VarReferenceScanner::with_config(
            VarScanOptions {
                include_var_read_roles: false,
                recurse_cmd_substitutions: true,
                include_reads_before_write: false,
                element_qualified: false,
            },
            self.lexer_config(),
        );

        let mut reported: FxHashSet<String> = ctx.already_reported.iter().cloned().collect();
        // Deterministic block order for stable diagnostics (by BlockId =
        // creation order; the analyser re-sorts diagnostics by span/code).
        let mut block_ids: Vec<crate::cfg::BlockId> = considered.iter().copied().collect();
        block_ids.sort_unstable();

        for bn in block_ids {
            let Some(cfg_block) = fu.cfg.blocks.get(&bn) else {
                continue;
            };
            let Some(crate::cfg::Terminator::Return {
                value,
                expr,
                braced,
                ..
            }) = &cfg_block.terminator
            else {
                continue;
            };
            let Some(span) = cfg_block
                .terminator
                .as_ref()
                .and_then(crate::cfg::Terminator::span)
                .map(|s| fu.abs_span(s))
            else {
                continue;
            };
            if span.is_empty() {
                continue;
            }
            let Some(ssa_block) = fu.ssa.blocks.get(&bn) else {
                continue;
            };

            // Collect the variable names read by the return value (word
            // substitutions + nested `[...]`) and any parsed expr. The
            // return value is a single already-extracted word, not a
            // script, so it scans in value-body mode.
            // A **braced** value is literal — `return {$y}` returns the two
            // characters `$y` and reads nothing — so it contributes no reads
            // at all (`UseClass::Quoted`).
            let mut reads: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            if let Some(v) = value.as_ref().filter(|_| !*braced) {
                reads.extend(scanner.scan_word(v, registry));
            }
            if let Some(e) = expr {
                reads.extend(scanner.scan_expression(e, registry));
            }

            for name in reads {
                if reported.contains(&name)
                    || self.expression_guards_use(None, cfg_block.terminator.as_ref(), &name, span)
                {
                    continue;
                }
                let ver = fu
                    .ssa
                    .var_symbol(&name)
                    .and_then(|s| ssa_block.exit_versions.get(&s))
                    .copied()
                    .unwrap_or(0);
                if !Self::return_read_fires_w210(fu, &name, ver, bn, &phi_idx, ctx, &mut memo) {
                    continue;
                }
                // The existence rung has the last word here too.
                let fact = fu
                    .ssa
                    .var_symbol(&name)
                    .map_or(FactView::Pending, |symbol| {
                        fu.existence(symbol, ExistencePoint::Exit(bn))
                    });
                if reportable(&fact).is_none() {
                    continue;
                }
                reported.insert(name.clone());
                let mut message = format!("Variable '{name}' is read before it is set");
                if let Some(similar) = undefined_var_suggestion(&name, defined_vars) {
                    let _ = write!(message, "; did you mean '{similar}'?");
                }
                self.result
                    .diagnostics
                    .push(crate::analyser::types::Diagnostic::new(
                        DiagCode::W210,
                        span,
                        message,
                        Severity::Warning,
                    ));
            }
        }
    }

    /// Decide whether a single `return`-value read of `(name, ver)` in block
    /// `bn` is a W210 phi-from-undef read: its reaching version must be able to
    /// reach an undef origin, and it must not be a parameter / scope alias /
    /// known-defined / qualified / suppressed name or lie in the region an
    /// existence guard proves it bound ([`crate::sccp::SccpResult::guarded`]).
    /// Version-0 reads are handled by the def-use `DefKind::Parameter`
    /// emitter, so they never fire here.
    fn return_read_fires_w210(
        fu: &crate::compilation_unit::FunctionUnit,
        name: &str,
        ver: crate::ssa::Version,
        bn: crate::cfg::BlockId,
        phi_idx: &PhiUndefIndex<'_>,
        ctx: &ReturnUndefCtx<'_>,
        memo: &mut PhiUndefMemo,
    ) -> bool {
        // Version-0 return reads are recorded in def_use, so the version-0
        // (`DefKind::Parameter`) emitter handles them with the full suppression
        // set — this pass only covers the phi-from-undef / `unset`-killed
        // (version > 0) cases, which def-use can't express.  Skipping ver 0
        // avoids double-firing. A write to a computed name — a caller-frame
        // `upvar` whose target the callee computes, too — may define any
        // local, so no `return` read is provably unset, as no statement read
        // is (`emit_read_before_set_diagnostics`; #2576).
        let binding_version = fu
            .ssa
            .var_symbol(name)
            .map_or(ver, |symbol| fu.ssa.binding_version(symbol, ver));
        if binding_version == 0 || ctx.unseen.may_write_by_name() {
            return false;
        }
        let undef_ctx = super::helpers::PhiUndefCtx {
            registry: ctx.registry,
            phi_def: phi_idx.phi_def,
            phi_block: phi_idx.phi_block,
            killed: phi_idx.killed,
            may_defs: phi_idx.may_defs,
            considered: ctx.considered,
            executable_edges: &fu.sccp.executable_edges,
            sccp: &fu.sccp,
            initial_global: ctx.initial_global,
            global_aliases: ctx.global_aliases,
            dialect: ctx.dialect,
            ssa: &fu.ssa,
            preserved: &fu.sccp.preserved,
            unseen: ctx.unseen,
        };
        if !phi_can_undef(name, ver, &undef_ctx, memo) {
            return false;
        }
        // A killed SSA version is concrete same-unit evidence that overrides
        // the conservative external-scope assumptions for `global`/`upvar`
        // aliases and qualified names.
        let known_killed = phi_idx.killed.contains(&(name.to_owned(), ver));
        if ctx.params.contains(name)
            || (ctx.scope_aliases.contains(name) && !known_killed)
            || ctx.extra_known_defined.contains(name)
            || (name.contains("::") && !known_killed)
            || ctx.supp.suppresses_read(&(name.to_owned(), ver))
            || (!known_killed && ctx.supp.written_by_dictionary_before(name, &fu.ssa, bn, -1))
            || ctx
                .supp
                .written_by_substitution_before(name, &fu.ssa, bn, -1)
        {
            return false;
        }
        // An after-loop `return` of a variable the loop body defines on every
        // iteration is not read-before-set (we assume a may-run loop runs,
        // matching C Tcl); the return block sits outside the loop body.
        if ctx
            .supp
            .after_loop_defined(&(name.to_string(), ver), fu.cfg.block_name(bn))
        {
            return false;
        }
        // An existence guard whose region holds the return proves the
        // variable defined here, unless the rung holds it unbound there
        // after the guard's test found it possibly bound.
        !fu.sccp.guarded(&fu.ssa, name, bn)
            || (reportable(&place_fact(fu, fu.cfg.block_name(bn), -1, name))
                == Some(Existence::Unbound)
                && guard_tested_possibly_bound(fu, name, bn))
    }

    /// I230 / I231 — constant branch / switch-arm condition.
    ///
    /// For every
    /// branch SCCP folded to a constant, when the *not-taken*
    /// target is also unreachable (i.e. SCCP confirmed only one
    /// path is feasible), emit an Info-level diagnostic so the
    /// LSP can highlight the dead arm.
    ///
    /// Code selection, by the branch's own target blocks:
    /// - a target named ``switch_…`` → I231 (switch-arm).
    /// - a target named ``if_…`` → I230 (constant if).
    /// - Otherwise → I230 with the generic
    ///   ``"Branch condition '...' is constant"`` message.
    ///
    /// A loop's own test decided true — the idiomatic `while 1` — is not
    /// reported; a loop's test is the branch whose false edge enters the
    /// block the loop leaves to.
    ///
    /// Severity is mapped to ``Hint`` because the
    /// [`Severity`] enum has no ``Info`` variant — ``Hint`` is
    /// the closest non-actionable level.
    pub(super) fn emit_constant_branch_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) {
        // The solver's decided branches — an existence query among them,
        // decided inside the fixed point.
        for branch in fu
            .sccp
            .constant_branches
            .iter()
            .filter(|branch| branch.kind == crate::sccp::BranchFactKind::Applied)
        {
            // A branch is dead when the not-taken target is
            // unreachable.  SCCP exposes
            // ``executable_blocks`` (the complement); a block
            // is unreachable iff it's in ``cfg.blocks`` but
            // NOT in ``executable_blocks``.
            if fu
                .cfg
                .block_id(&branch.not_taken_target)
                .is_some_and(|id| fu.sccp.executable_blocks.contains(&id))
            {
                continue;
            }
            // Locate the branch's terminator span.
            let Some(block) = fu.cfg.block_by_name(&branch.block) else {
                continue;
            };
            let Some(crate::cfg::Terminator::Branch {
                span: Some(span),
                false_target,
                ..
            }) = &block.terminator
            else {
                continue;
            };
            let span = fu.abs_span(*span);
            // A loop's own test is the branch that leaves the loop when false:
            // its false edge enters the block the loop leaves to
            // (`cfg.loop_nodes`), wherever the test sits. A decided `if` in the
            // loop's body, or right after the loop in the block it leaves to,
            // is no loop test, whatever its block's name.
            let is_loop = fu.cfg.loop_nodes.contains_key(false_target);

            // The lowering names a branch's own targets after the command
            // that built it (`if_then` / `if_next`, `switch_arm_body` /
            // `switch_next` / `switch_default`); the block the branch sits
            // in names whatever encloses it, so an `if` inside a switch arm
            // or at the switch's join is still an `if`.
            let targets = [
                branch.taken_target.as_str(),
                branch.not_taken_target.as_str(),
            ];
            let is_switch = targets.iter().any(|n| n.starts_with("switch_"));
            let is_if = targets.iter().any(|n| n.starts_with("if_"));
            // Suppress the idiomatic infinite loop `while 1 { … }`:
            // a constant-TRUE loop condition is intentional, not a bug (a
            // constant-FALSE loop still flags its unreachable body).
            if is_loop && branch.value {
                continue;
            }

            let (code, message) = if is_switch {
                let code = DiagCode::I231;
                let msg = if branch.value {
                    format!(
                        "Switch condition '{}' is always true here; \
                         subsequent switch arms are unreachable",
                        branch.condition,
                    )
                } else {
                    format!(
                        "Switch arm condition '{}' is always false; \
                         this arm is unreachable",
                        branch.condition,
                    )
                };
                (code, msg)
            } else if is_if {
                let msg = if branch.value {
                    format!(
                        "Condition '{}' is always true; \
                         the alternate branch is unreachable",
                        branch.condition,
                    )
                } else {
                    format!(
                        "Condition '{}' is always false; \
                         the consequent branch is unreachable",
                        branch.condition,
                    )
                };
                (DiagCode::I230, msg)
            } else if is_loop {
                // A loop's own test decided true was skipped above.
                let msg = format!(
                    "Loop condition '{}' is never true; the loop leaves at this test",
                    branch.condition,
                );
                (DiagCode::I230, msg)
            } else {
                let msg = format!(
                    "Branch condition '{}' is constant; one branch is unreachable",
                    branch.condition,
                );
                (DiagCode::I230, msg)
            };

            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    code,
                    span,
                    message,
                    // I230/I231 are observational (LSP `Information`).
                    Severity::Info,
                ));
        }
    }

    /// I230, I231 and the loop-termination verdicts from the unit's stored
    /// branch facts: the decided branches
    /// ([`Self::emit_constant_branch_diagnostics`]), the arms of an opaque
    /// `switch` no member of the subject runs
    /// ([`Self::emit_selected_arm_diagnostics`]), and each loop's header
    /// ([`Self::resolve_loop_terminations`]).
    pub(super) fn emit_branch_fact_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) {
        self.emit_constant_branch_diagnostics(fu);
        self.emit_selected_arm_diagnostics(fu);
        self.resolve_loop_terminations(fu);
    }

    /// Resolve each loop the walk examined that `fu` decides against the
    /// unit's branch fact at its condition span
    /// ([`crate::analyser::bounds_checks::LoopTerminationCandidate::resolve`]).
    /// A header false at entry is W240, one true at every test with no
    /// executable exit is W241, and either suppresses W242. A loop the unit
    /// holds and does not decide is read against what the unit knows of it
    /// ([`crate::analyser::bounds_checks::LoopTerminationCandidate::settle`]):
    /// what may write a variable over its passes ([`loop_writes`]) and the
    /// integer its counter starts at ([`loop_start_integer`]). It stays
    /// queued, as one the unit does not hold does, for another unit or for
    /// [`Self::flush_loop_terminations`].
    pub(super) fn resolve_loop_terminations(&mut self, fu: &crate::compilation_unit::FunctionUnit) {
        for mut candidate in std::mem::take(&mut self.loop_candidates) {
            if let Some(header) = header_fact(fu, candidate.condition_span) {
                self.result
                    .diagnostics
                    .extend(candidate.resolve(Some(header)));
                continue;
            }
            if let Some((end, node)) = held_loop(fu, candidate.condition_span) {
                let blocks = loop_blocks(fu, node.start, end);
                let module = &self.loop_unseen_writes;
                candidate.settle(
                    |var| loop_writes(fu, &blocks, var, module),
                    |var| loop_start_integer(fu, node, var),
                );
            }
            self.loop_candidates.push(candidate);
        }
    }

    /// Report every loop no unit decided as its text says: a constant-false
    /// literal, a constant-true one whose body never leaves the loop, a
    /// `for` counter that never terminates, or a counter nothing modifies.
    pub(in crate::analyser) fn flush_loop_terminations(&mut self) {
        for candidate in std::mem::take(&mut self.loop_candidates) {
            self.result.diagnostics.extend(candidate.resolve(None));
        }
    }

    /// I231 for each arm of an opaque `switch` the solver's selection never
    /// runs the body of — the `Selected` branch facts. The arms have no
    /// blocks of their own, so nothing is dropped and no reachability is
    /// applied: the statement stays one call, and only the pattern that can
    /// never be the one selected is reported, at its span.
    pub(super) fn emit_selected_arm_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) {
        for arm in fu
            .sccp
            .constant_branches
            .iter()
            .filter(|branch| branch.kind == crate::sccp::BranchFactKind::Selected)
        {
            let Some(span) = arm.span else {
                continue;
            };
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::I231,
                    fu.abs_span(span),
                    format!(
                        "{} arm '{}' is never selected; this arm is unreachable",
                        case_list_command(fu, arm),
                        arm.condition,
                    ),
                    // I230/I231 are observational (LSP `Information`).
                    Severity::Info,
                ));
        }
    }

    /// W126 — channel-argument validation.
    ///
    /// Walks every
    /// SSA-annotated `Call` statement for commands that declare
    /// `ArgRole::Channel` arguments; for each channel-position
    /// argument, checks the SSA type lattice to determine whether
    /// the value is genuinely a channel.  Two failure modes:
    ///
    /// - **`$var` reference** with `TypeKind::Known` and a non-channel
    ///   type, unless its value names a standard channel.
    /// - **String literal** that isn't `stdin` / `stdout` /
    ///   `stderr` and contains no substitutions — emits
    ///   "String literal 'X' used as channel argument".
    ///
    /// The standard channels (`stdin`, `stdout`, `stderr`) are
    /// always accepted.  Unknown / overdefined types skip the
    /// check (could be anything).
    pub(super) fn emit_channel_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        registry: &tcl_registry::CommandRegistry,
    ) {
        use crate::ir::Statement;
        use tcl_registry::ArgRole;

        let config = self.lexer_config();
        for block in fu.ssa.blocks.values() {
            for ssa_stmt in &block.statements {
                let Statement::Call {
                    command,
                    args,
                    span,
                    tokens,
                    ..
                } = &ssa_stmt.statement
                else {
                    continue;
                };
                let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
                let channel_indices =
                    registry.arg_indices_for_role(command, &arg_refs, ArgRole::Channel);
                if channel_indices.is_empty() {
                    continue;
                }
                for idx in channel_indices {
                    if idx >= args.len() {
                        continue;
                    }
                    let arg_text = &args[idx];
                    // Tight range: the channel argument word (`argv[0]` is the
                    // command name, so `args[idx]` is `argv[idx + 1]`), not the
                    // whole command. Falls back to the command span when the
                    // per-word tokens are unavailable.
                    let arg_span = tokens
                        .as_ref()
                        .and_then(|t| t.argv.get(idx + 1))
                        .map_or_else(|| fu.abs_span(*span), |&s| fu.abs_span(s));
                    // Extract bare var name from ``$var`` / ``${var}``.
                    // A composite or element word names no one scalar.
                    let var_name: Option<&str> = if arg_text.starts_with('$') {
                        let Some(extent) = tcl_lexer::whole_var_ref(arg_text, config)
                            .filter(|extent| extent.index.is_none())
                        else {
                            continue;
                        };
                        Some(extent.name_in(arg_text))
                    } else {
                        None
                    };

                    if let Some(name) = var_name {
                        let Some(sym) = fu.ssa.var_symbol(name) else {
                            continue;
                        };
                        let Some(&version) = ssa_stmt.uses.get(&sym) else {
                            continue;
                        };
                        let key: crate::ssa::ValueKey = (sym, version);
                        let Some(type_label) = non_channel_value_label(fu, key) else {
                            continue;
                        };
                        let message = format!(
                            "Variable '${name}' passed as channel to '{command}' \
                             has type {type_label}, not CHANNEL.",
                        );
                        self.result
                            .diagnostics
                            .push(crate::analyser::types::Diagnostic::new(
                                DiagCode::W126,
                                arg_span,
                                message,
                                Severity::Warning,
                            ));
                    } else {
                        // Literal — strip surrounding braces / quotes.
                        let literal = arg_text
                            .trim_matches('"')
                            .trim_start_matches('{')
                            .trim_end_matches('}');
                        if STANDARD_CHANNELS.contains(&literal) {
                            continue;
                        }
                        // Only warn for clearly-not-substituted literals.
                        if arg_text.contains('$') || arg_text.contains('[') {
                            continue;
                        }
                        let message = format!(
                            "String literal '{literal}' used as channel argument to \
                             '{command}' — expected a channel from open/socket/chan create.",
                        );
                        self.result
                            .diagnostics
                            .push(crate::analyser::types::Diagnostic::new(
                                DiagCode::W126,
                                arg_span,
                                message,
                                Severity::Warning,
                            ));
                    }
                }
            }
        }
    }

    /// W124 — invalid IP address literal.
    ///
    /// Walks every
    /// SSA-tracked constant string in the function's SCCP
    /// values; regex-searches for IPv4 dotted-quad and IPv6
    /// candidates and validates each.
    ///
    /// **Validation:**
    /// - **IPv4** — each octet must be 0..255; leading-zero
    ///   octets emit a Warning (interpreted as octal in some
    ///   contexts); over-255 octets emit an Error.  Patterns
    ///   preceded by ``/`` (CIDR / version-number context) are
    ///   skipped.
    /// - **IPv6** — parsed via [`std::net::Ipv6Addr`]; failure
    ///   emits an Error.
    ///
    /// Diagnostic anchors at the SSA def site (the assignment
    /// statement's span); seen-offsets dedup avoids duplicate
    /// emissions when multiple SSA versions share a def.
    /// **W233.** Division / modulo by a provably-zero divisor — raises
    /// "divide by zero" at runtime.  Delegates to the canonical
    /// interval-bounds analysis [`crate::interval_bounds::find_divide_by_zero`]
    /// (the single source of truth, shared with the interval-bounds index
    /// checks): a `/` or `%` whose divisor's interval — guard-narrowed at the
    /// use site and seeded from the SCCP lattice — is exactly `[0, 0]`, on the
    /// always-evaluated spine of an executable expression.
    ///
    /// (Verified against tclsh 8.4–9.0: integer `1/0` and `5%0` raise "divide
    /// by zero"; float division such as `1.0/0` yields `Inf` and does not
    /// error. The interval domain is integer, matching that boundary for the
    /// common cases.)
    pub(super) fn emit_w233_divide_by_zero(&mut self, fu: &crate::compilation_unit::FunctionUnit) {
        // The block set SCCP proved reachable; fall back to every SSA block
        // when SCCP produced nothing (e.g. a trivial function) so the check
        // still runs.
        let executable: HashSet<crate::cfg::BlockId> = if fu.sccp.executable_blocks.is_empty() {
            fu.ssa.blocks.keys().copied().collect()
        } else {
            fu.sccp.executable_blocks.clone()
        };
        for finding in crate::interval_bounds::find_divide_by_zero_with(
            &fu.cfg,
            &fu.ssa,
            (&fu.sccp, &fu.types),
            &executable,
            // The document's own numeral grammar: a divisor literal means what
            // this dialect says it means (`0755` is 493 up to 8.6, 755 from
            // 9.0), and this process analyses documents of several dialects.
            (
                crate::intervals::numbers_for_dialect(Some(self.profile)),
                tcl_lexer::LexerConfig::from_grammar(self.profile.grammar),
            ),
        ) {
            let span = fu.abs_span(finding.span);
            if span.is_empty() {
                continue;
            }
            let verb = if finding.op == "/" {
                "Division"
            } else {
                "Modulo"
            };
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    DiagCode::W233,
                    span,
                    format!(
                        "{verb} by a provably-zero divisor — raises 'divide by zero' at runtime."
                    ),
                    Severity::Warning,
                ));
        }
    }

    /// **W230 / W231 / W232 (dynamic).** Interval-driven out-of-range index
    /// detection for a `$var` index whose [`crate::intervals`] range — guard-
    /// narrowed at the use site — proves the access is wholly out of range
    /// against a statically-established container length.  Complements the
    /// syntactic bounds checks (literal index + literal container only); the
    /// two never double-fire because the syntactic checks back off on any
    /// `$var` index, and the proven-word re-run leaves a site reported here
    /// to this check ([`Self::interval_index_sites`]).  Restricted to
    /// SCCP-reachable blocks so a dynamic index in dead code does not warn.
    pub(super) fn emit_interval_bounds_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) {
        let executable: HashSet<crate::cfg::BlockId> = if fu.sccp.executable_blocks.is_empty() {
            fu.ssa.blocks.keys().copied().collect()
        } else {
            fu.sccp.executable_blocks.iter().copied().collect()
        };
        let findings = crate::interval_bounds::find_interval_bounds_with(
            &fu.cfg,
            &fu.ssa,
            (&fu.sccp, &fu.types),
            &executable,
            // The document's own character model, numeral grammar and `lset`
            // append boundary — dialect-derived facts, threaded rather than
            // ambient.
            self.bounds_release(),
            self.grammar(),
        );
        for f in findings {
            if f.span.is_empty() {
                continue;
            }
            let span = fu.abs_span(f.span);
            if f.code == DiagCode::W230 && self.list_bounds_shadowed(&f.command, span.start(), None)
            {
                continue;
            }
            let bound = if f.reason == "negative" {
                "below 0".to_string()
            } else {
                format!("past the end ({})", f.length)
            };
            let rng = if f.reason == "negative" {
                "negative".to_string()
            } else if f.index_interval.lo == f.index_interval.hi {
                format!("is {}", f.index_interval.lo.unwrap_or(0))
            } else {
                let lo = f
                    .index_interval
                    .lo
                    .map_or("-inf".to_string(), |l| l.to_string());
                let hi = f
                    .index_interval
                    .hi
                    .map_or("+inf".to_string(), |h| h.to_string());
                format!("is in [{lo}, {hi}]")
            };
            let outcome = if f.code == DiagCode::W231 {
                "raises 'index out of range' at runtime"
            } else {
                "silently returns the empty string"
            };
            self.interval_index_sites
                .insert((f.code, span, f.index_var.clone()));
            self.result
                .diagnostics
                .push(crate::analyser::types::Diagnostic::new(
                    f.code,
                    span,
                    format!(
                        "{}: index ${} {rng}, {bound} \u{2014} {outcome}.",
                        f.command, f.index_var
                    ),
                    Severity::Warning,
                ));
        }
    }

    pub(super) fn emit_invalid_ip_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
    ) {
        use crate::analyses::{ConstValue, LatticeValue};
        use std::net::Ipv6Addr;
        use std::str::FromStr;

        let mut seen_offsets: FxHashSet<u32> = FxHashSet::default();
        for (key, lv) in &fu.sccp.values {
            let Some(text) = (match lv {
                LatticeValue::Const(ConstValue::String(s)) => Some(s.as_str()),
                _ => None,
            }) else {
                continue;
            };

            // IPv4 candidates.
            for quad in find_dotted_quads(text, 4) {
                let bytes = text.as_bytes();
                if quad.start > 0 && bytes[quad.start - 1] == b'/' {
                    continue;
                }
                // Skip OID-like patterns: the matched quad is a slice of a
                // longer dotted-digit chain (LDAP/SNMP OIDs like
                // ``1.3.6.1.4.1.4203.1.11.3``).  Detect a ``digit.<quad>``
                // before or a ``<quad>.digit`` after.
                let before_dot_digit = quad.start >= 2
                    && bytes[quad.start - 1] == b'.'
                    && bytes[quad.start - 2].is_ascii_digit();
                let after_dot_digit = quad.end + 1 < bytes.len()
                    && bytes[quad.end] == b'.'
                    && bytes[quad.end + 1].is_ascii_digit();
                if before_dot_digit || after_dot_digit {
                    continue;
                }
                let octets = quad.octets;
                let mut diag: Option<(String, Severity)> = None;
                for (i, octet) in octets.iter().enumerate() {
                    let v: u32 = octet.parse().unwrap_or(0);
                    if v > 255 {
                        diag = Some((
                            format!(
                                "IPv4 octet {} ({}) exceeds 255 — this is not a valid IP address.",
                                i + 1,
                                octet,
                            ),
                            Severity::Error,
                        ));
                        break;
                    }
                    if octet.len() > 1
                        && octet.starts_with('0')
                        && octet.bytes().all(|b| (b'0'..=b'7').contains(&b))
                    {
                        diag = Some((
                            format!(
                                "IPv4 octet {} ({}) has a leading zero — may be interpreted as octal in some contexts.",
                                i + 1,
                                octet,
                            ),
                            Severity::Warning,
                        ));
                        break;
                    }
                }
                if let Some((msg, sev)) = diag {
                    let literal = &text[quad.start..quad.end];
                    self.emit_ip_diag_at_def(fu, *key, &msg, sev, Some(literal), &mut seen_offsets);
                    break;
                }
            }

            // IPv6 candidates.
            for candidate in find_ipv6_candidates(text) {
                if Ipv6Addr::from_str(candidate).is_err() {
                    let msg = format!("Invalid IPv6 address '{candidate}'.");
                    self.emit_ip_diag_at_def(
                        fu,
                        *key,
                        &msg,
                        Severity::Error,
                        Some(candidate),
                        &mut seen_offsets,
                    );
                    break;
                }
            }
        }
    }

    /// Helper for [`Self::emit_invalid_ip_diagnostics`].
    ///
    /// Anchors on the offending IP `literal` within the def statement when
    /// it appears verbatim in the source (with non-address bytes on both
    /// sides), falling back to the whole statement span when the constant
    /// was folded from parts the source never spells out.
    fn emit_ip_diag_at_def(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        key: crate::ssa::ValueKey,
        message: &str,
        severity: Severity,
        literal: Option<&str>,
        seen_offsets: &mut FxHashSet<u32>,
    ) {
        let (sym, version) = key;
        let var_name = fu.ssa.var_name(sym);
        let Some(chain) = fu.def_use.chain_for(var_name, version) else {
            return;
        };
        let Some(block) = fu.cfg.block_by_name(&chain.definition.block) else {
            return;
        };
        let Ok(idx) = usize::try_from(chain.definition.statement_index) else {
            return;
        };
        let Some(stmt) = block.statements.get(idx) else {
            return;
        };
        let stmt_span = fu.abs_span(stmt.span());
        if stmt_span.is_empty() {
            return;
        }
        if !seen_offsets.insert(stmt_span.start()) {
            return;
        }
        // Tight anchor: the literal's own bytes inside the statement, when
        // the source spells it out directly.
        let span = literal
            .and_then(|lit| {
                let slice = source_slice(&self.source, stmt_span)?;
                let is_addr_byte = |b: u8| b.is_ascii_hexdigit() || b == b'.' || b == b':';
                let mut from = 0;
                while let Some(off) = slice[from..].find(lit) {
                    let start = from + off;
                    let end = start + lit.len();
                    let left_ok = start == 0 || !is_addr_byte(slice.as_bytes()[start - 1]);
                    let right_ok = end >= slice.len() || !is_addr_byte(slice.as_bytes()[end]);
                    if left_ok && right_ok {
                        return Some(tcl_lexer::Span::new(
                            stmt_span.start() + u32::try_from(start).ok()?,
                            stmt_span.start() + u32::try_from(end).ok()?,
                        ));
                    }
                    from = start + 1;
                }
                None
            })
            .unwrap_or(stmt_span);
        self.result
            .diagnostics
            .push(crate::analyser::types::Diagnostic::new(
                DiagCode::W124,
                span,
                message.to_string(),
                severity,
            ));
    }

    /// IRULE4005 — racy ``static::`` cross-event flow.
    ///
    /// Walks every
    /// SSA statement in `fu` and emits IRULE4005 for any
    /// non-``unset`` def of a name in `racy_vars`.
    /// `racy_vars` comes from
    /// [`crate::connection_scope::ConnectionScope::racy_static_defs`]
    /// — built once per `CompilationUnit` and shared by every
    /// ``::when::*`` proc except `RULE_INIT`.
    pub(super) fn emit_racy_static_diagnostics(
        &mut self,
        fu: &crate::compilation_unit::FunctionUnit,
        racy_vars: &HashSet<String>,
    ) {
        if self.disabled_diagnostics.contains("IRULE4005") {
            return;
        }
        let mut emitted_spans: FxHashSet<u32> = FxHashSet::default();
        for block in fu.ssa.blocks.values() {
            for stmt in &block.statements {
                // An unbind is no write (`Traits::DESTROYS_VARIABLE`).
                if let crate::ir::Statement::Call { command, .. } = &stmt.statement
                    && destroys_variable(self.registry.as_deref(), command)
                {
                    continue;
                }
                for &sym in stmt.defs.keys() {
                    let name = fu.ssa.var_name(sym);
                    if !racy_vars.contains(name) {
                        continue;
                    }
                    let span = fu.abs_span(stmt.statement.span());
                    if span.is_empty() || !emitted_spans.insert(span.start()) {
                        continue;
                    }
                    let message = format!(
                        "Potential race: '{name}' is written outside RULE_INIT and read in \
                         another event. static:: variables persist across all connections on \
                         the same virtual server; concurrent writes can produce unpredictable \
                         results."
                    );
                    self.result
                        .diagnostics
                        .push(crate::analyser::types::Diagnostic::new(
                            DiagCode::Irule4005,
                            span,
                            message,
                            Severity::Warning,
                        ));
                }
            }
        }
    }
}

/// Collect the bracketed text of every `[…]` command-substitution node in
/// an `expr` AST (recursing operands but stopping at the substitution
/// boundary). Used to recover
/// variable reads hidden inside `if`/`while` conditions and `expr` values.
fn collect_expr_command_texts(node: &ExprNode, out: &mut Vec<String>) {
    // Entry point: the top of an expression tree is nesting depth 0 (the
    // recursion cap lives in [`collect_expr_command_texts_at`]).
    collect_expr_command_texts_at(node, out, 0);
}

fn collect_expr_command_texts_at(node: &ExprNode, out: &mut Vec<String>, depth: u32) {
    // Native-stack safety net: walks the `ExprNode` tree, one native frame
    // per level. Past the cap, stop descending — a collector
    // that returns the command texts gathered so far is the safe fallback
    // (substitutions buried deeper than the cap are not collected; never a
    // crash).
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    match node {
        ExprNode::Command { text, .. } => out.push(text.clone()),
        ExprNode::Binary { left, right, .. } => {
            collect_expr_command_texts_at(left, out, depth + 1);
            collect_expr_command_texts_at(right, out, depth + 1);
        }
        ExprNode::Unary { operand, .. } => collect_expr_command_texts_at(operand, out, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            collect_expr_command_texts_at(condition, out, depth + 1);
            collect_expr_command_texts_at(true_branch, out, depth + 1);
            collect_expr_command_texts_at(false_branch, out, depth + 1);
        }
        ExprNode::Call { args, .. } => {
            for arg in args {
                collect_expr_command_texts_at(arg, out, depth + 1);
            }
        }
        ExprNode::Literal { .. }
        | ExprNode::String { .. }
        | ExprNode::CompiledWord { .. }
        | ExprNode::Var { .. }
        | ExprNode::Raw { .. } => {}
    }
}

/// Find every IPv6 *candidate* substring — `\b[hex]{1,4}(:[hex]{0,4}){2,7}\b`
/// — in `text` (the caller validates each via `Ipv6Addr::from_str`).
/// Replaces the regex; each candidate begins at a word boundary, has a
/// 1-4 hex-digit first group, 2-7 following `:`-groups (each 0-4 hex),
/// and ends on a hex digit at a trailing word boundary.
pub(super) fn find_ipv6_candidates(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let boundary_before = i == 0 || !is_word_byte(bytes[i - 1]);
        if boundary_before
            && bytes[i].is_ascii_hexdigit()
            && let Some(end) = match_ipv6_candidate(bytes, i)
        {
            out.push(&text[i..end]);
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// Read up to `max` contiguous hex-digit bytes from `start`, returning
/// the count.
fn hex_run_len(bytes: &[u8], start: usize, max: usize) -> usize {
    let mut k = 0;
    while k < max && start + k < bytes.len() && bytes[start + k].is_ascii_hexdigit() {
        k += 1;
    }
    k
}

/// Match an IPv6 candidate starting at `start`, returning the end offset
/// of the longest `hex(:hex?){2,7}` run that ends on a hex digit and is
/// followed by a word boundary, or `None`.
fn match_ipv6_candidate(bytes: &[u8], start: usize) -> Option<usize> {
    let first = hex_run_len(bytes, start, 4);
    if first == 0 {
        return None;
    }
    let mut pos = start + first;
    let mut groups = 0usize;
    let mut best: Option<usize> = None;
    while groups < 7 && bytes.get(pos) == Some(&b':') {
        let after_colon = pos + 1;
        let h = hex_run_len(bytes, after_colon, 4);
        pos = after_colon + h;
        groups += 1;
        // A valid `\b`-terminated end: ≥2 groups, ends on a hex digit,
        // and is followed by a non-word byte (or end of input).
        if groups >= 2 && h >= 1 && (pos >= bytes.len() || !is_word_byte(bytes[pos])) {
            best = Some(pos);
        }
    }
    best
}

/// The names some version of which a call to a command the module cannot see
/// holds where it runs: that code may read the name at any version it holds
/// there, so such a name is never unused.
fn names_observed_by_unseen_calls(fu: &crate::compilation_unit::FunctionUnit) -> HashSet<&str> {
    fu.def_use
        .chains
        .keys()
        .filter(|(name, held)| fu.ssa.name_is_observed_by_unseen_call(name, *held))
        .map(|(name, _)| name.as_str())
        .collect()
}

/// The suggestion name for an undefined-variable "; did you mean 'X'?"
/// suffix (W210): a case-insensitive twin among `defined_vars` wins at
/// any edit distance ([`find_case_mismatch`] — the established W210/W211/
/// W220 behaviour), otherwise the closest *other* defined name within
/// the length-scaled edit budget ([`crate::text::scaled_max_distance`],
/// so a short typo can't fish an unrelated short name). `None` when
/// nothing is close — the message then stays suffix-free.
fn undefined_var_suggestion<'a>(
    variable: &str,
    defined_vars: &'a HashSet<String>,
) -> Option<&'a str> {
    if let Some(similar) = find_case_mismatch(variable, defined_vars) {
        return Some(similar);
    }
    // The read variable can itself appear in `defined_vars` when it is
    // assigned later in the function (`puts $x; set x 1`) — never
    // suggest the typo as its own correction.
    crate::text::suggest_similar(
        variable,
        defined_vars
            .iter()
            .map(String::as_str)
            .filter(|name| *name != variable),
        1,
        crate::text::scaled_max_distance_strict(variable),
    )
    .first()
    .copied()
}

/// Find a defined variable that differs from `variable` only in case.
/// Returns the lexicographically smallest other-cased variant —
/// deterministic across runs.
fn find_case_mismatch<'a>(variable: &str, defined_vars: &'a HashSet<String>) -> Option<&'a str> {
    let lower = variable.to_lowercase();
    let mut matches: Vec<&str> = defined_vars
        .iter()
        .filter(|n| n.as_str() != variable && n.to_lowercase() == lower)
        .map(String::as_str)
        .collect();
    matches.sort_unstable();
    matches.into_iter().next()
}

/// True when `stmt` is a `Statement::Barrier` whose body-role argument (an
/// opaque script run in a separate context — `interp eval PATH { ... }`)
/// binds `var`.
///
/// Such a body is never flattened into this function's CFG (its target
/// interpreter is unknowable to static analysis), so its whole script text is
/// scanned as one statement's value: a `$var` read and the body's own `set
/// var` collapse onto the same `Statement::Barrier`, and the version-0
/// def-use chain then shows a read with no visible definition. Recovering the
/// body's own bindings here is the only place that write is visible, so a
/// plain write-then-read *inside* the body doesn't false-fire W210.
/// Deliberately conservative — it suppresses whenever the body binds the
/// name, a false-negative direction (a genuine read-before-set entirely
/// within the opaque body is unreported either way, and the outer
/// interpreter-handle vs. inner-local name clash drops that outer read too),
/// never a new false positive.
///
/// [`crate::script_binds::script_binds_name`] answers what "binds" means, for
/// Whether a statement is one the lowering synthesised to carry a variable
/// effect rather than one the user wrote.
///
/// It has no argv of its own, so no diagnostic can be anchored to a word in
/// it, and its span is the whole construct it stands for.
fn statement_is_synthetic_effect(stmt: &crate::ir::Statement) -> bool {
    stmt.synthetic_marker().is_some()
}

/// this pass and for the `Statement::Call` twin in [`crate::ssa`] alike.
fn barrier_body_locally_sets(
    stmt: Option<&crate::ir::Statement>,
    var: &str,
    registry: Option<&tcl_registry::CommandRegistry>,
    config: tcl_lexer::LexerConfig,
    (realm, offset): (&crate::realm::CommandBindingRealm, u32),
) -> bool {
    use crate::ir::Statement;
    let (Some(stmt), Some(registry)) = (stmt, registry) else {
        return false;
    };
    let (command, args, ownership) = match stmt {
        Statement::Barrier {
            command,
            args,
            tokens,
            ..
        } => {
            if tokens.as_ref().is_some_and(|tokens| {
                case_action_binds_name(
                    realm.resolve(command, offset).spec_name(),
                    args,
                    tokens,
                    var,
                    registry,
                    config,
                )
            }) {
                return true;
            }
            (
                command.as_str(),
                args,
                crate::script_binds::Ownership::BindingsOrNameReads,
            )
        }
        Statement::Call { command, args, .. } => {
            let resolved = realm.resolve(command, offset).spec_name();
            if !registry
                .get(resolved)
                .and_then(|spec| spec.defines_symbol)
                .is_some_and(|symbol| {
                    symbol.kind == tcl_registry::symbol_def::DefinedSymbolKind::Test
                })
            {
                return false;
            }
            (resolved, args, crate::script_binds::Ownership::Bindings)
        }
        _ => return false,
    };
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    registry
        .arg_indices_for_role(command, &arg_strs, tcl_registry::ArgRole::Body)
        .into_iter()
        .filter_map(|idx| args.get(idx))
        .any(|body_text| {
            crate::script_binds::script_binds_name(body_text, var, ownership, registry, config)
        })
}

/// A selected case action sees its captured values. Substitutions in the
/// command's arguments still run before those variables are bound.
fn case_action_binds_name(
    command: &str,
    args: &[String],
    tokens: &crate::ir::CommandTokens,
    var: &str,
    registry: &tcl_registry::CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> bool {
    if tokens
        .expand_word
        .as_ref()
        .is_some_and(|words| words.iter().any(|&expanded| expanded))
    {
        return false;
    }
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let Some(bindings) = registry.case_action_bindings(command, &words) else {
        return false;
    };
    if !bindings.into_iter().any(|index| {
        words.get(index).is_some_and(|&target| {
            target == var
                && !crate::ssa::is_dynamic_write_target(target, tokens.arg_is_braced_literal(index))
        })
    }) {
        return false;
    }
    let mut scanner = crate::var_refs::VarReferenceScanner::with_config(
        crate::var_refs::VarScanOptions {
            element_qualified: true,
            ..crate::var_refs::VarScanOptions::default()
        },
        config,
    );
    !words.iter().enumerate().any(|(index, word)| {
        // A command substitution can read a name indirectly.
        !tokens.arg_is_braced_literal(index)
            && (word.contains('[') || scanner.scan_word(word, registry).contains(var))
    })
}

/// Variables this statement queries *only for
/// existence* (`info exists X` / `array exists X`, whether a bare call
/// or a `[...]` command substitution inside an assignment / argument), and
/// the targets a destroyer nested in its words unbinds (`puts [unset X]`),
/// which the lowering records as reads of what they observe. Such a
/// reference is not a value read, so it must not raise W210.
fn existence_query_vars(
    stmt: &crate::ir::Statement,
    registry: Option<&tcl_registry::CommandRegistry>,
    config: tcl_lexer::LexerConfig,
) -> Vec<String> {
    use crate::ir::Statement;
    let mut out = Vec::new();
    let registry = match registry {
        Some(registry) => registry,
        None => tcl_registry::default_registry(),
    };
    // Bare-call form, resolved by the registry's typed operation rather than
    // command spelling so rooted calls use the same path.
    if let Statement::Call { command, args, .. } = stmt {
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        if let Some(resolved) =
            registry.resolve_invocation(command, &arg_refs, registry.own_surface_query())
            && matches!(
                resolved.semantics.operation,
                tcl_registry::SemanticOperationId::Intrinsic(
                    tcl_registry::IntrinsicId::InfoExists | tcl_registry::IntrinsicId::ArrayExists
                )
            )
            && let Some(v) = args.get(1)
        {
            out.push(v.clone());
        }
    }
    // Command-substitution form: `set y [info exists X]`,
    // `puts [array exists X]`, etc.
    let texts: &[String] = match stmt {
        Statement::AssignValue { value, .. } => std::slice::from_ref(value),
        Statement::Call { args, .. } => args,
        _ => &[],
    };
    for t in texts {
        if let Some((v, _kind)) = crate::existence_query::in_text(t, registry, config) {
            out.push(v);
        }
    }
    let embedded =
        crate::ir_helpers::evaluated_command_substitutions_with_heads(stmt, registry, None);
    for words in embedded.all_commands() {
        out.extend(crate::ir_helpers::destroyed_variables(words, registry));
    }
    out
}

/// True when a read of `var` is the word of an existence query in the
/// statement itself (`info exists var`), which W210 never reports. A query
/// under a computed key (`info exists a($k)`) reads its array, unless the key
/// itself reads that name (#2268).
fn is_existence_query_word(
    stmt_opt: Option<&crate::ir::Statement>,
    var: &str,
    registry: Option<&tcl_registry::CommandRegistry>,
    config: tcl_lexer::LexerConfig,
) -> bool {
    let registry = registry.unwrap_or_else(|| tcl_registry::default_registry());
    stmt_opt.is_some_and(|stmt| {
        existence_query_vars(stmt, Some(registry), config)
            .iter()
            .any(|q| {
                q == var || crate::ir_helpers::existence_query_key_array(q, registry) == Some(var)
            })
    })
}

/// Whether the statement at `site` may define `name`: a whole-array or
/// computed-key write fans a may-definition to every element the function
/// names, and reads each one's prior version for liveness alone.
fn may_define_at(
    fu: &crate::compilation_unit::FunctionUnit,
    site: &crate::def_use::UseSite,
    name: &str,
) -> bool {
    let (Some(block), Some(symbol), Ok(index)) = (
        fu.cfg.block_id(&site.block),
        fu.ssa.var_symbol(name),
        usize::try_from(site.statement_index),
    ) else {
        return false;
    };
    fu.ssa
        .blocks
        .get(&block)
        .and_then(|block| block.statements.get(index))
        .is_some_and(|statement| statement.may_defs.contains(&symbol))
}

fn unbound_element_base<'a>(
    fu: &crate::compilation_unit::FunctionUnit,
    name: &'a str,
    version: crate::ssa::Version,
) -> Option<&'a str> {
    if version == 0 {
        return None;
    }
    let (base, _) = crate::naming::split_element_ref(name)?;
    let symbol = fu.ssa.var_symbol(name)?;
    (fu.existence(symbol, ExistencePoint::Version(version))
        == FactView::Domain(DomainFact::Existence(Existence::Unbound)))
    .then_some(base)
}

fn array_base_may_be_defined(
    fu: &crate::compilation_unit::FunctionUnit,
    name: &str,
    params: &HashSet<&str>,
    ctx: &ReadBeforeSetCtx<'_>,
    killed: bool,
) -> bool {
    let Some((base, _)) = name.split_once('(') else {
        return false;
    };
    params.contains(base)
        || (!killed && ctx.scope_aliases.contains(base))
        || ctx.extra_known_defined.contains(base)
        || ctx.supp.suppresses(base)
        || fu.ssa.var_symbol(base).is_some_and(|symbol| {
            fu.def_use
                .chains
                .keys()
                .any(|(name, version)| name == base && *version > 0)
                || fu.ssa.blocks.values().any(|block| {
                    block
                        .statements
                        .iter()
                        .any(|statement| statement.defs.contains_key(&symbol))
                })
        })
}

/// The arrays of a function whose elements an `array default` may supply
/// ([`arrays_with_possible_defaults`]), found on first use.
struct ArrayDefaults<'a> {
    fu: &'a crate::compilation_unit::FunctionUnit,
    registry: Option<std::sync::Arc<tcl_registry::CommandRegistry>>,
    names: std::cell::OnceCell<Option<HashSet<String>>>,
}

impl<'a> ArrayDefaults<'a> {
    fn new(
        fu: &'a crate::compilation_unit::FunctionUnit,
        registry: Option<std::sync::Arc<tcl_registry::CommandRegistry>>,
    ) -> Self {
        Self {
            fu,
            registry,
            names: std::cell::OnceCell::new(),
        }
    }

    /// Whether no `array default` can supply an element of `base`.
    fn none_for(&self, base: &str) -> bool {
        self.names
            .get_or_init(|| arrays_with_possible_defaults(self.fu, self.registry.as_deref()))
            .as_ref()
            .is_some_and(|names| !names.contains(base))
    }

    /// Whether `var` is a literal element
    /// ([`crate::existence_query::ElementKey::Literal`]) of an array no
    /// `array default` can fill. An SSA name holding `$`, `[` or `\` (from a
    /// braced word) classifies as no literal key, so it stays exempt.
    fn literal_element(&self, var: &str) -> bool {
        matches!(
            crate::existence_query::element_key(var),
            Some(crate::existence_query::ElementKey::Literal { array, .. }) if self.none_for(array)
        )
    }
}

/// Arrays whose absent elements may have a fallback. An unnameable target
/// widens the answer to every array in the frame.
fn arrays_with_possible_defaults(
    fu: &crate::compilation_unit::FunctionUnit,
    registry: Option<&tcl_registry::CommandRegistry>,
) -> Option<HashSet<String>> {
    use tcl_registry::{InvocationWord, InvocationWords, Traits};

    let registry = registry.unwrap_or_else(|| tcl_registry::default_registry());
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let mut defaults = HashSet::new();
    let mut record = |words: InvocationWords<'_>| {
        if registry
            .resolve_structured_invocation(words, registry.own_surface_query())
            .resolved()
            .is_some_and(|invocation| {
                invocation
                    .semantics
                    .traits
                    .contains(Traits::CONFIGURES_ARRAY_DEFAULT)
            })
        {
            let writes = registry.variable_write_projection(words);
            if writes.opaque_variable_frame {
                return None;
            }
            defaults.extend(writes.literal_names);
        }
        Some(())
    };
    for stmt in fu.cfg.blocks.values().flat_map(|block| &block.statements) {
        if let Some(args) = statement_invocation_words(stmt, config) {
            let args: Vec<_> = args
                .iter()
                .map(crate::registry_invocation::EffectiveInvocationWord::as_registry_word)
                .collect();
            let head = InvocationWord::Literal(stmt.canonical_command_or_source());
            record(InvocationWords::structured(head, &args))?;
        }
        let nested = crate::ir_helpers::evaluated_command_substitutions(stmt, registry);
        for command in nested.all_commands() {
            if let Some((head, args)) = command.split_first() {
                let args: Vec<_> = args
                    .iter()
                    .map(crate::ir_helpers::CommandWord::invocation_word)
                    .collect();
                record(InvocationWords::structured(head.invocation_word(), &args))?;
            }
        }
    }
    Some(defaults)
}

/// A whole-array read fans out to known elements for liveness. An explicit
/// element reference in the same statement is still a read of that element.
fn reads_only_array_base(
    stmt: Option<&crate::ir::Statement>,
    element: &str,
    registry: Option<&tcl_registry::CommandRegistry>,
    config: tcl_lexer::LexerConfig,
) -> bool {
    let (Some(stmt), Some((base, _))) = (stmt, crate::naming::split_element_ref(element)) else {
        return false;
    };
    let registry = registry.unwrap_or_else(|| tcl_registry::default_registry());
    let mut scanner = crate::var_refs::VarReferenceScanner::with_config(
        crate::var_refs::VarScanOptions {
            include_var_read_roles: true,
            element_qualified: true,
            ..Default::default()
        },
        config,
    );
    let reads = crate::ssa::uses_of_classified(stmt, &mut scanner, registry);
    reads.iter().any(|(name, _)| name == base) && !reads.iter().any(|(name, _)| name == element)
}

fn statement_invocation_words(
    stmt: &crate::ir::Statement,
    config: tcl_lexer::LexerConfig,
) -> Option<Vec<crate::registry_invocation::EffectiveInvocationWord>> {
    let crate::ir::Statement::Call {
        tokens: Some(tokens),
        ..
    } = stmt
    else {
        return None;
    };
    Some(crate::registry_invocation::effective_command_arguments(
        tokens,
        config.escapes,
        tcl_syntax::word_rules::WordValueRules::from_config(&config),
    ))
}

fn absent_read_policy(
    command: &str,
    args: &[tcl_registry::InvocationWord<'_>],
    name: &str,
    registry: &tcl_registry::CommandRegistry,
) -> Option<bool> {
    use tcl_registry::{ArgRole, InvocationWord, InvocationWords, Traits};

    let words = InvocationWords::structured(InvocationWord::Literal(command), args);
    let indices =
        registry.arg_indices_for_role_words(command, words.arguments(), ArgRole::VarRead)?;
    if !indices
        .into_iter()
        .any(|index| words.arguments().literal_at(index) == Some(name))
    {
        return None;
    }
    let invocation = registry
        .resolve_structured_invocation(words, registry.own_surface_query())
        .resolved()?;
    Some(
        invocation
            .semantics
            .traits
            .contains(Traits::TOLERATES_ABSENT_VAR_READ),
    )
}

fn statement_substitutes_name(
    stmt: &crate::ir::Statement,
    name: &str,
    registry: &tcl_registry::CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> bool {
    let mut scanner = crate::var_refs::VarReferenceScanner::with_config(
        crate::var_refs::VarScanOptions {
            element_qualified: true,
            ..Default::default()
        },
        config,
    );
    crate::ssa::uses_of_classified(stmt, &mut scanner, registry)
        .into_iter()
        .any(|(var, class)| var == name && class == crate::ssa::UseClass::Substituted)
}

/// True when a read of `var` at this use-site statement is in fact a safe
/// self-initialisation, not a read-before-set: a `safe_on_uninit` call (e.g.
/// `lappend`/`dict set`/`append`) that defines `var`, or an `incr` of its own
/// target (which initialises an unset var to 0 in Tcl 8.5+).
fn use_site_safe_initialises(stmt: Option<&crate::ir::Statement>, var: &str) -> bool {
    use crate::ir::Statement;
    match stmt {
        Some(Statement::Call {
            safe_on_uninit,
            defs,
            ..
        }) => *safe_on_uninit && defs.iter().any(|d| d == var),
        Some(Statement::Incr {
            name,
            safe_on_uninit,
            ..
        }) => *safe_on_uninit && crate::naming::normalise_var_name(name) == var,
        _ => false,
    }
}

/// Whether `var`'s use at `stmt` is the read of a cell update embedded in the
/// words of a host `Call` (`puts [incr n]`, `lappend l [append s y]`): the CFG
/// builder merges the embedded update's read and write into the host call, so
/// the store feeding it stays live (#2050). A non-`Call` host carries them on
/// the definition point of its word effects instead (`<word-effects>`), which
/// [`statement_is_synthetic_effect`] already exempts; this is the host-`Call`
/// half of the same exemption. Lowering flags every call whose own named
/// reads overlap its definitions `reads_own_defs`, so the overlap on an
/// unflagged call is the embedded scan's. The scan recovers every `[…]` in
/// the words, braced ones included (a `proc` body, a `catch` script), so the
/// read may not run here: like a quoted mention it keeps liveness
/// conservative and is never a read *before set*.
fn embedded_cell_update_read(stmt: Option<&crate::ir::Statement>, var: &str) -> bool {
    matches!(
        stmt,
        Some(crate::ir::Statement::Call {
            reads,
            defs,
            reads_own_defs: false,
            ..
        }) if reads.iter().any(|r| r == var) && defs.iter().any(|d| d == var)
    )
}

/// The namespace of a fully-qualified name: everything up to the last `::`,
/// or `::` for a top-level name.
fn namespace_of(qualified_name: &str) -> String {
    match qualified_name.rsplit_once("::") {
        Some((ns, _)) if !ns.is_empty() => ns.to_string(),
        _ => "::".to_string(),
    }
}

/// Compute W213's diagnostic span and quick fix for an `unset` of a
/// possibly-missing `var`.
///
/// The span narrows to the offending variable's own word (so `unset a b c`
/// squiggles just the missing name), falling back to the whole-command `span`
/// when the tokens aren't available or the name can't be located. The fix
/// inserts ` -nocomplain` immediately after the `unset` command word — a
/// zero-width insertion — turning `unset x` into `unset -nocomplain x`.
fn w213_span_and_fix(
    fu: &crate::compilation_unit::FunctionUnit,
    tokens: Option<&crate::ir::CommandTokens>,
    var: &str,
    span: tcl_lexer::Span,
) -> (tcl_lexer::Span, Vec<super::types::CodeFix>) {
    let Some(toks) = tokens else {
        return (span, Vec::new());
    };
    // Narrow to the argument word whose text is this variable (argv[0] is the
    // `unset` command word, so the names start at index 1).
    let diag_span = toks
        .argv_texts
        .iter()
        .zip(&toks.argv)
        .skip(1)
        .find(|(text, _)| text.as_str() == var)
        .map_or(span, |(_, &word)| fu.abs_span(word));
    // Insert ` -nocomplain` right after the `unset` word.
    let fixes = toks.argv.first().map_or_else(Vec::new, |&cmd_word| {
        let at = fu.abs_span(cmd_word).end();
        vec![super::types::CodeFix {
            span: tcl_lexer::Span::new(at, at),
            new_text: " -nocomplain".to_string(),
            description: "Add '-nocomplain' to unset".to_string(),
            // W213: `-nocomplain` stops `unset` raising on a missing variable.
            // Suppressing that error is the point of the fix, and a program
            // relying on it (a `catch`ed probe) observes the change.
            safety: crate::irules_checks::FixSafety::BehaviourHardening,
        }]
    });
    (diag_span, fixes)
}

/// Return ``true`` when ``body`` contains a ``$param`` /
/// ``${param}`` substitution.  Used as a fallback by the W214
/// (unused-parameter) emitter to suppress the warning when the
/// parameter is read inside a ``[expr {...}]`` / ``[cmd ...]``
/// substitution that the IR lowerer doesn't track as a use.
///
/// Conservative — false negatives are fine (W214 still fires
/// when the param genuinely isn't referenced), but false
/// positives would cause the over-emit this guard exists to
/// prevent.  The bare-name match enforces a non-identifier
/// boundary on each side so ``$abc`` doesn't match ``$ab``,
/// and skips the variable when it follows a ``\\`` escape.
/// True when the proc body textually references the parameter `$param` /
/// `${param}`, scanning command-by-command so a `namespace eval` body — which
/// runs in the *namespace* frame, not the caller's — does **not** falsely
/// recover a read of the caller's parameter.  Other bodies (`eval`, `if`,
/// loops) run in the caller frame, so their `$param` reads still count.
pub(super) fn body_references_param(
    body: &str,
    param: &str,
    config: tcl_lexer::LexerConfig,
) -> bool {
    if param.is_empty() {
        return false;
    }
    let cmds = crate::segmenter::segment_commands_with_offset_and_config(body, 0, config);
    for cmd in &cmds {
        // `namespace eval NS BODY` — the trailing body word evaluates in NS's
        // frame, so exclude it; the NS-name word (e.g. `namespace eval $x …`)
        // is still substituted in the caller frame and is scanned.
        let is_ns_eval = cmd.texts.first().map(String::as_str) == Some("namespace")
            && cmd.texts.get(1).map(String::as_str) == Some("eval");
        let skip_last = is_ns_eval && cmd.texts.len() >= 4;
        let last_idx = cmd.texts.len().saturating_sub(1);
        for (i, word) in cmd.texts.iter().enumerate() {
            if skip_last && i == last_idx {
                continue;
            }
            if word_references_param(word, param, config) {
                return true;
            }
        }
    }
    false
}

/// True when a single word textually references `$param` / `${param}` (or an
/// element of the array `param`).  Flat byte scan: a backslash escapes the
/// byte after it, and each reference ends where the lexer ends it.
fn word_references_param(body: &str, param: &str, config: tcl_lexer::LexerConfig) -> bool {
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'$' => {
                if tcl_lexer::var_ref_extent(bytes, i, config)
                    .is_some_and(|extent| extent.name_in(body) == param)
                {
                    return true;
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    false
}

const STANDARD_CHANNELS: &[&str] = &["stdout", "stderr", "stdin"];

/// A constant standard channel name is valid even when its type is a string.
/// Otherwise label a known type union when every member is a non-channel.
fn non_channel_value_label(
    fu: &crate::compilation_unit::FunctionUnit,
    key: crate::ssa::ValueKey,
) -> Option<String> {
    use crate::analyses::{ConstValue, LatticeValue};
    use crate::types::{TypeKind, TypeShape};
    if matches!(
        fu.sccp.values.get(&key),
        Some(LatticeValue::Const(ConstValue::String(value)))
            if STANDARD_CHANNELS.contains(&value.as_str())
    ) {
        return None;
    }
    let var_type = fu.types.get(&key)?;
    if !matches!(var_type.kind(), TypeKind::Known | TypeKind::Shimmered) {
        return None;
    }
    let member_types: Vec<tcl_registry::TclType> =
        var_type.shapes().iter().map(TypeShape::coarse).collect();
    if member_types.is_empty()
        || member_types
            .iter()
            .any(|t| matches!(t, tcl_registry::TclType::Channel))
    {
        return None;
    }
    Some(
        member_types
            .iter()
            .map(|t| format!("{t:?}").to_uppercase())
            .collect::<Vec<_>>()
            .join(" | "),
    )
}

/// Whether the def site's statement is an array-element write
/// (`set a(k) …` / `set a($k) …` / `incr a(k)`) — the base def such a
/// write records carries no reportable liveness of its own.
fn def_is_element_write(
    fu: &crate::compilation_unit::FunctionUnit,
    def: &crate::def_use::DefSite,
) -> bool {
    use crate::ir::Statement;
    fu.cfg
        .block_by_name(&def.block)
        .and_then(|b| {
            usize::try_from(def.statement_index)
                .ok()
                .and_then(|i| b.statements.get(i))
        })
        .is_some_and(|stmt| {
            matches!(
                stmt,
                Statement::AssignConst { name, .. }
                    | Statement::AssignExpr { name, .. }
                    | Statement::AssignValue { name, .. }
                    | Statement::Incr { name, .. }
                    if name.contains('(')
            )
        })
}

#[cfg(test)]
mod issue996_tests {
    use super::*;

    /// Depth coverage: `collect_expr_command_texts` recurses once per
    /// `ExprNode` level, so without a depth cap it overflows the native stack
    /// (SIGABRT) in the low thousands of levels on a 2 MiB thread.  A tree
    /// built directly is unbounded (the Pratt parser caps its own output at
    /// 256); 3000 is past that crash range and past `MAX_EXPR_NODE_DEPTH`
    /// (256); the assertion is that it returns at all.
    #[test]
    fn deeply_nested_collect_expr_command_texts_survives() {
        let mut node = ExprNode::Command {
            text: "[x]".into(),
            start: 0,
            end: 3,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: crate::expr_ast::UnaryOp::Not,
                operand: Box::new(node),
            };
        }
        let mut out = Vec::new();
        collect_expr_command_texts(&node, &mut out);
    }

    #[test]
    fn opaque_body_local_set_uses_the_analyser_lexer_config() {
        let registry = tcl_registry::CommandRegistry::build_default();
        let stmt = crate::ir::Statement::Barrier {
            span: tcl_lexer::Span::new(0, 0),
            reason: "child interpreter".to_owned(),
            command: "interp".to_owned(),
            canonical_command: Some("::interp".to_owned()),
            args: vec![
                "eval".to_owned(),
                "child".to_owned(),
                "{set}x 1; puts $x".to_owned(),
            ],
            tokens: None,
        };

        assert!(barrier_body_locally_sets(
            Some(&stmt),
            "x",
            Some(&registry),
            tcl_lexer::LexerConfig::for_dialect("f5-irules"),
            (&crate::realm::CommandBindingRealm::default(), 0),
        ));
        assert!(!barrier_body_locally_sets(
            Some(&stmt),
            "x",
            Some(&registry),
            tcl_lexer::LexerConfig::for_dialect("tcl9.0"),
            (&crate::realm::CommandBindingRealm::default(), 0),
        ));
    }
}

#[cfg(test)]
mod word_reference_tests {
    use super::word_references_param;

    /// An escaped backslash leaves the `$` after it live (`\\$x` reads `x` in
    /// every release), `$x:y` reads `x` then text `:y`, and `$x::y` names
    /// `x::y` (8.4.20–9.1.0).
    #[test]
    fn word_reference_ends_where_the_lexer_ends_it() {
        let config = tcl_lexer::LexerConfig::default();
        assert!(word_references_param("puts \\\\$x", "x", config));
        assert!(!word_references_param("puts \\$x", "x", config));
        assert!(word_references_param("puts $x:y", "x", config));
        assert!(!word_references_param("puts $x::y", "x", config));
        assert!(word_references_param("puts $x(i)", "x", config));
    }
}
