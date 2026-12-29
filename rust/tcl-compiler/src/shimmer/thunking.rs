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

//! Thunking (loop-oscillation) detection (S102).
//!
//! A "thunk" occurs when a variable inside a loop alternates between two
//! intrep types on successive iterations, forcing a type conversion on
//! every pass through the loop.
//!
//! Detection strategy:
//!
//! 1. Find **loop headers** — blocks that are:
//!    - inside a cycle (`loop_body_blocks`), **and**
//!    - have at least one predecessor from *outside* the loop (entry edge), **and**
//!    - have at least one predecessor from *inside* the loop (back edge).
//!
//! 2. For each phi node at a loop header whose `TypeLattice` is
//!    `Shimmered`, the variable merges two different types at every
//!    iteration.  That is the thunking pattern.
//!
//! Diagnostic code:
//! - **S102**: variable oscillates between two intrep types across loop
//!   iterations.

use std::collections::{HashMap, HashSet};
use tcl_core_types::DiagCode;

use tcl_lexer::Span;
use tcl_registry::TclType;

use crate::cfg::{BlockId, Function as CfgFunction};
use crate::ir::Statement;
use crate::sccp::cfg_order;
use crate::ssa::{Phi, SsaFunction, Symbol, ValueKey, Version};
use crate::types::{TypeKind, TypeLattice, TypeShape};

use crate::codegen::values::split_array_ref;

use super::graph::{build_successors, loop_body_blocks};
use super::span::{def_range_map, phi_span};
use super::{ThunkingWarning, type_name};

/// Invert a successor map into a predecessor map.
pub(super) fn build_predecessors(
    succs: &HashMap<String, Vec<String>>,
) -> HashMap<String, Vec<String>> {
    let mut preds: HashMap<String, Vec<String>> = HashMap::new();
    for (p, targets) in succs {
        for t in targets {
            preds.entry(t.clone()).or_default().push(p.clone());
        }
    }
    preds
}

/// Blocks of the natural loop with `header`: `{header}` plus every block that
/// reaches a back-edge source without passing through the header.  This is the
/// per-loop block set `build_loop_forest` provides for the S102 pass, so a
/// sibling loop's type effect on the same name never pollutes this loop's
/// oscillation check.
pub(super) fn natural_loop_blocks(
    header: &str,
    preds: &HashMap<String, Vec<String>>,
    loop_blocks: &HashSet<String>,
) -> HashSet<String> {
    let mut body: HashSet<String> = HashSet::new();
    body.insert(header.to_owned());
    let mut stack: Vec<String> = preds.get(header).map_or_default(|ps| {
        ps.iter()
            .filter(|p| loop_blocks.contains(*p))
            .cloned()
            .collect()
    });
    for s in &stack {
        body.insert(s.clone());
    }
    while let Some(n) = stack.pop() {
        if let Some(ps) = preds.get(&n) {
            for p in ps {
                if body.insert(p.clone()) {
                    stack.push(p.clone());
                }
            }
        }
    }
    body
}

/// SSA versions that hold a literal and are no evidence of a representation
/// of their own. A copy of a literal (`set x $empty`) counts as the literal.
#[derive(Default)]
pub(super) struct Seeds {
    /// The empty literal (`set x {}` / `""`).
    empty: HashSet<ValueKey>,
    /// A literal that a statement extends into the list or dict it already
    /// spells (`set x {a b}`; `lappend x c`). The first command to read the
    /// value parses it, once; inside a loop that is once a pass, so there
    /// only the empty literal is left out.
    built_on: HashSet<ValueKey>,
    /// The version each `set x $y` copies.
    pub(super) copies: HashMap<ValueKey, ValueKey>,
}

impl Seeds {
    /// Whether `key`, defined inside the loop under test, is a seed.
    pub(super) fn holds_in_loop(&self, key: ValueKey) -> bool {
        self.empty.contains(&key)
    }

    /// Whether `key`, defined outside the loop under test, is a seed.
    pub(super) fn holds(&self, key: ValueKey) -> bool {
        self.empty.contains(&key) || self.built_on.contains(&key)
    }
}

/// The [`Seeds`] of a function.
pub(super) fn seed_versions(ssa: &SsaFunction, types: &HashMap<ValueKey, TypeLattice>) -> Seeds {
    let copies = copied_versions(ssa);
    let literals = literal_versions(ssa, &copies);
    let phis = phis_by_value(ssa);
    let mut out = Seeds::default();
    for (&key, text) in &literals {
        if text.is_empty() {
            out.empty.insert(key);
        }
    }
    for stmt in ssa.blocks.values().flat_map(|block| &block.statements) {
        for (&sym, &def) in &stmt.defs {
            let Some(&used) = stmt.uses.get(&sym) else {
                continue;
            };
            let built = types.get(&(sym, def)).and_then(TypeLattice::tcl_type);
            let Some(built) = built.filter(|t| matches!(t, TclType::List | TclType::Dict)) else {
                continue;
            };
            let mut pending = vec![(sym, used)];
            let mut seen = HashSet::new();
            while let Some(key) = pending.pop() {
                if !seen.insert(key) {
                    continue;
                }
                if literals.get(&key).is_some_and(|text| spells(text, built)) {
                    out.built_on.insert(key);
                }
                pending.extend(copies.get(&key));
                if let Some(phi) = phis.get(&key) {
                    pending.extend(phi.incoming.values().map(|&ver| (key.0, ver)));
                }
            }
        }
    }
    out.copies = copies;
    out
}

/// Every phi by the value it defines.
fn phis_by_value(ssa: &SsaFunction) -> HashMap<ValueKey, &Phi> {
    ssa.blocks
        .values()
        .flat_map(|block| &block.phis)
        .map(|phi| ((phi.name, phi.version), phi))
        .collect()
}

/// The text of every version a plain literal defines, directly or by a copy.
fn literal_versions<'a>(
    ssa: &'a SsaFunction,
    copies: &HashMap<ValueKey, ValueKey>,
) -> HashMap<ValueKey, &'a str> {
    let mut literals: HashMap<ValueKey, &str> = HashMap::new();
    for stmt in ssa.blocks.values().flat_map(|block| &block.statements) {
        let text = match &stmt.statement {
            Statement::AssignConst { value, .. } => value,
            Statement::AssignValue { value, .. } if !value.contains(['$', '[', '\\']) => value,
            _ => continue,
        };
        literals.extend(
            stmt.defs
                .iter()
                .map(|(&sym, &ver)| ((sym, ver), text.as_str())),
        );
    }
    for &copy in copies.keys() {
        let mut from = copy;
        // A version is defined after the one it copies, except round a loop.
        for _ in 0..copies.len() {
            let Some(&source) = copies.get(&from) else {
                break;
            };
            from = source;
        }
        if let Some(&text) = literals.get(&from) {
            literals.insert(copy, text);
        }
    }
    literals
}

/// The version each `set x $y` copies.
fn copied_versions(ssa: &SsaFunction) -> HashMap<ValueKey, ValueKey> {
    let mut copies = HashMap::new();
    for stmt in ssa.blocks.values().flat_map(|block| &block.statements) {
        let Statement::AssignValue { value, .. } = &stmt.statement else {
            continue;
        };
        let Some(name) = value.strip_prefix('$') else {
            continue;
        };
        let name = name
            .strip_prefix('{')
            .and_then(|name| name.strip_suffix('}'))
            .unwrap_or(name);
        let from = ssa
            .var_symbol(name)
            .and_then(|sym| Some((sym, *stmt.uses.get(&sym)?)));
        if let Some(from) = from {
            copies.extend(stmt.defs.iter().map(|(&sym, &ver)| ((sym, ver), from)));
        }
    }
    copies
}

/// Whether `text` is already the string form of a `built` value.
fn spells(text: &str, built: TclType) -> bool {
    tcl_syntax::word_rules::WordValueRules::TCL
        .split_list(text)
        .is_ok_and(|elements| built == TclType::List || elements.len().is_multiple_of(2))
}

/// Foreach-header blocks whose body is a single `break` — the destructure
/// idiom (`foreach {a b c} $l break`), a one-time multi-assign whose bindings
/// must not count as per-iteration loop-body types.  Detected by a
/// block-shape heuristic.
pub(super) fn destructure_foreach_blocks(cfg: &CfgFunction) -> HashSet<String> {
    let mut out = HashSet::new();
    for block in cfg.blocks.values() {
        if block.statements.len() == 1
            && let Statement::Call { command, .. } = &block.statements[0]
            && command == "break"
        {
            out.insert(block.name.clone());
        }
    }
    out
}

/// Reverse name → [`BlockId`] lookup for an [`SsaFunction`], built from its
/// own interned name table. Lets a name-keyed loop-block set index the
/// `BlockId`-keyed `ssa.blocks` map without a `&cfg::Function` on hand.
fn ssa_name_to_id(ssa: &SsaFunction) -> HashMap<&str, BlockId> {
    ssa.block_names()
        .iter()
        .enumerate()
        .map(|(i, name)| {
            (
                name.as_str(),
                BlockId(u32::try_from(i).expect("SSA block count fits in u32")),
            )
        })
        .collect()
}

/// KNOWN, non-empty intreps each name is *defined as* inside the per-loop
/// blocks of `header` (destructure foreach blocks excluded).
pub(super) fn per_loop_body_types(
    header: &str,
    loop_block_set: &HashSet<String>,
    destructure: &HashSet<String>,
    ssa: &SsaFunction,
    types: &HashMap<ValueKey, TypeLattice>,
    seeds: &Seeds,
) -> HashMap<Symbol, HashSet<TclType>> {
    let _ = header;
    let name_to_id = ssa_name_to_id(ssa);
    let mut out: HashMap<Symbol, HashSet<TclType>> = HashMap::new();
    for lbn in loop_block_set {
        if destructure.contains(lbn) {
            continue;
        }
        let Some(lssa) = name_to_id
            .get(lbn.as_str())
            .and_then(|id| ssa.blocks.get(id))
        else {
            continue;
        };
        for s in &lssa.statements {
            for (&sym, &ver) in &s.defs {
                if seeds.holds_in_loop((sym, ver)) {
                    continue;
                }
                if let Some(t) = types.get(&(sym, ver))
                    && t.kind() == TypeKind::Known
                    && let Some(tt) = t.tcl_type()
                {
                    out.entry(sym).or_default().insert(tt);
                }
            }
        }
    }
    out
}

/// The *base* symbols of every array element (`arr(key)`) the function
/// names — `arr`, not the per-element symbols. A computed key (`arr($i)`) has
/// no symbol of its own, so the statements that write one are read too.
///
/// A literal-key element interns as its own symbol (`arr(k)`), but every
/// element write also refreshes the array base as a synthetic may-def
/// ([`crate::ssa::SsaStatement::may_defs`]), so the base's version chain
/// mixes elements that are independent runtime slots and never shimmer
/// against each other. Two elements individually holding
/// stable-but-different types look on the base exactly like a genuine
/// same-slot oscillation. Excluding the base keeps a thunk report to
/// per-element evidence; the array reference is recognised with
/// [`crate::codegen::values::split_array_ref`], the same helper codegen
/// uses, rather than re-deriving the `(...)` pattern here.
///
/// `pub(super)` so the sibling use-site (S100/S101) and phi-merge (S101)
/// passes share the *same* exclusion: the conflated base reaches all three,
/// so any one of them could otherwise turn two stable-but-different elements
/// into a spurious shimmer (FP-SH-13).
pub(super) fn array_element_symbols(ssa: &SsaFunction) -> HashSet<Symbol> {
    let computed = ssa
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter_map(|stmt| match &stmt.statement {
            Statement::AssignConst { name, .. }
            | Statement::AssignExpr { name, .. }
            | Statement::AssignValue { name, .. }
            | Statement::Incr { name, .. } => Some(name.as_str()),
            _ => None,
        });
    ssa.var_names()
        .iter()
        .map(AsRef::as_ref)
        .chain(computed)
        .filter_map(|name: &str| ssa.var_symbol(split_array_ref(name)?.0))
        .collect()
}

/// True when some statement inside `loop_block_set` both reads and writes a
/// version of `sym` — a loop-carried self-reference (`set x [expr {$x+1}]`),
/// as opposed to a variable that is simply reset from independent literals
/// each pass (`set x "value"` / `set x [list 1 2]`, neither of which reads
/// `$x`). Only a self-referential variable can genuinely pay a per-iteration
/// re-conversion cost from a prior pass's value; a reset-only variable's
/// differing per-branch types are fresh objects with no shared state to
/// reinterpret, so they must not count as evidence of thunking.
fn loop_self_referential(ssa: &SsaFunction, loop_block_set: &HashSet<String>, sym: Symbol) -> bool {
    let name_to_id = ssa_name_to_id(ssa);
    loop_block_set.iter().any(|lbn| {
        name_to_id
            .get(lbn.as_str())
            .and_then(|id| ssa.blocks.get(id))
            .is_some_and(|block| {
                block.statements.iter().any(|s| {
                    s.defs.contains_key(&sym) && s.uses.contains_key(&sym) && !s.only_keeps(sym)
                })
            })
    })
}

/// [`loop_self_referential`] narrowed to a self-reference that changes the
/// representation: the statement reads one known intrep of `sym` and writes
/// another (`set acc "$acc,"` reading a list). `incr i` reads and writes an
/// int, so an unrelated string `i` elsewhere in the loop (`foreach i $l`
/// after `for {set i 0} …`) is no evidence of a per-pass conversion. An
/// unknown type on either side still counts.
fn loop_self_reference_converts(
    ssa: &SsaFunction,
    types: &HashMap<ValueKey, TypeLattice>,
    loop_block_set: &HashSet<String>,
    sym: Symbol,
) -> bool {
    let known = |ver: Version| {
        types
            .get(&(sym, ver))
            .filter(|t| t.kind() == TypeKind::Known)
            .and_then(TypeLattice::tcl_type)
    };
    let name_to_id = ssa_name_to_id(ssa);
    loop_block_set.iter().any(|lbn| {
        name_to_id
            .get(lbn.as_str())
            .and_then(|id| ssa.blocks.get(id))
            .is_some_and(|block| {
                block.statements.iter().any(|s| {
                    let (Some(&def), Some(&used)) = (s.defs.get(&sym), s.uses.get(&sym)) else {
                        return false;
                    };
                    if s.only_keeps(sym) {
                        return false;
                    }
                    match (known(used), known(def)) {
                        (Some(read), Some(written)) => read != written,
                        _ => true,
                    }
                })
            })
    })
}

/// The SSA/type/def-map inputs [`per_loop_type_span`] reads, bundled so the
/// lookup can be shared between the S102 thunking pass (via [`ThunkCtx`])
/// and the S101 phi pass (via its own `PhiCtx`) without either threading
/// the other's whole context.
pub(super) struct DefSpanLookup<'a> {
    pub(super) ssa: &'a SsaFunction,
    pub(super) types: &'a HashMap<ValueKey, TypeLattice>,
    pub(super) seeds: &'a Seeds,
    pub(super) def_map: &'a HashMap<ValueKey, Span>,
    pub(super) destructure: &'a HashSet<String>,
}

/// Best-effort in-loop span for a `(Symbol, TclType)` pair: the earliest def
/// of `sym` typed exactly `t` among `loop_block_set`'s own statements
/// (destructure-foreach blocks excluded, matching [`per_loop_body_types`]'s
/// exclusion). Lets the S102 warning anchor on the actual loop-body
/// statement that produced the surprising type, rather than on whichever
/// incoming def happens to sort earliest in the source — which for an
/// ordinary `while`/`for`/`foreach` is always the pre-loop initialiser, not
/// the oscillating code the developer needs to look at. `None` when no
/// in-loop def produced that type (the oscillation was detected purely from
/// the header phi's own direct incoming edges).
pub(super) fn per_loop_type_span(
    look: &DefSpanLookup<'_>,
    loop_block_set: &HashSet<String>,
    sym: Symbol,
    target: TclType,
) -> Option<Span> {
    let name_to_id = ssa_name_to_id(look.ssa);
    let mut best: Option<Span> = None;
    for lbn in loop_block_set {
        if look.destructure.contains(lbn) {
            continue;
        }
        let Some(lssa) = name_to_id
            .get(lbn.as_str())
            .and_then(|id| look.ssa.blocks.get(id))
        else {
            continue;
        };
        for s in &lssa.statements {
            let Some(&ver) = s.defs.get(&sym) else {
                continue;
            };
            if look.seeds.holds_in_loop((sym, ver)) {
                continue;
            }
            let matches_target = look
                .types
                .get(&(sym, ver))
                .is_some_and(|t| t.kind() == TypeKind::Known && t.tcl_type() == Some(target));
            if !matches_target {
                continue;
            }
            let Some(&sp) = look.def_map.get(&(sym, ver)) else {
                continue;
            };
            best = Some(match best {
                Some(b) if (b.start(), b.end()) <= (sp.start(), sp.end()) => b,
                _ => sp,
            });
        }
    }
    best
}

impl<'a> ThunkCtx<'a> {
    /// Whether every definition that reaches `key` through phis is a seed or
    /// a `built` value.
    fn only_builds(&self, key: ValueKey, built: TclType, seen: &mut HashSet<ValueKey>) -> bool {
        if !seen.insert(key) || self.seeds.holds(key) {
            return true;
        }
        if let Some(&from) = self.seeds.copies.get(&key) {
            return self.only_builds(from, built, seen);
        }
        if let Some(phi) = self.phis.get(&key) {
            return phi
                .incoming
                .values()
                .all(|&ver| self.only_builds((key.0, ver), built, seen));
        }
        self.types
            .get(&key)
            .is_some_and(|t| t.kind() == TypeKind::Known && t.tcl_type() == Some(built))
    }

    /// The [`DefSpanLookup`] view of this context.
    fn def_span_lookup(&self) -> DefSpanLookup<'a> {
        DefSpanLookup {
            ssa: self.ssa,
            types: self.types,
            seeds: self.seeds,
            def_map: self.def_map,
            destructure: self.destructure,
        }
    }
}

/// Identify the loop-header blocks of `cfg` by name.
///
/// A loop header is on a cycle and has both an entry edge (predecessor
/// outside the loop) and a back edge (predecessor inside the loop, other
/// than self-loops).  The successor graph is name-keyed, so headers are
/// tracked by name too.
fn loop_header_names(
    cfg: &CfgFunction,
    loop_blocks: &HashSet<String>,
    succs: &HashMap<String, Vec<String>>,
) -> HashSet<String> {
    cfg.block_names()
        .iter()
        .filter(|bn| {
            if !loop_blocks.contains(bn.as_str()) {
                return false;
            }
            let has_entry = succs.iter().any(|(pred, targets)| {
                targets.iter().any(|t| t == *bn) && !loop_blocks.contains(pred)
            });
            let has_back = succs.iter().any(|(pred, targets)| {
                targets.iter().any(|t| t == *bn) && loop_blocks.contains(pred) && pred != *bn
            });
            has_entry && has_back
        })
        .cloned()
        .collect()
}

/// Every phi value something reads — a statement, a branch condition, a
/// name-passing call — directly or through a later phi that is itself read.
///
/// A merge nobody reads converts nothing: `for {set i 0} …` re-initialises
/// `i` before its loop reads it, so a merge of an earlier sibling loop's
/// string `i` at an enclosing loop's head is never observed (#2580).
pub(super) fn observed_phis(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    registry: &tcl_registry::CommandRegistry,
) -> HashSet<ValueKey> {
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let chains = crate::def_use::build_def_use_chains(ssa, Some((cfg, registry)), config).chains;
    let phi_keys: Vec<ValueKey> = ssa
        .blocks
        .values()
        .flat_map(|block| block.phis.iter().map(|phi| (phi.name, phi.version)))
        .collect();
    let mut observed: HashSet<ValueKey> = HashSet::new();
    loop {
        let before = observed.len();
        for &(sym, ver) in &phi_keys {
            if observed.contains(&(sym, ver)) {
                continue;
            }
            let Some(chain) = chains.get(&(ssa.var_name(sym).to_owned(), ver)) else {
                continue;
            };
            let read = chain.uses.iter().any(|site| {
                if site.kind == crate::def_use::UseKind::PhiIncoming {
                    observed.contains(&(sym, site.phi_version))
                } else {
                    ssa.keeping_header(site, sym).is_none()
                }
            });
            if read {
                observed.insert((sym, ver));
            }
        }
        if observed.len() == before {
            return observed;
        }
    }
}

/// For every loop block, the union of the natural loops that contain it —
/// the blocks whose definitions can reach that block's phis around a back
/// edge. A sibling loop that only shares a variable name is not in it.
pub(super) fn enclosing_loop_blocks(
    cfg: &CfgFunction,
    loop_blocks: &HashSet<String>,
) -> HashMap<String, HashSet<String>> {
    let succs = build_successors(cfg);
    let preds = build_predecessors(&succs);
    let mut out: HashMap<String, HashSet<String>> = HashMap::new();
    for header in loop_header_names(cfg, loop_blocks, &succs) {
        let body = natural_loop_blocks(&header, &preds, loop_blocks);
        for block in &body {
            out.entry(block.clone())
                .or_default()
                .extend(body.iter().cloned());
        }
    }
    out
}

/// Shared, read-only context for [`classify_thunking_phi`].
struct ThunkCtx<'a> {
    cfg: &'a CfgFunction,
    ssa: &'a SsaFunction,
    types: &'a HashMap<ValueKey, TypeLattice>,
    seeds: &'a Seeds,
    loop_blocks: &'a HashSet<String>,
    def_map: &'a HashMap<ValueKey, Span>,
    destructure: &'a HashSet<String>,
    /// Symbols proven to be an array base ([`array_element_symbols`]) —
    /// excluded from S102 entirely, since their conflated version chain
    /// mixes independent elements under one phi.
    array_syms: &'a HashSet<Symbol>,
    /// Names declared as scope aliases in this function (`global` /
    /// `variable` / `upvar` / `namespace upvar`) — the intra-iteration
    /// path abstains on them (alias-unsoundness, FP-SH-02/15).
    scope_aliases: &'a HashSet<String>,
    /// Phi values something reads ([`observed_phis`]).
    observed: &'a HashSet<ValueKey>,
    /// Every phi by the value it defines.
    phis: &'a HashMap<ValueKey, &'a Phi>,
}

/// Decide whether a loop-header phi genuinely thunks (oscillates between
/// two intreps each iteration), returning the warning when it does.
///
/// `per_loop` is the body-type map for *this* loop only, so sibling loops
/// do not pollute the oscillation check. `this_loop` is the same loop's raw
/// block-name set, needed (alongside `per_loop`) to anchor the warning's
/// span on an in-loop statement.
fn classify_thunking_phi(
    ctx: &ThunkCtx<'_>,
    phi: &Phi,
    this_loop: &HashSet<String>,
    per_loop: &HashMap<Symbol, HashSet<TclType>>,
) -> Option<ThunkingWarning> {
    if ctx.array_syms.contains(&phi.name) {
        return None;
    }
    let lattice = ctx.types.get(&(phi.name, phi.version))?;
    if lattice.kind() != TypeKind::Shimmered || !ctx.observed.contains(&(phi.name, phi.version)) {
        // An unread header merge converts nothing by itself (#2580); only
        // the body's own reads can still thunk.
        //
        // The header lattice only records oscillation that survives to the
        // loop-header phi (entry type ≠ body-exit type).  A body that
        // converts list→string→list *within one iteration* returns to the
        // entry type by the join, leaving the header `Known` — yet every
        // pass still pays both conversions (`lappend acc …; set acc
        // "$acc,"`).  Catch that shape from the body evidence instead.
        return classify_intra_iteration_thunk(ctx, phi, this_loop, per_loop);
    }
    // The canonical extremes of the union name the oscillation pair; a 3+
    // member union still reports its outermost pair here — the S102 message
    // is a two-type oscillation claim, and the incoming-type analysis below
    // drives the actual verdict.
    let (type_a, type_b) = lattice.shimmer_extremes()?;

    // A loop-header phi is SHIMMERED whenever the entry type differs
    // from the body-exit type — but that includes the *one-time*
    // promotion of an empty accumulator (`set r {}; foreach …
    // {lappend r …}`): STRING once, then LIST forever.  Genuine
    // thunking requires the body to re-introduce the entry type (so
    // the phi re-shimmers each pass) or to produce ≥2 conflicting
    // types itself.  Classify the phi's incomings (entry vs body) and
    // require oscillation.
    //
    // A self-referential variable (some loop statement both reads and
    // writes it — [`loop_self_referential`]) can carry oscillation through
    // an intermediate merge: `if {$n % 2} {set x [expr {$x+1}]} else {set x
    // [string range $x 0 end]}` reaches the header via a bottom-of-loop join
    // that is itself SHIMMERED, not KNOWN. For that case only, unpack the
    // join's own two constituent types as body evidence directly — a
    // non-self-referential variable (`set x "value"` / `set x [list 1 2]`,
    // neither reading `$x`) stays excluded: it creates a fresh, unrelated
    // value each pass, so two different per-branch types cost nothing extra
    // to "oscillate" between.
    let self_referential = loop_self_referential(ctx.ssa, this_loop, phi.name);
    let mut entry_types: HashSet<TclType> = HashSet::new();
    let mut body_types: HashSet<TclType> = HashSet::new();
    let mut has_body_incoming = false;
    for (pred, &inc_ver) in &phi.incoming {
        if inc_ver == 0 {
            continue;
        }
        let Some(inc_type) = ctx.types.get(&(phi.name, inc_ver)) else {
            continue;
        };
        if ctx.loop_blocks.contains(ctx.cfg.block_name(*pred)) {
            if inc_type.kind() == TypeKind::Known && !ctx.seeds.holds_in_loop((phi.name, inc_ver)) {
                has_body_incoming = true;
                if let Some(t) = inc_type.tcl_type() {
                    body_types.insert(t);
                }
            } else if self_referential && inc_type.kind() == TypeKind::Shimmered {
                has_body_incoming = true;
                body_types.extend(inc_type.shapes().iter().map(TypeShape::coarse));
            }
        } else if inc_type.kind() == TypeKind::Known
            && !ctx.seeds.holds((phi.name, inc_ver))
            && let Some(t) = inc_type.tcl_type()
        {
            entry_types.insert(t);
        }
    }
    if !has_body_incoming {
        return None;
    }
    let mut all_body_types = body_types;
    if let Some(pl) = per_loop.get(&phi.name) {
        all_body_types.extend(pl.iter().copied());
    }
    // The unchanged arm of a conditional append carries the loop header's
    // seed in its type union, even though no statement restores it. An
    // earlier loop on the same accumulator leaves the same union.
    if let Some(built) = per_loop
        .get(&phi.name)
        .filter(|types| types.len() == 1)
        .and_then(|types| types.iter().next())
        .filter(|t| matches!(t, TclType::List | TclType::Dict))
    {
        let mut seen = HashSet::from([(phi.name, phi.version)]);
        let mut entries = phi
            .incoming
            .iter()
            .filter(|(pred, _)| !this_loop.contains(ctx.cfg.block_name(**pred)))
            .peekable();
        if entries.peek().is_some()
            && entries.all(|(_, &ver)| ctx.only_builds((phi.name, ver), *built, &mut seen))
        {
            return None;
        }
    }
    let oscillates =
        entry_types.intersection(&all_body_types).next().is_some() || all_body_types.len() >= 2;
    if !oscillates {
        return None;
    }

    // Anchor on the loop-body statement that actually produced one of the
    // two oscillating types, rather than on whichever incoming def sorts
    // earliest in the source — for an ordinary `while`/`for`/`foreach` that
    // is always the pre-loop initialiser, not the code the developer needs
    // to look at. Falls back to the whole-phi span only when neither type
    // traces to an in-loop def (e.g. the oscillation came purely from the
    // header's own two direct incoming edges).
    let span = [type_b, type_a]
        .into_iter()
        .find_map(|t| per_loop_type_span(&ctx.def_span_lookup(), this_loop, phi.name, t))
        .unwrap_or_else(|| phi_span(phi, ctx.ssa, ctx.def_map));
    let related: Vec<_> = phi
        .incoming
        .iter()
        .filter_map(|(pred_block, &ver)| {
            ctx.def_map.get(&(phi.name, ver)).copied().map(|sp| {
                (
                    sp,
                    format!("version from '{}'", ctx.cfg.block_name(*pred_block)),
                )
            })
        })
        .collect();

    let var = ctx.ssa.var_name(phi.name);
    Some(ThunkingWarning {
        span,
        variable: var.to_owned(),
        type_a,
        type_b,
        code: DiagCode::S102,
        message: format!(
            "'{var}' oscillates between {a} and {b} across \
             loop iterations (thunking)",
            a = type_name(type_a),
            b = type_name(type_b),
        ),
        related,
    })
}

/// Decide whether a loop variable thunks *within* each iteration even
/// though its loop-header phi is not `Shimmered`: the body's own defs carry
/// two (or more) distinct KNOWN intreps for a self-referential variable, so
/// every pass re-converts between them — `lappend acc $x; set acc "$acc,"`
/// costs a string→list parse and a list→string regeneration per iteration
/// while the header phi sees a consistent string.
///
/// The self-reference requirement keeps fresh-per-pass variables (branch
/// arms assigning independent literals of different types) out: those have
/// no prior-pass value to reinterpret — the same evidence standard the
/// `Shimmered`-header path applies via [`loop_self_referential`].  Empty
/// initialiser versions and destructure-foreach blocks are already excluded
/// by [`per_loop_body_types`]; array-element symbols were excluded by the
/// caller.  Scope-aliased variables (`global` / `variable` / `upvar`
/// declarations — [`ThunkCtx::scope_aliases`]) abstain: their SSA version
/// chain does not correspond to a single local slot — the same
/// alias-unsoundness rationale as the FP-SH-02/15 guards.
fn classify_intra_iteration_thunk(
    ctx: &ThunkCtx<'_>,
    phi: &Phi,
    this_loop: &HashSet<String>,
    per_loop: &HashMap<Symbol, HashSet<TclType>>,
) -> Option<ThunkingWarning> {
    let body_types = per_loop.get(&phi.name)?;
    if body_types.len() < 2 {
        return None;
    }
    if ctx.scope_aliases.contains(ctx.ssa.var_name(phi.name)) {
        return None;
    }
    if !loop_self_reference_converts(ctx.ssa, ctx.types, this_loop, phi.name) {
        return None;
    }
    // Deterministic pair selection: order by display name so the message
    // and anchor never depend on hash iteration order.
    let mut sorted: Vec<TclType> = body_types.iter().copied().collect();
    sorted.sort_by_key(|t| type_name(*t));
    let (type_a, type_b) = (sorted[0], sorted[1]);
    let span = [type_b, type_a]
        .into_iter()
        .find_map(|t| per_loop_type_span(&ctx.def_span_lookup(), this_loop, phi.name, t))
        .unwrap_or_else(|| phi_span(phi, ctx.ssa, ctx.def_map));
    let related: Vec<_> = phi
        .incoming
        .iter()
        .filter_map(|(pred_block, &ver)| {
            ctx.def_map.get(&(phi.name, ver)).copied().map(|sp| {
                (
                    sp,
                    format!("version from '{}'", ctx.cfg.block_name(*pred_block)),
                )
            })
        })
        .collect();
    let var = ctx.ssa.var_name(phi.name);
    Some(ThunkingWarning {
        span,
        variable: var.to_owned(),
        type_a,
        type_b,
        code: DiagCode::S102,
        message: format!(
            "'{var}' oscillates between {a} and {b} across \
             loop iterations (thunking)",
            a = type_name(type_a),
            b = type_name(type_b),
        ),
        related,
    })
}

/// Find thunking warnings for a function.
///
/// Returns one [`ThunkingWarning`] per loop-header phi node that genuinely
/// oscillates: either its type lattice is `Shimmered` and the incomings
/// re-introduce the entry type each pass, or the loop body itself defines
/// the (self-referential) variable with two distinct intreps within one
/// iteration ([`classify_intra_iteration_thunk`]).
#[must_use]
pub(crate) fn find_thunking_warnings<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    types: &HashMap<ValueKey, TypeLattice>,
    executable_blocks: &HashSet<BlockId>,
    registry: &tcl_registry::CommandRegistry,
    extra_scope_aliases: Option<&HashSet<String, S>>,
) -> Vec<ThunkingWarning> {
    let loop_blocks = loop_body_blocks(cfg);
    let succs = build_successors(cfg);
    let def_map = def_range_map(ssa);
    let mut out = Vec::new();

    let loop_headers = loop_header_names(cfg, &loop_blocks, &succs);
    let preds = build_predecessors(&succs);
    let seeds = seed_versions(ssa, types);
    let phis = phis_by_value(ssa);
    let destructure = destructure_foreach_blocks(cfg);
    let array_syms = array_element_symbols(ssa);
    // Alias-shaped names: explicit `global`/`variable`/`upvar` declarations
    // in this body, plus the caller-supplied implicit set (a method's
    // class-declared instance variables, which never appear as statements
    // in the method's own CFG).
    let mut scope_aliases = crate::optimiser::elimination::scan_scope_aliases(cfg, registry);
    if let Some(extra) = extra_scope_aliases {
        scope_aliases.extend(extra.iter().cloned());
    }

    let ctx = ThunkCtx {
        cfg,
        ssa,
        types,
        seeds: &seeds,
        loop_blocks: &loop_blocks,
        def_map: &def_map,
        destructure: &destructure,
        array_syms: &array_syms,
        scope_aliases: &scope_aliases,
        observed: &observed_phis(cfg, ssa, registry),
        phis: &phis,
    };

    for block_id in cfg_order(cfg) {
        if !executable_blocks.contains(&block_id) {
            continue;
        }
        let block_name = cfg.block_name(block_id);
        if !loop_headers.contains(block_name) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&block_id) else {
            continue;
        };

        // Per-loop body types for *this* loop only (sibling loops must not
        // pollute the oscillation check).
        let this_loop = natural_loop_blocks(block_name, &preds, &loop_blocks);
        let per_loop =
            per_loop_body_types(block_name, &this_loop, &destructure, ssa, types, &seeds);

        for phi in &ssa_block.phis {
            if let Some(warning) = classify_thunking_phi(&ctx, phi, &this_loop, &per_loop) {
                out.push(warning);
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compilation_unit::CompilationUnit;
    use tcl_registry::CommandRegistry;

    fn registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    /// A loop variable that is always Int — no thunking.
    #[test]
    fn no_thunking_for_uniform_int_loop_variable() {
        let cu = CompilationUnit::build_for(
            "for {set i 0} {$i < 10} {incr i} { set x 1 }",
            &registry(),
            false,
        );
        let fu = &cu.top_level;
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty(), "unexpected thunking warnings: {w:?}");
    }

    /// Sibling (non-nested) loops that each set the same var to a different
    /// but per-loop-monomorphic type must not be reported as oscillating.
    #[test]
    fn no_s102_for_sibling_loops_with_different_types() {
        let cu = CompilationUnit::build_for(
            "proc f {items} { foreach a $items { set x \"value\" }\n \
             foreach b $items { set x [list 1 2] } }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty(), "sibling loops must not thunk: {w:?}");
    }

    /// The empty-accumulator promotion (`set r {}; foreach … {lappend r …}`)
    /// is a one-time STRING→LIST stabilisation, not per-iteration oscillation.
    #[test]
    fn no_s102_for_empty_accumulator_promotion() {
        let cu = CompilationUnit::build_for(
            "proc f {} { set r {}\n foreach x {1 2 3} { lappend r $x }\n return [llength $r] }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty(), "accumulator promotion must not thunk: {w:?}");
    }

    /// TP: intra-iteration oscillation — the body converts list→string
    /// within each pass (`lappend acc …; set acc "$acc,"`), so the header
    /// phi sees a consistent string yet every iteration pays both
    /// conversions.  The `Shimmered`-header gate alone does not catch it.
    #[test]
    fn s102_for_intra_iteration_oscillation() {
        let cu = CompilationUnit::build_for(
            "proc g {items} { set acc \"\"\n foreach x $items { lappend acc $x\n set acc \"$acc,\" }\n return $acc }",
            &registry(),
            false,
        );
        let fu = cu.function("::g").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert_eq!(w.len(), 1, "intra-iteration oscillation must thunk: {w:?}");
        assert_eq!(w[0].variable, "acc");
        assert_eq!(w[0].code, tcl_core_types::DiagCode::S102);
    }

    /// FP guard: a variable reset from independent literals of different
    /// types each pass (never reading its own prior value) has no
    /// prior-pass value to reinterpret — the intra-iteration path must not
    /// fire without self-reference.
    #[test]
    fn no_intra_iteration_s102_for_fresh_per_pass_variable() {
        let cu = CompilationUnit::build_for(
            "proc h {items c} { foreach x $items { if {$c} { set v 1 } else { set v \"s\" }\n puts $v } }",
            &registry(),
            false,
        );
        let fu = cu.function("::h").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.is_empty(),
            "fresh-per-pass variable must not thunk: {w:?}"
        );
    }

    /// TN: a self-referential accumulator held at ONE intrep throughout
    /// (`set n [expr {$n + 1}]`) — a single body type is not oscillation.
    #[test]
    fn no_intra_iteration_s102_for_uniform_self_reference() {
        let cu = CompilationUnit::build_for(
            "proc k {items} { set n 0\n foreach x $items { set n [expr {$n + 1}] }\n return $n }",
            &registry(),
            false,
        );
        let fu = cu.function("::k").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty(), "uniform self-reference must not thunk: {w:?}");
    }

    /// Empty source: no thunking warnings and no panic.
    #[test]
    fn thunking_empty_source() {
        let cu = CompilationUnit::build_for("", &registry(), false);
        let fu = &cu.top_level;
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty());
    }

    /// A while loop with no variables — no thunking.
    #[test]
    fn no_thunking_for_no_loop_variables() {
        let cu = CompilationUnit::build_for("while {1} { puts \"hello\" }", &registry(), false);
        let fu = &cu.top_level;
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty(), "unexpected thunking: {w:?}");
    }

    /// A loop body that produces ≥2 distinct intrep types in one iteration
    /// (`set x "s"; set x [list 1]` — STRING then LIST) genuinely re-thunks
    /// every pass and fires S102.  (A *one-time* promotion — `set x 0; while …
    /// { set x "hello" }`, where x stabilises at STRING after the first pass —
    /// is suppressed; see the sibling/accumulator tests.)
    #[test]
    fn thunking_detected_for_two_type_loop_body() {
        // Non-constant condition so SCCP keeps both edges executable.
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x 0\n while {$n} { set x \"s\"\n set x [list 1] }\n return $x }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        let has_thunking = w
            .iter()
            .any(|tw| tw.variable == "x" && tw.code == DiagCode::S102);
        assert!(
            has_thunking,
            "expected S102 thunking for 'x' with a two-type loop body, got: {w:?}"
        );
    }

    /// The warning's primary span must anchor inside the loop body (on the
    /// statement that actually produces the surprising type), not on the
    /// pre-loop initialiser — the textually-first def is almost never where
    /// the developer needs to look.
    #[test]
    fn span_anchors_inside_loop_not_pre_loop_initialiser() {
        let src = "proc f {} { set x 0\n while {1} { set x [expr {$x + 1}]\n \
                    set x [string range $x 0 end] } }";
        let cu = CompilationUnit::build_for(src, &registry(), false);
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert_eq!(w.len(), 1, "expected exactly one S102 warning: {w:?}");
        let while_pos = u32::try_from(src.find("while").unwrap()).unwrap();
        assert!(
            w[0].span.start() > while_pos,
            "S102 span should anchor inside the loop body (after offset {while_pos}), got {:?}",
            w[0].span
        );
    }

    /// A variable that reads its own prior value in one loop-body branch and
    /// is reset to an unrelated type in the other (`if {...} {set x [string
    /// range $x 0 end]} else {set x [list 1 2]}`) genuinely oscillates: the
    /// direct loop-internal predecessor into the header phi is itself a
    /// SHIMMERED merge (not a single KNOWN type, since it is the join of the
    /// two branches), which the self-reference check must still recognise as
    /// body evidence.
    #[test]
    fn thunking_detected_for_self_referential_branchy_oscillation() {
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x \"seed\"\n while {$n} { \
             if {$n % 2} { set x [string range $x 0 end] } else { set x [list 1 2] }\n \
             incr n -1 }\n return $x }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.iter().any(|tw| tw.variable == "x"),
            "expected S102 for the self-referential branchy oscillation, got: {w:?}"
        );
    }

    /// Control for the above: when NEITHER branch reads `$x` (both assign
    /// unrelated fresh literals), the variable is not self-referential — it
    /// creates a new, unrelated value each pass with nothing to reinterpret,
    /// so it must NOT be reported as thunking even though the header phi is
    /// still SHIMMERED and the direct predecessor is still a merge.
    #[test]
    fn no_s102_for_non_self_referential_branchy_reset() {
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x \"seed\"\n while {$n} { \
             if {$n % 2} { set x \"value\" } else { set x [list 1 2] }\n \
             incr n -1 }\n return $x }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.is_empty(),
            "non-self-referential branchy reset must not thunk: {w:?}"
        );
    }

    /// Two array elements that are each individually type-stable but differ
    /// from each other must not be reported as one variable oscillating: they
    /// are independent runtime slots, not the same value shimmering back and
    /// forth. The same element genuinely oscillating still fires.
    #[test]
    fn no_s102_for_array_element_conflation() {
        // Independent elements: `arr(a)` holds ints, `arr(b)` strings — with
        // per-element SSA symbols neither oscillates, so no S102.
        let cu = CompilationUnit::build_for(
            "proc f {} { set arr(a) 0\n while {1} { \
             set arr(a) [expr {$arr(a) + 1}]\n set arr(b) [string range x 0 end] } }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.is_empty(),
            "independent array elements must not merge into an S102 report: {w:?}"
        );
        // The SAME element oscillating int ↔ string every iteration is a
        // genuine per-element re-thunk, and the per-key symbol shows it.
        let cu = CompilationUnit::build_for(
            "proc f {} { set arr(x) 0\n while {1} { \
             set arr(x) [expr {$arr(x) + 1}]\n set arr(x) [string range $arr(x) 0 end] } }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.iter().any(|w| w.variable == "arr(x)"),
            "the same element oscillating every iteration is a real S102: {w:?}"
        );
    }

    /// A `trace add variable … write …` callback can rewrite a variable's
    /// value (and therefore its intrep) immediately after any assignment —
    /// so a `set`-only view of a traced variable's literal types must not
    /// report S102: [`crate::type_infer::propagate_types`] forces every def
    /// of a traced name to OVERDEFINED via the shared
    /// [`crate::var_observability::ModuleVariableTraces`] fact, the same one
    /// [`crate::sccp::sccp`] already consumes for its own lattice.
    #[test]
    fn no_s102_for_traced_variable() {
        let cu = CompilationUnit::build_for(
            "proc f {} { trace add variable x write {apply {{n1 n2 op} {}}}\n set x 0\n \
             while {1} { set x [expr {$x + 1}]\n set x [string range $x 0 end] } }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(w.is_empty(), "traced variable must not thunk: {w:?}");
    }

    /// A self-referential loop whose body-exit is `SHIMMERED(Numeric, String)`
    /// merging with an `Int` loop entry. `type_join`'s numeric refinement
    /// keeps `Known(Int) ⊔ SHIMMERED(Numeric, String)` shimmered rather than
    /// degrading it to OVERDEFINED, so the header phi carries the oscillation
    /// and S102 fires.
    #[test]
    fn thunking_detected_for_numeric_shimmer_masked_by_int_entry() {
        let cu = CompilationUnit::build_for(
            "proc f {n} { set x 0\n \
             while {$n > 0} { if {$n % 2} { set x [expr {$x + $n}] } else { set x \"s$x\" }\n \
             incr n -1 }\n return $x }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.iter().any(|tw| tw.variable == "x"),
            "numeric/string oscillation seeded by an Int entry must fire S102: {w:?}"
        );
    }

    /// TP control for `no_s102_for_traced_variable`: the identical loop shape,
    /// untraced, must still fire — the trace check must not blanket-silence
    /// S102.
    #[test]
    fn thunking_still_fires_for_untraced_control() {
        let cu = CompilationUnit::build_for(
            "proc f {} { set x 0\n \
             while {1} { set x [expr {$x + 1}]\n set x [string range $x 0 end] } }",
            &registry(),
            false,
        );
        let fu = cu.function("::f").unwrap();
        let w = find_thunking_warnings(
            &fu.cfg,
            &fu.ssa,
            &fu.types,
            &fu.sccp.executable_blocks,
            &registry(),
            None::<&HashSet<String>>,
        );
        assert!(
            w.iter().any(|tw| tw.variable == "x"),
            "untraced control must still fire S102: {w:?}"
        );
    }
}
