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

// These algorithms always use the default RandomState hasher; making
// them generic over BuildHasher adds complexity for no real benefit.
//! Static Single-Assignment (SSA) construction over CFG blocks.
//!
//! SSA is a variable-naming discipline where every variable is assigned
//! exactly once. When control flow merges (e.g. after an `if`), a
//! synthetic *phi node* is inserted to select the correct version of a
//! variable depending on which predecessor block was executed.
//!
//! This module provides:
//!
//! 1. SSA data structures: [`Phi`], [`SsaStatement`], [`SsaBlock`],
//!    [`SsaFunction`].
//! 2. **Dominator** computation: [`compute_dominators`] and
//!    `compute_idom` for immediate dominators.
//! 3. **Dominance frontier**: [`compute_dominance_frontier`].
//! 4. **Phi placement**: [`compute_phi_vars`] using the iterated
//!    dominance frontier algorithm.
//! 5. **Variable definition extraction**: [`defs_of`] extracts variable
//!    names defined by an IR statement.
//!
//! The full SSA rename pass ([`build_ssa`]) and variable-use scanner
//! ([`uses_of`]) are now implemented, completing the SSA construction
//! pipeline. The rename pass walks the dominator tree, assigns SSA
//! versions to variable definitions and uses, and fills in phi-node
//! incoming edges.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};

use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use tcl_registry::CommandRegistry;

use crate::cfg::{self, BlockId};
use crate::ir::{CommandTokens, Statement, WordExpr, WordPart};
use crate::script_mentions::ScriptMentions;
use crate::var_refs::{VarReferenceScanner, VarScanOptions};

/// SSA version number — each definition of a variable gets a unique version.
pub type Version = u32;

/// Interned identifier for an SSA variable name.
///
/// Variable names (`"x"`, `"::ns::count"`, `"arr"`, …) are interned per
/// [`SsaFunction`] into a dense `u32` index so the hot per-statement SSA and
/// dataflow maps (`defs` / `uses`, `entry_versions` / `exit_versions`, the
/// taint / SCCP / type lattices keyed by [`ValueKey`]) key on a cheap copyable
/// id instead of hashing and cloning the name string. The `u32` reflects
/// first-seen order during SSA construction, so [`Symbol`]'s `Ord` is that
/// first-seen order — a deterministic ordering; no analysis relies on
/// variable names being in lexicographic order.
///
/// Resolve a symbol back to its display name with [`SsaFunction::var_name`],
/// and a name to its symbol (when interned) with [`SsaFunction::var_symbol`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Symbol(pub u32);

/// Key identifying a specific SSA value: `(variable symbol, version)`.
pub type ValueKey = (Symbol, Version);

// SSA data structures

/// A phi node merging variable versions at a control-flow join.
///
/// `incoming` maps each predecessor block to the variable version that
/// flows in from that edge.
#[derive(Debug, Clone, PartialEq)]
pub struct Phi {
    /// Variable, as an interned [`Symbol`]. Resolve the display name with
    /// [`SsaFunction::var_name`].
    pub name: Symbol,
    /// SSA version assigned by this phi.
    pub version: Version,
    /// Predecessor block → incoming version.
    pub incoming: HashMap<BlockId, Version>,
}

/// An IR statement annotated with SSA version numbers.
///
/// `uses` maps each variable read by the statement to the
/// SSA version in scope. `defs` maps each variable written
/// to its newly assigned version. Both key on the interned
/// variable [`Symbol`]; resolve a symbol's display name with
/// [`SsaFunction::var_name`].
#[derive(Debug, Clone, PartialEq)]
pub struct SsaStatement {
    /// The underlying IR statement.
    pub statement: Statement,
    /// Variables read: symbol → SSA version.
    pub uses: HashMap<Symbol, Version>,
    /// Variables written: symbol → SSA version.
    pub defs: HashMap<Symbol, Version>,
    /// The subset of [`Self::defs`] that are *synthetic* array-element
    /// writes, not writes the statement performs itself: the base refresh
    /// alongside an element write (`set arr(k) v` also defs `arr`), and the
    /// element fan of a dynamic-key / whole-array write (`set arr($i) v`
    /// defs every known `arr(*)`). Type inference **joins** across a
    /// may-def (old type ⊔ written value); write-sensitive passes (shimmer
    /// oscillation, dead-store) must not count one as a real write.
    pub may_defs: HashSet<Symbol>,
    /// The subset of [`Self::uses`] that are [`UseClass::Quoted`] — carried
    /// only by a brace-quoted word this statement does not substitute. The
    /// use is real for liveness (the text may be evaluated later) but is not
    /// a read *here*, so read-before-set must ignore it. See [`UseClass`].
    pub quoted_uses: HashSet<Symbol>,
    /// The subset of [`Self::uses`] that are [`UseClass::Name`] — reached by
    /// naming the cell (`incr a`, `append a x`, `info exists a`, `unset a`)
    /// rather than by substituting a `$a` word. As real a read as any other,
    /// but with no operand for a value-forwarding pass to rewrite; carried
    /// through to [`crate::def_use::UseKind::VariableName`].
    pub name_only_uses: HashSet<Symbol>,
}

/// How a statement consumes a variable reference.
///
/// Tcl substitutes `$name` in a bare or `"`-quoted word, and never in a
/// brace-quoted one: `puts {$y}` prints the two characters `$y` and reads
/// nothing (tclsh 9.0.4 / 8.6.16 agree, and `puts {$y}` succeeds with `y`
/// undefined). A braced word's contents may still be *evaluated* — by
/// `expr`, by `if`, by an `after` callback, by an unknown definer — but when
/// and in which frame is the callee's business.
///
/// The two consumers of the use set need opposite conservatism about that
/// word, which is why the use is classified rather than present-or-absent:
///
/// - liveness / dead-store (W211, W220, store elimination) must assume the
///   word **may** be evaluated, so the use must exist;
/// - read-before-set (W210) must assume it **may not** be, or may be
///   evaluated in a frame that binds the name, so it must not claim the read.
///
/// Filtering at either end breaks the other: dropping the use resurrects
/// `W211 set but never used` on `set a(k) 1; puts {$a(k)}`, and recording the
/// name as a self-initialising def deletes the feeding store outright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UseClass {
    /// Substituted at this call site, or evaluated by the callee in this same
    /// frame (an [`ArgRole::Expr`](tcl_registry::ArgRole::Expr) /
    /// [`ArgRole::Body`](tcl_registry::ArgRole::Body) word). A genuine read,
    /// here and now.
    Substituted,
    /// Carried only inside a brace-quoted word this call site does not
    /// substitute and that nothing evaluates in this frame — see
    /// [`braced_word_class`] for the three kinds a braced word falls into and
    /// which of them land here. Kept as a use so liveness stays conservative;
    /// ignored by read-before-set.
    Quoted,
    /// Named rather than substituted: the statement reaches the cell through a
    /// variable-*name* argument — `incr a`, `append a x`, `info exists a`,
    /// `unset a` — with no `$a` word anywhere in it.
    ///
    /// As definite a read as [`Self::Substituted`], and read-before-set must
    /// treat it as one: `incr a` really does read `a`. What separates it is
    /// that there is **no operand to rewrite**. A value-forwarding pass that
    /// splices a literal over such a use destroys the statement — the reaching
    /// literal of `a` is `1`, and `incr 1` is neither an increment nor a
    /// command. [`UseKind::VariableName`] is how the def-use
    /// chains carry that distinction to those passes.
    Name,
}

/// A CFG basic block in SSA form.
///
/// `entry_versions` / `exit_versions` record which SSA version
/// of each variable is live at the start and end of the block,
/// keyed by the interned variable [`Symbol`].
#[derive(Debug, Clone, PartialEq)]
pub struct SsaBlock {
    /// Block name.
    pub name: String,
    /// Phi nodes at the start of this block.
    pub phis: Vec<Phi>,
    /// SSA-annotated statements.
    pub statements: Vec<SsaStatement>,
    /// Variable versions at block entry: symbol → version.
    pub entry_versions: HashMap<Symbol, Version>,
    /// Variable versions at block exit: symbol → version.
    pub exit_versions: HashMap<Symbol, Version>,
}

impl SsaBlock {
    /// Locate the point before any effects summarized for this condition.
    pub(crate) fn condition_start(
        &self,
        condition: tcl_lexer::Span,
        owner: tcl_lexer::Span,
    ) -> ConditionStart<'_> {
        use crate::ir::SyntheticMarker;

        let mut markers = self.statements.iter().enumerate().filter(|(_, stmt)| {
            let span = stmt.statement.span();
            (span == owner || span == condition) && stmt.statement.synthetic_marker().is_some()
        });
        let Some((index, marker)) = markers.next() else {
            return ConditionStart::AtTerminator;
        };
        if marker.statement.synthetic_marker() == Some(SyntheticMarker::Condition)
            && index + 1 == self.statements.len()
        {
            ConditionStart::BeforeMarker(index, marker)
        } else {
            ConditionStart::Ambiguous
        }
    }
}

/// Where the block stores the incoming SSA state for a source-backed condition.
pub(crate) enum ConditionStart<'a> {
    /// The condition has no synthetic effects at its source boundary.
    AtTerminator,
    /// One final condition marker belongs to this source boundary.
    BeforeMarker(usize, &'a SsaStatement),
    /// Other or earlier markers obscure that boundary.
    Ambiguous,
}

/// Complete SSA representation of one Tcl procedure or top-level script.
///
/// Includes the dominator tree and dominance frontier so that
/// downstream passes (SCCP, liveness) do not need to recompute them.
#[derive(Debug, Clone, PartialEq)]
pub struct SsaFunction {
    /// Procedure name.
    pub name: String,
    /// Entry block id.
    pub entry: BlockId,
    /// SSA blocks keyed by block id.
    pub blocks: HashMap<BlockId, SsaBlock>,
    /// Fresh scalar versions where a call to code the module cannot see sits
    /// ([`crate::ir::SyntheticMarker::UnseenCall`]), for the names live past
    /// it. These are value effects, separate from executable writes and
    /// statement use/def evidence: the binding behind a fresh version is the
    /// one before the marker ([`Self::binding_version`]).
    pub value_clobbers: ValueClobbers,
    /// Binding version for each (symbol, fresh version) from a clobber,
    /// with chains of clobbers already resolved by the rename walk.
    clobber_bindings: FxHashMap<(Symbol, Version), Version>,
    /// Immediate dominator: block → parent (None for entry).
    pub idom: HashMap<BlockId, Option<BlockId>>,
    /// Dominance frontier: block → frontier blocks.
    pub dominance_frontier: HashMap<BlockId, Vec<BlockId>>,
    /// Dominator tree: block → children.
    pub dominator_tree: HashMap<BlockId, Vec<BlockId>>,
    /// Block-name interner copied from the source CFG, so an
    /// [`SsaFunction`]-only consumer can still resolve a [`BlockId`] to its
    /// display name. Names indexed by [`BlockId`]`.0`, in creation order.
    block_names: Vec<String>,
    /// Variable-name interner: names indexed by [`Symbol`]`.0`, in first-seen
    /// order during SSA construction. Resolves a [`Symbol`] back to the
    /// display name needed for diagnostics and serialised output.
    var_names: Vec<String>,
    /// Reverse interner index: variable name → its [`Symbol`].
    var_to_symbol: FxHashMap<String, Symbol>,
    /// Every version a name holds where a call to code the module cannot see
    /// sits ([`crate::ir::SyntheticMarker::UnseenCall`]): the code that call
    /// reaches may read it, so a store to it is observed. What the code writes
    /// is the fresh version after the marker ([`Self::value_clobbers`]).
    unseen_call_versions: HashSet<(Symbol, Version)>,
    /// The versions a diagnostic counts as read by such a call: a store in a
    /// branch that only a merge placed for the call brings to it is not one,
    /// unless the call names the variable or may alias it.
    apparent_call_versions: HashSet<(Symbol, Version)>,
    /// The merges placed only for such a call, or for an assignment that may
    /// run another command: nothing the source shows reads them.
    call_merges: HashSet<(Symbol, Version)>,
    /// Reads of a cell another spelling of the same frame may have written
    /// ([`crate::cell_reads`]).
    pub(crate) cell_reads: crate::cell_reads::CellReads,
    /// The spellings that may name one cell at some branch, each with the
    /// spelling of a write to it.
    pub(crate) cell_ties: HashSet<(Symbol, Symbol)>,
    /// The links its statements make to global and namespace variables.
    pub(crate) frame_links: Vec<crate::cell_reads::FrameLink>,
    /// The scripts its statements' substitutions hold, for the taint solve.
    pub(crate) nested: crate::taint::NestedCache,
}

/// Analysis value transitions: prior and fresh versions at each marker.
pub type ValueClobbers = HashMap<BlockId, BlockValueClobbers>;

/// Per-marker prior and fresh versions within one basic block.
pub type BlockValueClobbers = HashMap<usize, HashMap<Symbol, (Version, Version)>>;

type UnseenCallClobberNames = HashMap<BlockId, HashMap<usize, Vec<String>>>;

/// Per-[`SsaFunction`] variable-name interner.
///
/// Assigns each distinct variable name a dense [`Symbol`] in first-seen order
/// and resolves a symbol back to its name. The SSA builder threads one of
/// these while renaming and hands its tables to the finished [`SsaFunction`].
#[derive(Debug, Default, Clone)]
struct VarInterner {
    names: Vec<String>,
    to_symbol: FxHashMap<String, Symbol>,
}

impl VarInterner {
    /// Intern `name`, returning its [`Symbol`]. Assigns the next dense id the
    /// first time a name is seen and returns the existing id on re-interning.
    fn intern(&mut self, name: &str) -> Symbol {
        if let Some(&sym) = self.to_symbol.get(name) {
            return sym;
        }
        let sym = Symbol(u32::try_from(self.names.len()).expect("SSA var count fits in u32"));
        self.names.push(name.to_owned());
        self.to_symbol.insert(name.to_owned(), sym);
        sym
    }
}

impl SsaStatement {
    /// Whether the statement is a loop header or a handler's binding that may
    /// keep `sym` as it is, and reads nothing of it.
    pub(crate) fn only_keeps(&self, sym: Symbol) -> bool {
        self.quoted_uses.contains(&sym)
            && self.defs.contains_key(&sym)
            && may_keep_its_names(&self.statement)
    }
}

impl SsaFunction {
    /// The loop header `site` stands at when it only keeps `sym`
    /// ([`SsaStatement::only_keeps`]).
    pub(crate) fn keeping_header(
        &self,
        site: &crate::def_use::UseSite,
        sym: Symbol,
    ) -> Option<&SsaStatement> {
        if site.class != UseClass::Quoted {
            return None;
        }
        let index = usize::try_from(site.statement_index).ok()?;
        self.blocks
            .values()
            .find(|block| block.name == site.block)?
            .statements
            .get(index)
            .filter(|statement| statement.only_keeps(sym))
    }

    /// A trivial SSA shell — no blocks, no dominance information — used when
    /// the complexity guard skips the expensive SSA build for an oversized
    /// body. Downstream dataflow passes run over zero blocks (a cheap no-op),
    /// and the compilation-unit builder flags the function so per-proc
    /// diagnostic passes skip it entirely.
    #[must_use]
    pub fn trivial(name: impl Into<String>, entry: BlockId, block_names: Vec<String>) -> Self {
        Self {
            name: name.into(),
            entry,
            blocks: HashMap::new(),
            value_clobbers: HashMap::new(),
            clobber_bindings: FxHashMap::default(),
            idom: HashMap::new(),
            dominance_frontier: HashMap::new(),
            dominator_tree: HashMap::new(),
            block_names,
            var_names: Vec::new(),
            var_to_symbol: FxHashMap::default(),
            unseen_call_versions: HashSet::new(),
            apparent_call_versions: HashSet::new(),
            call_merges: HashSet::new(),
            cell_reads: HashMap::new(),
            cell_ties: HashSet::new(),
            frame_links: Vec::new(),
            nested: crate::taint::NestedCache::default(),
        }
    }

    /// Whether version `version` of `sym` is the one the name holds at a call
    /// to code the module cannot see: that code may have read it, so no store
    /// to it is dead before the call. What the code may have written is the
    /// fresh version the marker leaves ([`Self::value_clobbers`]).
    #[must_use]
    pub fn is_observed_by_unseen_call(&self, sym: Symbol, version: Version) -> bool {
        self.unseen_call_versions.contains(&(sym, version))
    }

    /// [`Self::is_observed_by_unseen_call`] for a name spelled out.
    #[must_use]
    pub fn name_is_observed_by_unseen_call(&self, name: &str, version: Version) -> bool {
        self.var_to_symbol
            .get(name)
            .is_some_and(|&sym| self.is_observed_by_unseen_call(sym, version))
    }

    /// Whether a diagnostic counts version `version` of `name` as read by a
    /// call to code the module cannot see. The optimiser asks the stricter
    /// [`Self::is_observed_by_unseen_call`].
    #[must_use]
    pub fn is_apparently_read_by_unseen_call(&self, name: &str, version: Version) -> bool {
        self.var_to_symbol
            .get(name)
            .is_some_and(|&sym| self.apparent_call_versions.contains(&(sym, version)))
    }

    /// Whether version `version` of `name` is a merge placed only for a call to
    /// code the module cannot see.
    #[must_use]
    pub fn is_call_merge(&self, name: &str, version: Version) -> bool {
        self.var_to_symbol
            .get(name)
            .is_some_and(|&sym| self.call_merges.contains(&(sym, version)))
    }

    /// Executable version behind analysis-only scalar clobbers. Binding and
    /// provenance domains use this lineage; scalar values use the fresh key.
    #[must_use]
    pub fn binding_version(&self, symbol: Symbol, version: Version) -> Version {
        self.clobber_bindings
            .get(&(symbol, version))
            .copied()
            .unwrap_or(version)
    }

    /// Intern variable `name`, returning its [`Symbol`].
    ///
    /// Assigns the next dense id (first-seen order) the first time a name is
    /// seen and returns the existing id on re-interning, so a symbol is stable
    /// for the life of the function. Used by tests and consumers that build a
    /// fresh SSA function by hand.
    pub fn intern_var(&mut self, name: &str) -> Symbol {
        if let Some(&sym) = self.var_to_symbol.get(name) {
            return sym;
        }
        let sym = Symbol(u32::try_from(self.var_names.len()).expect("SSA var count fits in u32"));
        self.var_names.push(name.to_owned());
        self.var_to_symbol.insert(name.to_owned(), sym);
        sym
    }

    /// The display name of variable [`Symbol`] `sym`.
    ///
    /// # Panics
    /// Panics if `sym` was not produced by this function's variable interner.
    #[must_use]
    pub fn var_name(&self, sym: Symbol) -> &str {
        &self.var_names[sym.0 as usize]
    }

    /// Whether the def of `name` recorded at (`block_name`, `stmt_idx`) is a
    /// **synthetic** array-element may-def ([`SsaStatement::may_defs`]) — the
    /// base refresh of an element write, or the element fan of a dynamic-key
    /// / whole-array write — rather than a write the statement performs
    /// itself. Unused-variable / dead-store reporting skips these: the user
    /// wrote one assignment, not one per fanned symbol. A `set n` that may run
    /// another command than the builtin still spells its write.
    #[must_use]
    pub fn is_synthetic_def(&self, block_name: &str, stmt_idx: i32, name: &str) -> bool {
        let Some(sym) = self.var_symbol(name) else {
            return false;
        };
        let Ok(idx) = usize::try_from(stmt_idx) else {
            return false;
        };
        self.blocks
            .values()
            .find(|b| b.name == block_name)
            .and_then(|b| b.statements.get(idx))
            .is_some_and(|st| st.may_defs.contains(&sym) && !spells_target(&st.statement, name))
    }

    /// The [`Symbol`] a variable name resolves to, if it was interned during
    /// SSA construction. Returns `None` for a name that is not an SSA variable
    /// of this function — a lookup of such a name in any [`ValueKey`]-keyed map
    /// is a miss, which is the correct "no fact" answer.
    #[must_use]
    pub fn var_symbol(&self, name: &str) -> Option<Symbol> {
        self.var_to_symbol.get(name).copied()
    }

    /// The interned variable names, indexed by [`Symbol`]`.0` (first-seen order).
    #[must_use]
    pub fn var_names(&self) -> &[String] {
        &self.var_names
    }

    /// The display name of block `id`.
    ///
    /// # Panics
    /// Panics if `id` is outside this function's interner range.
    #[must_use]
    pub fn block_name(&self, id: BlockId) -> &str {
        &self.block_names[id.0 as usize]
    }

    /// The interned block names, indexed by [`BlockId`]`.0`.
    #[must_use]
    pub fn block_names(&self) -> &[String] {
        &self.block_names
    }

    /// The [`BlockId`] a block name resolves to, if interned. Linear scan over
    /// the (per-function, small) name table.
    #[must_use]
    pub fn block_id(&self, name: &str) -> Option<BlockId> {
        self.block_names
            .iter()
            .position(|n| n == name)
            .map(|i| BlockId(u32::try_from(i).expect("block count fits in u32")))
    }

    /// Build the O(1)-query dominance index for this function
    /// ([`DominatorIntervals`]).  One O(V) walk; build it once per function
    /// and reuse it for every query.
    #[must_use]
    pub fn dominator_intervals(&self) -> DominatorIntervals {
        DominatorIntervals::build(self)
    }
}

/// Dominator-tree DFS interval numbering: answers `dominates(a, b)` in O(1).
///
/// The straightforward answer walks `b`'s immediate-dominator chain looking
/// for `a`, which is O(depth) with a hash lookup per hop — and on a flat
/// N-branch dispatch chain the idom chain *is* the whole function, so a
/// per-block-pair loop over it is O(V²).  A pre-order DFS of
/// the dominator tree instead assigns every block a half-open `[enter, exit)`
/// interval that contains exactly its dominator-tree subtree, and `a`
/// dominates `b` iff `b`'s interval nests inside `a`'s.
///
/// Blocks outside the dominator forest (unreachable, hence absent from
/// `idom`) have no interval and dominate nothing but themselves — the same
/// answer the chain walk gives, since it runs out of parents.
#[derive(Debug, Clone, Default)]
pub struct DominatorIntervals {
    /// `(enter, exit)` per block, indexed by [`BlockId`]`.0`.  `None` for a
    /// block the DFS never reached.
    intervals: Vec<Option<(u32, u32)>>,
}

impl DominatorIntervals {
    /// Number `ssa`'s dominator forest.
    ///
    /// Children are derived from `idom` rather than read off
    /// [`SsaFunction::dominator_tree`], so the index is correct for any
    /// function whose `idom` is populated (including hand-built test
    /// fixtures that never ran the tree builder).
    ///
    /// The DFS starts at the entry block and then picks up any other root
    /// (a block whose `idom` is `None`), so a forest with more than one root
    /// is numbered in full rather than silently losing a component.
    #[must_use]
    fn build(ssa: &SsaFunction) -> Self {
        let slots = ssa
            .idom
            .iter()
            .flat_map(|(id, parent)| [Some(*id), *parent])
            .flatten()
            .map(|b| b.0 as usize + 1)
            .chain(std::iter::once(ssa.block_names.len()))
            .max()
            .unwrap_or(0);
        let mut intervals = vec![None; slots];
        if ssa.idom.is_empty() {
            return Self { intervals };
        }
        let mut children: Vec<Vec<BlockId>> = vec![Vec::new(); slots];
        let mut roots: Vec<BlockId> = Vec::new();
        for (id, parent) in &ssa.idom {
            match parent {
                Some(p) => children[p.0 as usize].push(*id),
                None if *id != ssa.entry => roots.push(*id),
                None => {}
            }
        }
        for kids in &mut children {
            kids.sort_unstable();
        }
        roots.sort_unstable();
        if ssa.idom.contains_key(&ssa.entry) {
            roots.insert(0, ssa.entry);
        }

        let mut counter: u32 = 0;
        // Explicit stack of `(block, next child index)` — an iterative
        // pre-order DFS, so a deep dominator chain cannot blow the stack.
        let mut stack: Vec<(BlockId, usize)> = Vec::new();
        for root in roots {
            if intervals[root.0 as usize].is_some() {
                continue;
            }
            intervals[root.0 as usize] = Some((counter, counter));
            counter += 1;
            stack.push((root, 0));
            while let Some((node, child_idx)) = stack.pop() {
                let kids = &children[node.0 as usize];
                if child_idx < kids.len() {
                    stack.push((node, child_idx + 1));
                    let child = kids[child_idx];
                    if intervals[child.0 as usize].is_none() {
                        intervals[child.0 as usize] = Some((counter, counter));
                        counter += 1;
                        stack.push((child, 0));
                    }
                } else if let Some((_, exit)) = intervals[node.0 as usize].as_mut() {
                    *exit = counter;
                }
            }
        }
        Self { intervals }
    }

    /// True when `ancestor` dominates `node` (a block dominates itself).
    #[must_use]
    pub fn dominates(&self, ancestor: BlockId, node: BlockId) -> bool {
        if ancestor == node {
            return true;
        }
        let (Some(Some((a_enter, a_exit))), Some(Some((n_enter, n_exit)))) = (
            self.intervals.get(ancestor.0 as usize),
            self.intervals.get(node.0 as usize),
        ) else {
            return false;
        };
        *a_enter <= *n_enter && *n_exit <= *a_exit
    }
}

/// CFG block ceiling above which deep analysis (SSA / dataflow) is skipped.
///
/// A pathologically large body — almost always machine-generated, e.g. a
/// tens-of-thousands-of-block nested-if dispatch tree — would cost seconds of
/// SSA + SCCP / type / taint / liveness dataflow for near-zero useful
/// findings, and an unbounded analysis also lets interprocedural summaries
/// grow over-optimistic on adversarial input.
pub const COMPLEXITY_GUARD_BLOCKS: usize = 20_000;

/// Body-size (bytes) ceiling for the deep-analysis complexity guard. A flat
/// generated command list is block-light — so [`COMPLEXITY_GUARD_BLOCKS`]
/// never fires — yet byte-huge, and the O(blocks·vars) SSA walk plus
/// SCCP / taint / liveness still costs seconds. The ceiling is 256 KiB.
pub const DEEP_ANALYSIS_BODY_BYTES: usize = 262_144;

/// True when `func` is large enough that deep analysis (SSA / dataflow) is
/// skipped. This is the block-count half of the guard; the body-byte half is
/// applied by the compilation-unit builder, which has the body span.
#[must_use]
pub fn is_complexity_guarded(func: &cfg::Function) -> bool {
    func.blocks.len() > COMPLEXITY_GUARD_BLOCKS
}

// Variable definition extraction

/// Extract variable names defined by an IR statement.
///
/// Handles assignments (`set`, `incr`), call defs, `trace add variable`
/// (via registry roles when `registry` is supplied), and `dict for`/
/// `dict map` barriers.
///
/// Pass `Some(&CommandRegistry)` when available so barrier defs route
/// through the registry's `ArgRole::VarWrite` query; pass
/// `None` for the string-match fallback used by the unit-test
/// helpers.
#[must_use]
pub fn defs_of(stmt: &Statement) -> Vec<String> {
    if !stmt.is_executable_invocation() {
        return Vec::new();
    }
    defs_of_with_registry(stmt, None)
}

/// Whether a barrier's command is an ensemble loop subcommand whose first
/// argument is the iteration-variable list (`::tcl::dict::for` / `::map`,
/// `::tcl::array::for`). Resolved from the registry's `loop_list_header`
/// flag on the subcommand: the barrier name's last segment is the
/// subcommand, the one before it the base command (`… ::tcl::dict::for` →
/// `dict for`). Callers without a registry (test helpers) fall back to the
/// suffix heuristic, mirroring the trace fallback below.
fn barrier_is_loop_list_header(command: &str, registry: Option<&CommandRegistry>) -> bool {
    let Some(registry) = registry else {
        return command.ends_with("::for") || command.ends_with("::map");
    };
    let segments = crate::naming::qualifier_segments(command.as_bytes());
    let [.., base, sub] = segments.as_slice() else {
        return false;
    };
    let (Ok(base), Ok(sub)) = (std::str::from_utf8(base), std::str::from_utf8(sub)) else {
        return false;
    };
    registry
        .get(base)
        .and_then(|spec| spec.resolve_subcommand(sub))
        .is_some_and(|sub| sub.loop_list_header)
}

/// Whether an IR assignment target `name` (as written) is a *dynamic* write
/// target — its variable name is computed at runtime from a substitution
/// (`set $p …`, `set ${tok} …`, `set a$b(k) …`).  Such a target is opaque
/// (no static def) and *reads* the substituted name-bearing variable(s).
///
/// A leading `$`
/// marks a substituted write-target name, and a substitution in the array
/// *base* (`a$b(k)`) is dynamic too.  A bare array element (`arr($i)`) keeps
/// its static base `arr` (only the index is dynamic), so it is **not** a
/// dynamic target here.
///
/// `braced_literal` is the statement's own `name_braced` flag: a brace-quoted
/// word (`set {$n} 1`) substitutes nothing, so its `$` is part of a perfectly
/// static name and the target is **not** dynamic.  Reading the name text
/// alone calls it dynamic, withholds the def, and records a read of `n` — a
/// `W210 Variable 'n' is read before it is set` on code that never mentions
/// `n`.
#[must_use]
pub fn is_dynamic_write_target(name: &str, braced_literal: bool) -> bool {
    if braced_literal {
        return false;
    }
    if name.starts_with('$') {
        return true;
    }
    let base = match name.find('(') {
        Some(i) => &name[..i],
        None => name,
    };
    base.is_empty() || base.contains('$') || base.contains('[')
}

/// Whether a loop-variable-list word is **static** — its source performs no
/// substitution, so the word's text *is* the Tcl list of names the loop binds.
///
/// Dynamism is a property of the source word's *kind*, not of the bytes in its
/// value — the same rule the neighbouring `VarWrite` path applies via
/// [`CommandTokens::arg_is_braced_literal`].  A brace-quoted word substitutes
/// nothing, so `foreach {{$x}} {*}$spec {puts ${$x}}` binds the perfectly legal
/// variable named `$x`; testing the reconstructed word text for `$` / `[`
/// drops that name from the barrier's def set and reports a phantom
/// `W210 Variable '$x' is read before it is set` on code `tclsh` runs happily.
/// A word that really does substitute
/// (`foreach $names …`, `foreach [names] …`, `foreach {*}$spec …`) names
/// nothing statically and contributes no def.
///
/// `text` is only consulted when the statement carries no structured word for
/// this argument — a synthetic or lossy token snapshot, where the kind is
/// unknown and the conservative text test is the best available answer.
fn loop_var_list_word_is_static(word: Option<&WordExpr>, text: &str) -> bool {
    match word {
        Some(WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }) => true,
        Some(
            WordExpr::Variable { .. }
            | WordExpr::CommandSubstitution { .. }
            | WordExpr::Expand { .. },
        ) => false,
        // A compound word is static exactly when every part is text: a quoted
        // (`"a b"`) or backslash-escaped (`a\ b`) var-list substitutes nothing,
        // while any `$` / `[` part makes the whole word dynamic.
        Some(WordExpr::Template { parts, .. }) => parts
            .iter()
            .all(|part| matches!(part, WordPart::Text { .. })),
        Some(WordExpr::Opaque { .. }) | None => !text.contains('$') && !text.contains('['),
    }
}

/// The defs a `Statement::Barrier` contributes under the registry — its
/// loop-variable lists plus its `ArgRole::VarWrite` targets.
///
/// Skips *scope-alias* commands (`global`, `variable`, `upvar`) whose variable
/// bindings are tracked separately by the `var_scoping` pass; without the skip
/// we'd produce partial defs for the vararg forms (`global x y z` would mark
/// only `x`).  The discriminator is `CREATES_SCOPE_ALIAS`, *not*
/// `CREATES_DYNAMIC_BARRIER`: `trace` is a dynamic barrier but not a scope
/// alias, so `trace add variable x` must still surface its `VarWrite` def.
fn registry_barrier_defs(
    reg: &CommandRegistry,
    command: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
) -> Vec<String> {
    use tcl_registry::{ArgRole, Traits};

    let spec = reg.get(command);
    if spec.is_some_and(|spec| spec.traits.contains(Traits::CREATES_SCOPE_ALIAS)) {
        return Vec::new();
    }
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    // Loop variables (`ArgRole::LoopVarList` — `foreach` / `lmap` var-lists,
    // `dict for` / `array for` key-value pairs).  A structured loop that stays
    // a barrier — `{*}` expansion among its words, a dynamic body — still
    // binds every variable its *literal* var-list words name, and its body is
    // scanned for reads in this same frame, so without these defs a body read
    // of a loop variable reports W210 "read before it is set".
    // A dynamic var-list word (`foreach {*}$pairs …`) names nothing statically
    // and contributes no def — see [`loop_var_list_word_is_static`] for how
    // that verdict is reached.
    //
    // A **conditionally-bound** layout is excluded: `dict update dictVar key
    // varName … body` binds `varName` only when the key is present at runtime,
    // so it is not a definite def and the key-aware read-before-set harvester
    // owns it instead (`RepeatedArgLayout::conditional_binding`).
    let loop_vars_conditional = |repeated: &[tcl_registry::RepeatedArgLayout]| {
        repeated
            .iter()
            .any(|layout| layout.conditional_binding && layout.role == ArgRole::LoopVarList)
    };
    let conditional_loop_vars = spec.is_some_and(|spec| {
        args.first()
            .and_then(|first| spec.resolve_subcommand(first))
            .map_or_else(
                || loop_vars_conditional(spec.repeated_args),
                |sub| loop_vars_conditional(sub.repeated_args),
            )
    });
    let mut defs: Vec<String> = if conditional_loop_vars {
        Vec::new()
    } else {
        reg.arg_indices_for_role(command, &arg_strs, ArgRole::LoopVarList)
            .into_iter()
            .filter_map(|idx| args.get(idx).map(|word| (idx, word)))
            .filter(|(idx, word)| {
                loop_var_list_word_is_static(tokens.and_then(|t| t.words().get(idx + 1)), word)
            })
            .filter_map(|(_, word)| {
                tcl_syntax::word_rules::WordValueRules::of_profile(reg.profile())
                    .split_list(word)
                    .ok()
            })
            .flatten()
            .map(std::borrow::Cow::into_owned)
            .filter(|name| !name.is_empty())
            .collect()
    };
    defs.extend(
        reg.arg_indices_for_role(command, &arg_strs, ArgRole::VarWrite)
            .into_iter()
            .filter_map(|idx| {
                let word = args.get(idx)?;
                let braced = tokens.is_some_and(|t| t.arg_is_braced_literal(idx));
                Some(barrier_variable_key(
                    reg, command, &arg_strs, idx, word, braced,
                ))
            })
            .filter(|n| !n.is_empty()),
    );
    defs
}

fn barrier_variable_key(
    registry: &CommandRegistry,
    command: &str,
    args: &[&str],
    index: usize,
    word: &str,
    braced: bool,
) -> String {
    let name = crate::naming::element_var_name_braced(word, braced);
    if registry.option_variable_scope(command, args, index, registry.own_surface_query())
        == Some(tcl_registry::VariableScope::Global)
        && !name.starts_with("::")
    {
        format!("::{name}")
    } else {
        name.to_owned()
    }
}

/// Registry-aware `defs_of`.
///
/// Barrier defs route through
/// `ArgRole::VarWrite` instead of a hardcoded string-match.  The
/// registry-aware path also covers `::trace` and any future trace
/// alias spellings without code edits, plus skips
/// `creates_dynamic_barrier` specs (`global` / `variable` /
/// `upvar` are handled by `var_scoping`, not by SSA's per-arg
/// `VarWrite` walk).
#[must_use]
pub fn defs_of_with_registry(stmt: &Statement, registry: Option<&CommandRegistry>) -> Vec<String> {
    if !stmt.is_executable_invocation() {
        return Vec::new();
    }
    match stmt {
        Statement::AssignConst {
            name, name_braced, ..
        }
        | Statement::AssignExpr {
            name, name_braced, ..
        }
        | Statement::AssignValue {
            name, name_braced, ..
        }
        | Statement::Incr {
            name, name_braced, ..
        } => {
            // A write-target whose *name* is value-substituted (`set $p …`,
            // `set ${tok}(k) …`) denotes the variable named by the
            // substitution's value — a place that cannot be pinned down, so it
            // is **not** a static def of the name-bearing variable.  `uses_of`
            // records the name read separately.  A brace-quoted target
            // (`set {$n} 1`) substitutes nothing — it is a static def of the
            // variable literally named `$n`.
            if is_dynamic_write_target(name, *name_braced) {
                return Vec::new();
            }
            // A constant-keyed array element defs its own variable
            // (`arr(k)`); a dynamic key stays on the base (the rename walk
            // fans the def over the array's known elements).
            vec![crate::naming::element_var_name_braced(name, *name_braced).to_owned()]
        }
        // What the callees an opaque `switch`'s arms call write, and what a
        // call to a command the module cannot see reads, are *may*-definitions
        // ([`switch_may_defs`]), never ones every path makes.
        Statement::Call { .. } if is_effect_marker(stmt) => Vec::new(),
        // A loop variable `a($i)` is some element of `a`.
        Statement::Call {
            defs,
            foreach_groups: Some(_),
            ..
        } => defs
            .iter()
            .map(|name| {
                if name.contains('(') && !is_dynamic_write_target(name, false) {
                    crate::naming::element_var_name(name).to_owned()
                } else {
                    name.clone()
                }
            })
            .collect(),
        Statement::Call { defs, .. } if !defs.is_empty() => defs.clone(),
        Statement::Barrier {
            command,
            args,
            tokens,
            ..
        } => {
            // Loop-header barriers (`::tcl::dict::for`/`::map`, `::tcl::array::for`
            // — any ensemble subcommand the registry marks `loop_list_header`):
            // args[0] is the iteration-variable list, so extract the names.
            // Resolved via the registry rather than a name-suffix match — a
            // user proc named `my::for` must NOT have its first argument
            // misread as loop variables.
            if !args.is_empty() && barrier_is_loop_list_header(command, registry) {
                // A loop var-list is a Tcl list, not whitespace-separated
                // source text.  Decode grouping and backslash substitutions so
                // `{one name}`, `"two name"`, and `three\ name` each define
                // one variable.  A malformed var-list makes the command fail
                // before its body runs, so it contributes no reaching defs.
                return tcl_syntax::word_rules::WordValueRules::of_profile(
                    registry.and_then(tcl_registry::CommandRegistry::profile),
                )
                .split_list(&args[0])
                .map_or_default(|names| {
                    names
                        .into_iter()
                        .map(std::borrow::Cow::into_owned)
                        .collect()
                });
            }
            if let Some(reg) = registry {
                let defs = registry_barrier_defs(reg, command, args, tokens.as_ref());
                if !defs.is_empty() {
                    return defs;
                }
            }
            // String-match fallback for callers without a registry
            // (test helpers).
            if command == "trace" && args.len() >= 3 && args[0] == "add" && args[1] == "variable" {
                return vec![crate::naming::element_var_name(&args[2]).to_owned()];
            }
            Vec::new()
        }
        // An opaque (glob/regexp/fall-through) `switch` definitely-defines a
        // variable only when *every reaching* path assigns it: there must be a
        // `default` arm (covering the no-match path) and the variable must be
        // *must-defined* in the default body and in every arm that has a body
        // (fall-through arms with no body delegate to a later body, already
        // covered). An arm that *cannot complete normally* (always
        // `return`s/`error`s/`tailcall`s/…) never reaches the code after the
        // switch, so it is excluded from the intersection (FP-RBS-14). This
        // reproduces the phi the expanded arm blocks would build, conservatively
        // — a variable only *conditionally* assigned inside an arm is not
        // claimed, so we never hide a genuine read-before-set. The expanded
        // (exact, non-fall-through) switch never reaches here; its arm defs come
        // from the real per-block statements. Shares the "flow facts"
        // definite-assignment helpers with the CFG builder (`cfg_builder`), so
        // both layers agree on "cannot complete normally".
        Statement::Switch {
            default_body: Some(_),
            ..
        } => crate::cfg_builder::switch_must_defines(stmt, registry)
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// The names an opaque `switch`'s arm bodies may write, destroy or declare
/// beyond the ones every path through it defines
/// ([`defs_of_with_registry`]).
///
/// A `-glob`, `-regexp`, `-nocase`, fall-through or `case` statement keeps its
/// arm bodies inline, so no block of the CFG holds a write inside one, and
/// this walk is the only place that says `q* { set go 0 }` may leave `go` at
/// 0 where the statement began with 1. A name written anywhere in an arm —
/// however deeply nested, in a command's own words or in a `[…]` substitution
/// one of them carries, and whichever command writes it (`incr`, `append`,
/// `lappend`, `lset`, `dict set`, `array set`, `unset`, a `regexp`'s match
/// variable) — is a *may*-def: the statement leaves it as it was when no arm
/// runs, so the rename walk gives it a version that reads its
/// prior one, the solver joins the two, and existence is unknown afterwards.
/// The statement the CFG builder puts after such a `switch` for the names a
/// callee its arms call writes ([`crate::ir::SyntheticMarker::ArmWrites`])
/// states them as its own definitions, and they are may-definitions too.
/// Every other statement kind returns nothing.
pub(crate) fn switch_may_defs(stmt: &Statement, registry: &CommandRegistry) -> Vec<String> {
    if let Statement::Call { defs, .. } = stmt
        && is_effect_marker(stmt)
    {
        return defs
            .iter()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
    }
    let Statement::Switch {
        arms, default_body, ..
    } = stmt
    else {
        return Vec::new();
    };
    let mut written = BTreeSet::new();
    for body in arms
        .iter()
        .filter_map(|arm| arm.body.as_ref())
        .chain(default_body.as_ref())
    {
        nested_writes(body, registry, &mut written);
    }
    for name in defs_of_with_registry(stmt, Some(registry)) {
        written.remove(&name);
    }
    written.into_iter().collect()
}

/// Whether `stmt` assigns to `name` without reading it: a use of the name there
/// says only that another command may run in its place.
pub(crate) fn only_assigns(stmt: &Statement, name: &str, registry: &CommandRegistry) -> bool {
    let mut scanner = VarReferenceScanner::for_registry(VarScanOptions::default(), registry);
    spells_target(stmt, name)
        && !uses_of(stmt, &mut scanner, registry)
            .iter()
            .any(|read| read == name)
}

/// Whether `stmt` is an assignment to `name` itself.
fn spells_target(stmt: &Statement, name: &str) -> bool {
    matches!(
        stmt,
        Statement::AssignConst { name: target, .. }
            | Statement::AssignValue { name: target, .. }
            | Statement::AssignExpr { name: target, .. }
            | Statement::Incr { name: target, .. } if target == name
    )
}

/// The names `stmt` may write or leave as they were in `func`: those of
/// [`switch_may_defs`], and every name of a statement lowered from a builtin
/// that may run another command (`set n 5` where the namespace has its own
/// `set`, #3520), also in an arm of a `switch` kept whole.
fn may_defs_in(func: &cfg::Function, stmt: &Statement, registry: &CommandRegistry) -> Vec<String> {
    let mut names = switch_may_defs(stmt, registry);
    if !func.knows_module_bindings || func.rebound_command_bindings.is_empty() {
        return names;
    }
    let mut add = |stmt: &Statement| {
        if matches!(
            stmt,
            Statement::AssignConst { .. }
                | Statement::AssignValue { .. }
                | Statement::AssignExpr { .. }
                | Statement::Incr { .. }
        ) && func.rebound_command_bindings.contains(&stmt.span())
        {
            names.extend(defs_of_with_registry(stmt, Some(registry)));
        }
    };
    if matches!(stmt, Statement::Switch { .. }) {
        crate::ir::for_each_statement_in(stmt, &mut add);
    } else {
        add(stmt);
    }
    names
}

/// The bases a statement with arm may-definitions refreshes only because it
/// may write one of their elements: the array `set a(k) …` names in an
/// opaque `switch` arm or `catch` body, where the statement states no write
/// of the base itself ([`switch_may_defs`]). The rename walk gives each a
/// quoted read of its prior version, for liveness and the solver's join;
/// read-before-set reads such a base as the definition it is, never as a
/// name the statement may leave unset.
pub(crate) fn refreshed_bases(stmt: &Statement, registry: &CommandRegistry) -> Vec<String> {
    bases_refreshed_by(&switch_may_defs(stmt, registry))
}

/// The bases of the elements of `stated` that `stated` does not name itself.
fn bases_refreshed_by(stated: &[String]) -> Vec<String> {
    let mut bases: Vec<String> = stated
        .iter()
        .filter_map(|name| name.find('(').map(|open| name[..open].to_owned()))
        .filter(|base| !stated.contains(base))
        .collect();
    bases.sort();
    bases.dedup();
    bases
}

/// Every name any statement of `script`, however deeply nested, or any `[…]`
/// substitution in one of its words, may write.
pub(crate) fn nested_writes(
    script: &crate::ir::Script,
    registry: &CommandRegistry,
    out: &mut BTreeSet<String>,
) {
    out.extend(crate::ir_helpers::defs_from_ir_script(script));
    out.extend(collapsed_extra_defs(script, registry, 0));
    crate::ir::for_each_statement(script, &mut |inner| out.extend(writes_of(inner, registry)));
}

/// Every name `stmt` itself, or a `[…]` substitution in its words, may write.
pub(crate) fn writes_of(stmt: &Statement, registry: &CommandRegistry) -> BTreeSet<String> {
    use crate::ir_helpers::{
        evaluated_command_substitutions, variable_write_effects_from_commands,
    };
    let embedded = evaluated_command_substitutions(stmt, registry);
    let mut names = variable_write_effects_from_commands(embedded.all_commands(), registry).names;
    names.extend(defs_of_with_registry(stmt, Some(registry)));
    names.into_iter().collect()
}

// Dominator algorithms

/// Compute the dominator sets for all blocks in a CFG function.
///
/// Uses the iterative dataflow algorithm. Returns a map from block
/// name to the set of blocks that dominate it.
///
/// The fixpoint visits blocks in **reverse postorder** so that each
/// block is processed after the predecessors it depends on, which is
/// what makes the iteration converge in a small constant number of
/// passes for a reducible CFG instead of one pass per block.  Driving
/// the fixpoint off the reachable-block *set* (arbitrary hash order)
/// instead made convergence O(blocks) passes — pathological on a proc
/// body that lowers to a long chain of branches (e.g. a 700-way
/// `if {$x == N} {...}` dispatch), where it turned an O(N²) job into
/// O(N³) and stalled the analyser.
#[must_use]
pub fn compute_dominators(func: &cfg::Function) -> HashMap<BlockId, HashSet<BlockId>> {
    let reachable = func.reachable_blocks();
    let mut dom: HashMap<BlockId, HashSet<BlockId>> = HashMap::new();

    for id in func.blocks.keys() {
        if !reachable.contains(id) || *id == func.entry {
            dom.insert(*id, HashSet::from([*id]));
        } else {
            dom.insert(*id, reachable.clone());
        }
    }

    // Reverse postorder over blocks reachable from the entry — this is
    // exactly the reachable set, ordered so predecessors precede the
    // blocks that depend on them.
    let rpo = func.reverse_postorder();
    let preds = func.predecessors();
    let mut changed = true;
    while changed {
        changed = false;
        for id in &rpo {
            if *id == func.entry {
                continue;
            }
            let bn_preds: Vec<BlockId> = preds.get(id).map_or_default(|p| {
                p.iter()
                    .copied()
                    .filter(|p| reachable.contains(p))
                    .collect()
            });

            let new_dom = if bn_preds.is_empty() {
                HashSet::from([*id])
            } else {
                let mut inter = dom[&bn_preds[0]].clone();
                for p in &bn_preds[1..] {
                    inter = inter.intersection(&dom[p]).copied().collect();
                }
                inter.insert(*id);
                inter
            };

            if new_dom != dom[id] {
                dom.insert(*id, new_dom);
                changed = true;
            }
        }
    }
    dom
}

/// Compute immediate dominators directly via the Cooper-Harvey-Kennedy
/// "A Simple, Fast Dominance Algorithm".
///
/// Returns the same map shape as [`compute_idom`] (entry and
/// unreachable blocks map to `None`, every other reachable block to
/// `Some(parent)`), but **without** materialising the full dominator
/// *sets*: it works on reverse-postorder block indices and a single
/// `idom` pointer per block, so it is O(N·D) time and O(N) memory
/// rather than the O(N²) memory / O(N³) worst-case time of the
/// set-based [`compute_dominators`] + [`compute_idom`] pair.  This is
/// what keeps `build_ssa` bounded on pathologically large functions
/// (a single multi-thousand-branch generated proc would otherwise
/// exhaust memory building the dominator sets).
#[must_use]
pub(crate) fn compute_idom_fast(func: &cfg::Function) -> HashMap<BlockId, Option<BlockId>> {
    const UNDEF: usize = usize::MAX;

    // Shared iterative RPO — see `cfg::Function::reverse_postorder`.
    let rpo = func.reverse_postorder();
    let mut out: HashMap<BlockId, Option<BlockId>> = HashMap::new();
    for id in func.blocks.keys() {
        out.insert(*id, None);
    }
    if rpo.is_empty() {
        return out;
    }
    // Map block id → reverse-postorder index (entry == 0).
    let mut rpo_index: FxHashMap<BlockId, usize> =
        FxHashMap::with_capacity_and_hasher(rpo.len(), FxBuildHasher);
    for (i, n) in rpo.iter().enumerate() {
        rpo_index.insert(*n, i);
    }
    let preds = func.predecessors();

    let mut idom: Vec<usize> = vec![UNDEF; rpo.len()];
    idom[0] = 0; // entry is its own dominator (sentinel for the walk).

    // Walk up the idom tree from both nodes until they meet, using
    // RPO indices (a dominator always has a strictly smaller index).
    let intersect = |mut a: usize, mut b: usize, idom: &[usize]| -> usize {
        while a != b {
            while a > b {
                a = idom[a];
            }
            while b > a {
                b = idom[b];
            }
        }
        a
    };

    let mut changed = true;
    while changed {
        changed = false;
        // Skip the entry (index 0); process the rest in RPO order so
        // each block sees already-processed predecessors.
        for i in 1..rpo.len() {
            let mut new_idom = UNDEF;
            if let Some(ps) = preds.get(&rpo[i]) {
                for p in ps {
                    let Some(&pi) = rpo_index.get(p) else {
                        continue; // unreachable predecessor
                    };
                    if idom[pi] == UNDEF {
                        continue; // not processed yet this pass
                    }
                    new_idom = if new_idom == UNDEF {
                        pi
                    } else {
                        intersect(pi, new_idom, &idom)
                    };
                }
            }
            if new_idom != UNDEF && idom[i] != new_idom {
                idom[i] = new_idom;
                changed = true;
            }
        }
    }

    for (i, id) in rpo.iter().enumerate() {
        if i == 0 || idom[i] == UNDEF {
            out.insert(*id, None);
        } else {
            out.insert(*id, Some(rpo[idom[i]]));
        }
    }
    out
}

/// Compute immediate dominators from dominator sets.
///
/// The immediate dominator of a block is the closest strict dominator
/// (the one with the largest dominator set).
///
/// Retained as the reference set-based implementation that
/// [`compute_idom_fast`] (the production path) is cross-validated
/// against; see the `compute_idom_fast_matches_reference` test. Only
/// the fast path is used in production, so this is compiled for tests.
#[cfg(test)]
#[must_use]
pub(crate) fn compute_idom(
    func: &cfg::Function,
    dom: &HashMap<BlockId, HashSet<BlockId>>,
) -> HashMap<BlockId, Option<BlockId>> {
    let reachable = func.reachable_blocks();
    let mut idom: HashMap<BlockId, Option<BlockId>> = HashMap::new();

    for id in func.blocks.keys() {
        idom.insert(*id, None);
    }

    for id in &reachable {
        if *id == func.entry {
            continue;
        }
        let strict: HashSet<BlockId> = dom[id].iter().copied().filter(|d| d != id).collect();
        if strict.is_empty() {
            continue;
        }
        // The idom is the strict dominator with the largest dom set.
        let best = *strict.iter().max_by_key(|d| dom[*d].len()).unwrap();
        idom.insert(*id, Some(best));
    }
    idom
}

/// Compute the dominance frontier for each block.
///
/// A block `b` is in the dominance frontier of block `a` if `a`
/// dominates a predecessor of `b` but does not strictly dominate `b`.
#[must_use]
pub(crate) fn compute_dominance_frontier(
    func: &cfg::Function,
    idom: &HashMap<BlockId, Option<BlockId>>,
) -> HashMap<BlockId, HashSet<BlockId>> {
    let reachable = func.reachable_blocks();
    let preds = func.predecessors();
    let mut df: HashMap<BlockId, HashSet<BlockId>> = HashMap::new();

    for id in func.blocks.keys() {
        df.insert(*id, HashSet::new());
    }

    for id in &reachable {
        let bn_preds: Vec<BlockId> = preds.get(id).map_or_default(|p| {
            p.iter()
                .copied()
                .filter(|p| reachable.contains(p))
                .collect()
        });

        if bn_preds.len() < 2 {
            continue;
        }

        for p in &bn_preds {
            let mut runner = Some(*p);
            while let Some(r) = runner {
                if idom.get(id).and_then(|i| i.as_ref()) == Some(&r) {
                    break;
                }
                df.entry(r).or_default().insert(*id);
                runner = idom.get(&r).copied().flatten();
            }
        }
    }
    df
}

/// Build the dominator tree from immediate dominators.
///
/// Returns a map from each block to its children in the dominator tree.
/// Children are sorted by [`BlockId`] (block-creation order) for
/// deterministic traversal.
#[must_use]
pub(crate) fn build_dom_tree(
    idom: &HashMap<BlockId, Option<BlockId>>,
) -> HashMap<BlockId, Vec<BlockId>> {
    let mut tree: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
    for id in idom.keys() {
        tree.entry(*id).or_default();
    }
    for (id, parent) in idom {
        if let Some(p) = parent {
            tree.entry(*p).or_default().push(*id);
        }
    }
    for children in tree.values_mut() {
        children.sort_unstable();
    }
    tree
}

/// Compute which variables need phi nodes in each block.
///
/// Uses the iterated dominance frontier algorithm: for each variable,
/// starting from blocks where it is defined, propagate phi nodes to
/// the dominance frontier until convergence.
#[must_use]
#[cfg(test)]
pub(crate) fn compute_phi_vars(
    func: &cfg::Function,
    df: &HashMap<BlockId, HashSet<BlockId>>,
    registry: &CommandRegistry,
    elems: &ArrayElems,
) -> HashMap<BlockId, HashSet<String>> {
    let reachable = func.reachable_blocks();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let reads = StatementReads::of(func, registry, config);
    let found = nonlocal_names_and_defsites(func, &reachable, registry, elems, &reads, config);
    place_phi_vars(func, df, &found.nonlocal_names, &found.defsites)
}

fn place_phi_vars(
    func: &cfg::Function,
    df: &HashMap<BlockId, HashSet<BlockId>>,
    nonlocal_names: &FxHashSet<String>,
    all_defsites: &FxHashMap<String, FxHashSet<BlockId>>,
) -> HashMap<BlockId, HashSet<String>> {
    // Semi-pruned SSA (Briggs et al. 1998): place phis only for *non-local*
    // (upward-exposed-use) names. A phi for a purely-local name has no reader,
    // so dropping it removes only dead phis (~40% of minimal-SSA phis) without
    // changing any use/value/liveness/diagnostic result.
    let mut phi: HashMap<BlockId, HashSet<String>> = HashMap::new();
    for id in func.blocks.keys() {
        phi.insert(*id, HashSet::new());
    }

    for (var, sites) in all_defsites {
        if !nonlocal_names.contains(var) {
            continue;
        }
        let mut work: Vec<BlockId> = sites.iter().copied().collect();
        work.sort_unstable();
        let mut has_phi: FxHashSet<BlockId> = FxHashSet::default();

        while let Some(nb) = work.pop() {
            for fb in df.get(&nb).into_iter().flatten() {
                if has_phi.insert(*fb) {
                    phi.entry(*fb).or_default().insert(var.clone());
                    if !sites.contains(fb) {
                        work.push(*fb);
                    }
                }
            }
        }
    }
    phi
}

/// Semi-pruned SSA support: the *non-local* names (upward-exposed uses) and
/// every variable's def-site blocks, in one pass.
///
/// A variable is *non-local* if some block reads it before (re)defining it in
/// that block — the read could observe a value flowing in from a predecessor,
/// so a phi at a merge is meaningful. A name only ever read after its in-block
/// definition (or never read) needs no phi. `defsites` is unfiltered (all
/// defined names); the caller restricts phi placement to the non-local names.
/// The constant-keyed elements of each array base referenced anywhere in a
/// function: `"arr"` -> `{"arr(a)", "arr(b)"}`. Feeds [`expand_defs`]'s
/// fan-out — a dynamic-key or whole-array write may hit any of these.
pub(crate) type ArrayElems = FxHashMap<String, BTreeSet<String>>;

/// Collect every constant-keyed array element defined or read in `func`.
fn collect_array_elems(
    func: &cfg::Function,
    registry: &CommandRegistry,
    reads: &StatementReads,
    config: tcl_lexer::LexerConfig,
) -> ArrayElems {
    let mut scanner = VarReferenceScanner::with_config(RENAME_SCAN, config);
    let mut elems: ArrayElems = ArrayElems::default();
    let note = |name: &str, elems: &mut ArrayElems| {
        if let Some(open) = name.find('(') {
            elems
                .entry(name[..open].to_owned())
                .or_default()
                .insert(name.to_owned());
        }
    };
    for (id, block) in &func.blocks {
        for (stmt, read) in block.statements.iter().zip(reads.of_block(*id)) {
            for d in &read.defs {
                note(d, &mut elems);
            }
            for d in switch_may_defs(stmt, registry) {
                note(&d, &mut elems);
            }
            for (u, _) in &read.uses {
                note(u, &mut elems);
            }
        }
        for u in scanner.scan_terminator(block.terminator.as_ref(), registry) {
            note(&u, &mut elems);
        }
    }
    elems
}

/// Expand a statement's direct def names with the array-element fan-out:
///
/// - an element def (`arr(k)`) also defs its base `arr`, so whole-array
///   reads (`array get arr`) see a fresh version;
/// - a base def where constant-keyed elements exist (a dynamic-key write
///   `set arr($i) v`, or a whole-array writer like `array set`) **fans**
///   over every known element — the write may have hit any of them.
///
/// The rename walk records a *use* of each fanned-only name's prior
/// version, so type inference joins the old element type with the written
/// value instead of trusting either.
fn expand_defs(direct: &[String], elems: &ArrayElems) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |n: String, out: &mut Vec<String>| {
        if !out.contains(&n) {
            out.push(n);
        }
    };
    for d in direct {
        if let Some(open) = d.find('(') {
            push(d.clone(), &mut out);
            push(d[..open].to_owned(), &mut out);
        } else {
            push(d.clone(), &mut out);
            if let Some(els) = elems.get(d) {
                for e in els {
                    push(e.clone(), &mut out);
                }
            }
        }
    }
    out
}

/// The use-side counterpart of [`expand_defs`]: reading a base whose
/// constant-keyed elements are known (`$a($i)`, `array get a`, `parray a`)
/// reads *every* element, and a dynamic-key / whole-array write reads each
/// fanned element's prior version (the may-def join input). Both make the
/// element chains live and upward-exposed so phi placement and liveness see
/// them.
fn expand_uses(direct_uses: &[String], direct_defs: &[String], elems: &ArrayElems) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let push = |n: &str, out: &mut Vec<String>| {
        if !out.iter().any(|e| e == n) {
            out.push(n.to_owned());
        }
    };
    for u in direct_uses {
        if let Some(els) = elems.get(u) {
            for e in els {
                push(e, &mut out);
            }
        }
    }
    for d in direct_defs {
        if !d.contains('(')
            && let Some(els) = elems.get(d)
        {
            for e in els {
                push(e, &mut out);
            }
        }
    }
    out
}

/// How the reads of a statement are scanned for its SSA form.
const RENAME_SCAN: VarScanOptions = VarScanOptions {
    include_var_read_roles: true,
    recurse_cmd_substitutions: true,
    include_reads_before_write: false,
    element_qualified: true,
};

/// What one statement reads and defines: its classified uses, its definitions,
/// and what the scripts it runs mention.
struct StatementRead {
    uses: Vec<(String, UseClass)>,
    defs: Vec<String>,
    mentions: ScriptMentions,
}

/// The reads of each statement, taken once for the placement of phis and each
/// renaming.
struct StatementReads(HashMap<BlockId, Vec<StatementRead>>);

impl StatementReads {
    fn of(
        func: &cfg::Function,
        registry: &CommandRegistry,
        config: tcl_lexer::LexerConfig,
    ) -> Self {
        let mut scanner = VarReferenceScanner::with_config(RENAME_SCAN, config);
        let mut of_statement = |stmt: &Statement| StatementRead {
            uses: uses_of_classified(stmt, &mut scanner, registry),
            defs: defs_of_with_registry(stmt, Some(registry)),
            mentions: ScriptMentions::of_statement(stmt, registry, func.top_level),
        };
        Self(
            func.blocks
                .iter()
                .map(|(id, block)| {
                    (
                        *id,
                        block.statements.iter().map(&mut of_statement).collect(),
                    )
                })
                .collect(),
        )
    }

    fn of_block(&self, block: BlockId) -> &[StatementRead] {
        self.0.get(&block).map_or(&[], Vec::as_slice)
    }
}

/// What the placement of phis starts from.
struct PhiCandidates {
    /// The names a block reads that it has not written before.
    nonlocal_names: FxHashSet<String>,
    defsites: FxHashMap<String, FxHashSet<BlockId>>,
    /// Those of `nonlocal_names` that only a call that [`may_read_any_name`]
    /// reads, or an assignment that may run another command.
    merged_for_calls: FxHashSet<String>,
}

fn nonlocal_names_and_defsites(
    func: &cfg::Function,
    reachable: &HashSet<BlockId>,
    registry: &CommandRegistry,
    elems: &ArrayElems,
    reads: &StatementReads,
    config: tcl_lexer::LexerConfig,
) -> PhiCandidates {
    let mut scanner = VarReferenceScanner::with_config(RENAME_SCAN, config);
    let mut nonlocal_names: FxHashSet<String> = FxHashSet::default();
    let mut defsites: FxHashMap<String, FxHashSet<BlockId>> = FxHashMap::default();
    // Each script the CFG does not lower, with the names its block defines
    // before it.
    let mut scripts: Vec<(Cow<'_, ScriptMentions>, FxHashSet<String>)> = Vec::new();
    // The arrays that a statement only checks, which count as read where a
    // definition reaches the block.
    let mut checked: Vec<(String, BlockId)> = Vec::new();
    // The names an assignment keeps only because it may run another command.
    let mut overwritten: FxHashSet<String> = FxHashSet::default();

    for bn in reachable {
        let Some(block) = func.blocks.get(bn) else {
            continue;
        };
        let mut defined_here: FxHashSet<String> = FxHashSet::default();
        for (stmt, read) in block.statements.iter().zip(reads.of_block(*bn)) {
            let direct_uses: Vec<String> = read.uses.iter().map(|(name, _)| name.clone()).collect();
            let direct_defs = &read.defs;
            // A name an opaque `switch`'s arms may write keeps the value it
            // held when no arm runs, so the statement reads it as well as
            // defining it.
            let may_defs = may_defs_in(func, stmt, registry);
            let all_defs: Vec<String> = direct_defs.iter().chain(&may_defs).cloned().collect();
            for u in direct_uses
                .iter()
                .cloned()
                .chain(expand_uses(&direct_uses, &all_defs, elems))
                .chain(may_defs.iter().cloned())
            {
                if defined_here.contains(&u) {
                    continue;
                }
                if spells_target(stmt, &u) && !direct_uses.contains(&u) {
                    overwritten.insert(u);
                    continue;
                }
                if only_checks_its_array(stmt, array_of(&u), registry) {
                    checked.push((u, *bn));
                } else {
                    nonlocal_names.insert(u);
                }
            }
            if !read.mentions.is_empty() {
                scripts.push((Cow::Borrowed(&read.mentions), defined_here.clone()));
            }
            for var in expand_defs(&all_defs, elems) {
                defsites.entry(var.clone()).or_default().insert(*bn);
                defined_here.insert(var);
            }
        }
        // Terminator reads are element-qualified like statement reads (a
        // condition's `$a(k)` must place the element's phi), and a base
        // read fans over known elements.
        let mut term_uses: Vec<String> = Vec::new();
        term_uses.extend(scanner.scan_terminator(block.terminator.as_ref(), registry));
        for u in term_uses
            .iter()
            .cloned()
            .chain(expand_uses(&term_uses, &[], elems))
        {
            if !defined_here.contains(&u) {
                nonlocal_names.insert(u);
            }
        }
        let mentions =
            ScriptMentions::of_terminator(block.terminator.as_ref(), registry, func.top_level);
        if !mentions.is_empty() {
            scripts.push((Cow::Owned(mentions), defined_here));
        }
    }
    for (mentions, defined_before) in scripts {
        nonlocal_names.extend(
            mentions
                .among(defsites.keys().map(String::as_str))
                .into_iter()
                .filter(|name| !defined_before.contains(name)),
        );
    }
    for (name, block) in checked {
        if !nonlocal_names.contains(&name)
            && defsites
                .get(&name)
                .is_some_and(|sites| a_successor_path_reaches(func, sites, block))
        {
            nonlocal_names.insert(name);
        }
    }
    // Code the module cannot see may read any name, so a merge ahead of it is
    // one it observes.
    let ahead = blocks_ahead_of_unseen_code(func, reachable);
    let merged_for_calls: FxHashSet<String> = defsites
        .iter()
        .filter(|(name, sites)| {
            !nonlocal_names.contains(*name)
                && (overwritten.contains(*name) || !sites.is_disjoint(&ahead))
        })
        .map(|(name, _)| name.clone())
        .collect();
    nonlocal_names.extend(merged_for_calls.iter().cloned());
    PhiCandidates {
        nonlocal_names,
        defsites,
        merged_for_calls,
    }
}

/// The blocks from whose end control can pass to a call that
/// [`may_read_any_name`].
fn blocks_ahead_of_unseen_code(
    func: &cfg::Function,
    reachable: &HashSet<BlockId>,
) -> FxHashSet<BlockId> {
    let mut work: Vec<BlockId> = reachable
        .iter()
        .filter(|id| {
            func.blocks
                .get(id)
                .is_some_and(|block| block.statements.iter().any(may_read_any_name))
        })
        .copied()
        .collect();
    let mut ahead = FxHashSet::default();
    if work.is_empty() {
        return ahead;
    }
    let predecessors = func.predecessors_fx();
    while let Some(id) = work.pop() {
        for previous in predecessors.get(&id).into_iter().flatten() {
            if ahead.insert(*previous) {
                work.push(*previous);
            }
        }
    }
    ahead
}

/// Whether control can pass from the end of one of `from` to `target`.
fn a_successor_path_reaches(
    func: &cfg::Function,
    from: &FxHashSet<BlockId>,
    target: BlockId,
) -> bool {
    let mut seen: FxHashSet<BlockId> = FxHashSet::default();
    let mut work: Vec<BlockId> = from.iter().copied().collect();
    while let Some(id) = work.pop() {
        for next in func.block_successors(id) {
            if next == target {
                return true;
            }
            if seen.insert(next) {
                work.push(next);
            }
        }
    }
    false
}

/// The array of an element's name, or the name itself.
fn array_of(name: &str) -> &str {
    name.split_once('(').map_or(name, |(array, _)| array)
}

// Variable-use extraction
//
// These functions determine which variables an IR statement reads.

/// Return `true` when argument at `arg_index` is a braced literal
/// (single-token STR word).
///
/// When token info is unavailable, returns `false` so unknown
/// arguments are still scanned as ordinary inputs. We only exclude
/// bodies when we can positively identify them as single-token
/// braced literals.
fn is_braced_arg(tokens: Option<&CommandTokens>, arg_index: usize) -> bool {
    // tokens.argv includes the command name at index 0; args are 1-based.
    tokens.is_some_and(|tokens| {
        is_braced_word(&tokens.single_token_word, &tokens.argv_texts, arg_index + 1)
    })
}

fn is_braced_word(single_token_word: &[bool], argv_texts: &[String], word: usize) -> bool {
    // A single-token word from a VAR or CMD token is not braced.
    single_token_word.get(word) == Some(&true)
        && argv_texts
            .get(word)
            .is_none_or(|text| !text.starts_with("${") && !text.starts_with('['))
}

/// Whether argument `index` of `command` is one braced word.
pub(crate) fn is_braced_text(command: &crate::segmenter::SegmentedCommand, index: usize) -> bool {
    is_braced_word(&command.single_token_word, &command.texts, index + 1)
        && command.argv[index + 1].kind == tcl_lexer::TokenType::Str
}

/// Return BODY arg indices that should be excluded from local statement uses.
///
/// We only exclude handler-style bodies that are lowered/analysed separately.
/// Dynamic evaluation commands like `eval` still need their args treated as
/// ordinary dataflow inputs (for taint and read-before-set tracking).
pub(crate) fn structural_body_indices(
    command: &str,
    args: &[String],
    tokens: Option<&CommandTokens>,
    registry: &CommandRegistry,
) -> HashSet<usize> {
    structural_word_indices(command, args, &|idx| is_braced_arg(tokens, idx), registry)
}

/// [`structural_body_indices`] where `braced` says which arguments are one
/// braced word.
pub(crate) fn structural_word_indices(
    command: &str,
    args: &[String],
    braced: &dyn Fn(usize) -> bool,
    registry: &CommandRegistry,
) -> HashSet<usize> {
    use tcl_registry::{ArgRole, BodyKind};

    // A foreign-dialect builtin disabled in the active dialect — known in some
    // dialect but absent from the active registry's `by_name` (the analyser
    // loads only the active dialect, so an iRules `when` / `log` / `session`
    // misses under plain Tcl) — is an unknown would-be user command here. Tcl
    // never substitutes inside its braced arguments, so every braced arg is
    // opaque *data*, not analysable script/expr; scanning it would read its
    // `$vars` and emit spurious findings (W210). Skip them. A command
    // unknown in *every* dialect (`get` miss *and* not known-in-any) — a real
    // user proc / TclOO body / recovery artefact — is NOT skipped: its braced
    // body still recurses.
    if registry.get(command).is_none() && registry.known_in_any_dialect(command) {
        return (0..args.len()).filter(|&idx| braced(idx)).collect();
    }

    // The registry-declared `body_kind` on each spec /
    // subcommand tells us whether body args run in the caller's
    // frame (`Plain`) or in a separate definition / dispatch context
    // (`Structural`).  Only `Structural` body args belong in this
    // skip set — `if`, `while`, `for`, `foreach`, `catch`, `try`,
    // … bodies share the caller's frame and SSA must scan them as
    // part of the enclosing block's data flow.
    // An `ArgRole::LambdaLiteral` word is a whole anonymous procedure —
    // `{params body ?ns?}` — and C Tcl runs it in a **fresh frame**, so no
    // name written inside it is a read (or write) in the frame the call is
    // written in.  tclsh 9.0.4 / 8.6.14, identical:
    //
    //   set x 7; apply {{} {puts $x}}   ;# can't read "x": no such variable
    //
    // The lambda's own body is analysed on its own, in that frame, with its
    // parameter list bound (`lowering::lower_apply` registers it as a body
    // unit) — so scanning the literal here both mis-frames the read and
    // duplicates it, drawing a false `W210` on the lambda's own parameters
    // Unconditional, not gated on `body_kind`: the role is
    // itself the "fresh frame" statement.  A *dynamic* lambda (`apply
    // $lambda`) is not braced, so `braced` keeps it a genuine read.
    let lambda_words: HashSet<usize> = {
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        registry
            .arg_indices_for_role(command, &arg_strs, ArgRole::LambdaLiteral)
            .into_iter()
            .filter(|&idx| idx < args.len() && braced(idx))
            .collect()
    };

    if let Some(spec) = registry.get(command) {
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        // Subcommand body_kind (if the call dispatches to a sub).
        let sub_body_kind = if spec.subcommands.is_empty() {
            None
        } else {
            args.first()
                .and_then(|first| spec.resolve_subcommand(first))
                .map(|sub| sub.body_kind)
        };
        let body_kind = sub_body_kind.unwrap_or(spec.body_kind);
        if body_kind == BodyKind::Structural {
            let candidates = registry.arg_indices_for_role(command, &arg_strs, ArgRole::Body);
            return candidates
                .into_iter()
                .filter(|&idx| idx < args.len() && braced(idx))
                .chain(lambda_words)
                .collect();
        }
    }

    lambda_words
}

/// `script`, a body that runs in the enclosing frame, with the words that do
/// not blanked: the bodies of the procedures, methods, lambdas and namespaces
/// it defines. `catch {proc m {x} {return $x}}` reads no `x` here.
pub(crate) fn in_frame_script<'s>(
    script: &'s str,
    config: tcl_lexer::LexerConfig,
    registry: &CommandRegistry,
    depth: u32,
) -> std::borrow::Cow<'s, str> {
    use tcl_registry::ArgRole;

    let mut out = std::borrow::Cow::Borrowed(script);
    if crate::depth_guard::MAX_BRACKET_TEXT_DEPTH.exceeded(depth) || !script.contains('{') {
        return out;
    }
    for command in crate::segmenter::segment_commands_with_offset_and_config(script, 0, config) {
        let Some((head, args)) = command.texts.split_first() else {
            continue;
        };
        let braced = |idx: usize| is_braced_text(&command, idx);
        let elsewhere = structural_word_indices(head, args, &braced, registry);
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let here = registry.arg_indices_for_role(head, &words, ArgRole::Body);
        for (idx, arg) in args.iter().enumerate().filter(|(idx, _)| braced(*idx)) {
            let replacement = if elsewhere.contains(&idx) {
                " ".repeat(arg.len())
            } else if here.contains(&idx) {
                in_frame_script(arg, config, registry, depth + 1).into_owned()
            } else {
                continue;
            };
            let token = &command.argv[idx + 1];
            let start = (token.span.start() + u32::from(token.content_offset)) as usize;
            if script.get(start..start + arg.len()) == Some(arg) {
                out.to_mut()
                    .replace_range(start..start + arg.len(), &replacement);
            }
        }
    }
    out
}

/// Extract variable names used (read) by an IR statement.
///
/// Uses a [`VarReferenceScanner`] to find variable references in word texts
/// and expression trees.
///
/// Returns sorted variable names, excluding variables that are defined
/// by this statement (unless they exhibit read-before-write semantics).
///
/// Names only, dropping the [`UseClass`] classification — use
/// [`uses_of_classified`] when the caller must distinguish a substituted read
/// from one carried by an unevaluated brace-quoted word.
pub fn uses_of(
    stmt: &Statement,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> Vec<String> {
    if !stmt.is_executable_invocation() {
        return Vec::new();
    }
    uses_of_classified(stmt, scanner, registry)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// The classified reads a statement scan accumulates: names substituted (or
/// evaluated in this frame) by the statement, and names mentioned only inside
/// a brace-quoted word it passes through verbatim.
#[derive(Default, Clone)]
struct ClassifiedUses {
    substituted: BTreeSet<String>,
    quoted: BTreeSet<String>,
    by_name: BTreeSet<String>,
}

impl ClassifiedUses {
    /// Absorb another scan's two halves, keeping each name in its own bucket.
    /// A name that is substituted *somewhere* stays substituted — the final
    /// `quoted.retain` in [`uses_of_classified`] resolves the overlap once,
    /// at the top, so intermediate merges never have to.
    fn merge(&mut self, other: ClassifiedUses) {
        self.substituted.extend(other.substituted);
        self.quoted.extend(other.quoted);
        self.by_name.extend(other.by_name);
    }

    /// Absorb a classified name list (as [`uses_of_classified`] returns it).
    fn merge_classified(&mut self, uses: impl IntoIterator<Item = (String, UseClass)>) {
        for (name, class) in uses {
            match class {
                UseClass::Substituted => self.substituted.insert(name),
                UseClass::Quoted => self.quoted.insert(name),
                UseClass::Name => self.by_name.insert(name),
            };
        }
    }

    /// Drop every name a collapsed body defines itself, from both halves.
    fn remove_defs(&mut self, defs: &HashSet<String>) {
        self.substituted.retain(|v| !defs.contains(v));
        self.quoted.retain(|v| !defs.contains(v));
        self.by_name.retain(|v| !defs.contains(v));
    }
}

/// [`uses_of`] with each name's [`UseClass`].
///
/// A name reached by both a substituted word and a brace-quoted one is
/// [`UseClass::Substituted`] — the definite read wins.
pub fn uses_of_classified(
    stmt: &Statement,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> Vec<(String, UseClass)> {
    if !stmt.is_executable_invocation() {
        return Vec::new();
    }
    let mut found = ClassifiedUses::default();
    let mut reads_own_def: BTreeSet<String> = BTreeSet::new();

    match stmt {
        Statement::ExprEval { expr, .. } => {
            found
                .substituted
                .extend(scanner.scan_expression(expr, registry));
        }

        Statement::AssignConst { .. }
        | Statement::AssignExpr { .. }
        | Statement::AssignValue { .. }
        | Statement::Incr { .. } => {
            uses_in_assignment(
                stmt,
                scanner,
                registry,
                &mut found.substituted,
                &mut found.by_name,
                &mut reads_own_def,
            );
        }

        Statement::Call { .. } => {
            uses_in_call(stmt, scanner, registry, &mut found, &mut reads_own_def);
        }

        // A braced return value is literal: `proc f {} { return {$y} }`
        // returns the two characters `$y` and reads nothing.
        // tclsh-proof: tclsh8.6.14 — `proc f {} { return {$y} }; puts [f]`
        // prints `$y` with `y` undefined.
        Statement::Return {
            value,
            expr,
            braced,
            ..
        } => {
            if let Some(v) = value {
                let sink = if *braced {
                    &mut found.quoted
                } else {
                    &mut found.substituted
                };
                sink.extend(scanner.scan_word(v, registry));
            }
            if let Some(e) = expr {
                found
                    .substituted
                    .extend(scanner.scan_expression(e, registry));
            }
        }

        Statement::Barrier { .. } => {
            uses_in_barrier(stmt, scanner, registry, &mut found, &mut reads_own_def);
        }

        // A non-lowered (glob/regexp/fall-through) `switch` is kept opaque as a
        // single `Statement::Switch` in the block. Recover the subject + arm /
        // default body reads so a variable read only as the subject or only
        // inside an arm body isn't reported unused.
        Statement::Switch {
            subject,
            arms,
            default_body,
            patterns_braced,
            ..
        } => {
            found.merge(switch_reads(
                subject,
                arms,
                default_body.as_ref(),
                *patterns_braced,
                scanner,
                registry,
                &mut reads_own_def,
            ));
        }

        // Other structured IR statements (If, For, While, …) are flattened by
        // the CFG builder before SSA construction, so they never reach here.
        _ => {}
    }

    // The roles above count a word that expands as one argument. The names in
    // it keep a store, and are too indirect to report on.
    let expanded = scanner.names_read_by_expansion(stmt, registry);
    reads_own_def.extend(expanded.iter().cloned());
    found.quoted.extend(expanded);

    // Exclude variables defined by this statement, unless they're
    // read-before-write.  Route through the registry so
    // `trace add variable` defs come from the registry's VarWrite
    // role rather than a string match.
    let defs: HashSet<String> = defs_of_with_registry(stmt, Some(registry))
        .into_iter()
        .collect();
    // A name reached more than one way keeps its most definite class, and the
    // three are ordered by what a consumer may do with them: a substituted
    // word is a read *and* an operand something may rewrite; a name argument
    // is a read with nothing to rewrite; a quoted mention is neither. So
    // `lappend a $a` is Substituted (there is an operand), `lappend a {$a}` is
    // Name (the braced mention adds nothing to the name argument), and the
    // weaker classes drop the name the stronger one already asserts.
    let ClassifiedUses {
        substituted,
        mut quoted,
        mut by_name,
    } = found;
    by_name.retain(|v| !substituted.contains(v));
    quoted.retain(|v| !substituted.contains(v) && !by_name.contains(v));
    substituted
        .into_iter()
        .map(|v| (v, UseClass::Substituted))
        .chain(by_name.into_iter().map(|v| (v, UseClass::Name)))
        .chain(quoted.into_iter().map(|v| (v, UseClass::Quoted)))
        .filter(|(v, _)| !v.is_empty() && (!defs.contains(v) || reads_own_def.contains(v)))
        .collect()
}

/// Variable reads of a [`Statement::Barrier`]: its head + non-body argument
/// words, plus the variable cells read and updated by the same operand.
/// Extracted from [`uses_of_classified`].
fn uses_in_barrier(
    stmt: &Statement,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    found: &mut ClassifiedUses,
    reads_own_def: &mut BTreeSet<String>,
) {
    use tcl_registry::ArgRole;

    let Statement::Barrier {
        command,
        canonical_command,
        args,
        tokens,
        ..
    } = stmt
    else {
        return;
    };
    scan_command_words(
        command,
        canonical_command.as_deref(),
        args,
        tokens.as_ref(),
        scanner,
        registry,
        found,
    );
    // Mirror `registry_barrier_defs`: each operand it defines that the same
    // query also reads is read before it is written, so the store feeding it
    // stays live. An extra read is safe; a missing one deletes a live store.
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    let writes = registry.arg_indices_for_role(command, &arg_strs, ArgRole::VarWrite);
    for idx in registry.arg_indices_for_role(command, &arg_strs, ArgRole::VarRead) {
        let Some(word) = args.get(idx).filter(|_| writes.contains(&idx)) else {
            continue;
        };
        let braced = tokens
            .as_ref()
            .is_some_and(|t| t.arg_is_braced_literal(idx));
        let name = barrier_variable_key(registry, command, &arg_strs, idx, word, braced);
        if !name.is_empty() {
            found.by_name.insert(name.clone());
            reads_own_def.insert(name);
        }
    }
    // The words themselves are substituted before the command writes, so
    // `catch $n n` and `foreach n $n $body` read `n` first (#3281). A braced
    // body reads its loop variables after they are bound.
    let defs = registry_barrier_defs(registry, command, args, tokens.as_ref());
    if defs.is_empty() {
        return;
    }
    let substituted: BTreeSet<String> = args
        .iter()
        .enumerate()
        .filter(|(idx, _)| {
            !tokens
                .as_ref()
                .is_some_and(|t| t.arg_is_braced_literal(*idx))
        })
        .flat_map(|(_, word)| scanner.scan_word(word, registry))
        .collect();
    reads_own_def.extend(defs.into_iter().filter(|name| substituted.contains(name)));
}

/// Variable reads of an assignment-style statement (`set` / `set =expr` /
/// `set =value` / `incr`). A *dynamic* target name (`set $p …`) reads its
/// name-bearing variable(s) (the genuine read the dead-store / unused checks
/// need — `defs_of` withholds the static def); a static target that the RHS
/// also reads is recorded as read-before-write. Extracted from [`uses_of`].
/// The value word an aliased / renamed `set` (`interp alias {} myset {} set` /
/// `rename set myset`) stores, or `None` when the `Call` is not a
/// value-passthrough store in the `set VAR VALUE` shape.
///
/// Keyed off the *canonical* command's `Set` lowering hook — the registry's
/// own "this is a value-passthrough store" fact — so the read scan matches the
/// un-aliased `set`, never the source spelling. The two-arg / single-def guard
/// restricts it to the setter shape (no `interp alias` prepended args shifting
/// the value word out of `args[1]`, and not the one-arg getter, which has no
/// def).
fn canonical_set_value<'a>(
    command: &str,
    canonical_command: Option<&str>,
    args: &'a [String],
    defs: &[String],
    registry: &CommandRegistry,
) -> Option<&'a str> {
    if defs.len() != 1 || args.len() != 2 {
        return None;
    }
    let canon = canonical_command.unwrap_or(command);
    let is_set = registry.get(canon).and_then(|s| s.lowering_hook)
        == Some(tcl_registry::hooks::LoweringHookId::Set);
    is_set.then(|| args[1].as_str())
}

/// Reads of a `set`-style value word, matching what the un-aliased `set`
/// lowering captures: an `[expr {…}]` value is parsed as an expression (so a
/// braced `$x`, which plain word scanning would miss, is seen); any other value
/// word is scanned for `$`-substitutions, recursing into `[...]` command
/// substitutions. Alias-derived nested expression reads already retained in
/// [`Statement::Call::reads`] complement this fallback; this path preserves
/// the scanner's requested base/element qualification for direct registry
/// spellings.
fn set_value_reads(
    value: &str,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let trimmed = value.trim();
    // The registry carries the expression-language profile; the scanner owns
    // the exact word lexer config used to recover the `[expr …]` interior.
    let profile = registry.profile();
    if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
        && let Some((_, _, expr_arg, _)) =
            crate::lowering_hooks::extract_single_expr_arg_with_config(
                inner,
                &crate::alias::CommandAliasMap::new(),
                "::",
                registry,
                None,
                scanner.lexer_config(),
            )
    {
        let expr = crate::parse_expr_for_profile(&expr_arg, profile);
        return scanner.scan_expression(&expr, registry);
    }
    scanner.scan_word(value, registry)
}

/// Whether the registry says which of its targets a call of a package's command
/// reads: `cmdline::getopt argv {a.arg} opt val` reads `argv` alone.
fn names_the_targets_it_reads(stmt: &Statement, registry: &CommandRegistry) -> bool {
    let Statement::Call {
        command,
        canonical_command,
        args,
        defs,
        reads,
        ..
    } = stmt
    else {
        return false;
    };
    let head = canonical_command.as_deref().unwrap_or(command);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    reads.iter().any(|name| defs.contains(name))
        && registry
            .get(head)
            .is_some_and(|spec| spec.tcllib_package.is_some())
        && !registry
            .call_traits(head, &args)
            .contains(tcl_registry::Traits::READS_BEFORE_WRITE)
}

/// Variable reads of a [`Statement::Call`]: its head + non-body argument
/// words, generic lowering-provided reads (`reads`), a read-modify-write
/// target (`reads_own_defs`), and the ordinary direct-registry fallback for a
/// `set`-style value word. Mirrors [`uses_in_assignment`]'s shape; extracted
/// from [`uses_of`].
fn uses_in_call(
    stmt: &Statement,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    found: &mut ClassifiedUses,
    reads_own_def: &mut BTreeSet<String>,
) {
    let Statement::Call {
        command,
        canonical_command,
        args,
        defs,
        reads,
        reads_own_defs,
        tokens,
        foreach_groups,
        ..
    } = stmt
    else {
        return;
    };
    scan_command_words(
        command,
        canonical_command.as_deref(),
        args,
        tokens.as_ref(),
        scanner,
        registry,
        found,
    );
    let vars_found = &mut found.substituted;
    // A loop header's list words are text, not the source's tokens.
    if foreach_groups.is_some() {
        for (index, list) in args.iter().enumerate() {
            if !tokens
                .as_ref()
                .is_some_and(|tokens| tokens.arg_is_braced_literal(index))
            {
                vars_found.extend(substituted_text_reads(list, scanner, registry));
            }
        }
    }
    // Every word is substituted before the command writes, so a name it both
    // substitutes and defines is read first: `regsub b $n X n` (#3281). A
    // write by a `[…]` in its words is in `reads` as well, handled below.
    reads_own_def.extend(
        defs.iter()
            .filter(|name| vars_found.contains(*name))
            .cloned(),
    );
    if !tokens
        .as_ref()
        .is_some_and(CommandTokens::has_argument_expansion)
        && let Some(value) =
            canonical_set_value(command, canonical_command.as_deref(), args, defs, registry)
    {
        for v in set_value_reads(value, scanner, registry) {
            if defs.iter().any(|d| d.as_str() == v) {
                reads_own_def.insert(v.clone());
            }
            vars_found.insert(v);
        }
    }
    // `reads` are the registry's `ArgRole::VarRead` positions and
    // `reads_own_defs` its `READS_BEFORE_WRITE` targets: both name the cell
    // rather than substituting it, so they are `UseClass::Name` — a real read
    // with no operand word behind it.
    for name in reads {
        if name.is_empty() {
            continue;
        }
        found.by_name.insert(name.clone());
        // A name this statement both reads and defines is read *before* it is
        // written — the same rule `uses_in_barrier` applies to a `dict with`
        // scope alias. Without it the closing def-filter in
        // `uses_of_classified` drops the read, and the store feeding
        // `puts [incr n]` looks overwritten-before-read (#2050).
        if defs.contains(name) {
            reads_own_def.insert(name.clone());
            // …and the call's embedded commands write it: its words read it
            // before, between and after that write, and which version a word
            // names cannot be told, so no word of it is an operand to
            // forward. The read stays one by name, of the version before the
            // write.
            found.substituted.remove(name);
        }
    }
    if *reads_own_defs {
        // A loop header over a list that may be empty, or a `try` handler that
        // shares its body, keeps each variable's value without reading it.
        let kept = if may_keep_its_names(stmt) {
            &mut found.quoted
        } else {
            &mut found.by_name
        };
        let named = names_the_targets_it_reads(stmt, registry);
        for name in defs.iter().filter(|name| !named || reads.contains(name)) {
            kept.insert(name.clone());
            reads_own_def.insert(name.clone());
        }
    }
    // A destroying command (`unset a(k)`) consumes the target's *existence*:
    // the killed store is not dead — deleting it would make the unset error
    // on every call. Record the prior version as a read (DESTROYS_VARIABLE,
    // matching the pre-per-element behaviour the base-level use gave).
    let destroys = registry
        .get(canonical_command.as_deref().unwrap_or(command))
        .is_some_and(|spec| {
            spec.traits
                .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
        });
    if destroys {
        for name in defs {
            found.by_name.insert(name.clone());
            reads_own_def.insert(name.clone());
        }
    }
    // A conditional writer (`regexp`, `scan`, `binary scan`) stores into its
    // targets only on the match / conversion path; on the other path tclsh
    // leaves each previous value in place and never creates a target that did
    // not exist (8.4.20 through 9.1b0, all identical). So the definition this
    // statement appears to kill is still live, and deleting the store feeding
    // it changes the program: `set a before; regexp {(x)(y)} zz a b; puts $a`
    // prints `before`, and with the store gone it failed outright with
    // `can't read "a"` (#2051).
    //
    // Modelled exactly like the destroyer above, and for the same reason: the
    // def stays, and the prior version becomes a read. A def whose evaluated
    // outcome preserves its place holds that prior version
    // (`SccpResult::preserved`), which is how W210 sees a no-match read.
    // The same commands nested in a word or a condition take the same read
    // from `ir_helpers::variable_write_effects_from_commands`.
    //
    // `invocation_traits` rather than `get`, because `binary scan` carries the
    // trait on its *subcommand*.
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    let traits = registry.invocation_traits(
        canonical_command.as_deref().unwrap_or(command),
        &arg_strs,
        registry.own_surface_query(),
    );
    // `array set k …` fails where `k` is a scalar, so it observes the store
    // that made it one (#3403).
    if traits.contains(tcl_registry::Traits::CONDITIONAL_VARIABLE_WRITE)
        || traits.contains(tcl_registry::Traits::WHOLE_ARRAY_ARG)
    {
        for name in defs {
            found.by_name.insert(name.clone());
            reads_own_def.insert(name.clone());
        }
    }
}

fn uses_in_assignment(
    stmt: &Statement,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    vars_found: &mut BTreeSet<String>,
    by_name: &mut BTreeSet<String>,
    reads_own_def: &mut BTreeSet<String>,
) {
    // A brace-quoted target's `$` is part of a literal name, not a
    // substitution: it is neither a dynamic target nor a read of the
    // `$`-less lookalike.
    let note_reads_own = |name: &str,
                          braced: bool,
                          scanner: &VarReferenceScanner,
                          vars_found: &BTreeSet<String>,
                          rod: &mut BTreeSet<String>| {
        let norm = scanner.canonical_name_braced(name, braced);
        if !norm.is_empty() && vars_found.contains(norm) {
            rod.insert(norm.to_owned());
        }
    };
    // The target word is substituted whole, the index of a static array too:
    // `set arr($i) 1` reads `i`.
    if let Statement::AssignConst {
        name,
        name_braced: false,
        ..
    }
    | Statement::AssignExpr {
        name,
        name_braced: false,
        ..
    }
    | Statement::AssignValue {
        name,
        name_braced: false,
        ..
    }
    | Statement::Incr {
        name,
        name_braced: false,
        ..
    } = stmt
    {
        vars_found.extend(substituted_text_reads(name, scanner, registry));
    }
    match stmt {
        Statement::AssignExpr {
            name,
            name_braced,
            expr,
            ..
        } => {
            vars_found.extend(scanner.scan_expression(expr, registry));
            if !is_dynamic_write_target(name, *name_braced) {
                note_reads_own(name, *name_braced, scanner, vars_found, reads_own_def);
            }
        }
        Statement::AssignValue {
            name,
            name_braced,
            value,
            tokens,
            ..
        } => {
            vars_found.extend(scanner.scan_word(value, registry));
            // `scan_word` declines to substitute inside braces, exactly as the
            // *word* parser does — but a nested `[expr {$x + 1}]` substitutes
            // its own braced body, and that read is real. The call path has
            // recovered it; an assignment value substitutes by the same
            // rules, so `set r [list [expr {0 in $x}]]` reads `x` just as
            // `puts [list [expr {0 in $x}]]` does. Same owner, one more
            // statement kind — not a second recovery.
            scan_nested_substitution_words(tokens.as_ref(), scanner, registry, vars_found);
            if !is_dynamic_write_target(name, *name_braced) {
                note_reads_own(name, *name_braced, scanner, vars_found, reads_own_def);
            }
        }
        Statement::Incr {
            name,
            name_braced,
            amount,
            amount_braced,
            ..
        } => {
            if !is_dynamic_write_target(name, *name_braced) {
                // `incr a` names the cell it mutates; there is no `$a` word.
                let norm = scanner.canonical_name_braced(name, *name_braced);
                if !norm.is_empty() {
                    by_name.insert(norm.to_owned());
                    reads_own_def.insert(norm.to_owned());
                }
            }
            // A braced amount substitutes nothing: `incr x {$n}` reads no
            // `n` (it raises `expected integer but got "$n"`).
            if let Some(amt) = amount.as_ref().filter(|_| !*amount_braced) {
                vars_found.extend(substituted_text_reads(amt, scanner, registry));
            }
        }
        _ => {}
    }
}

/// Scan a `Call` / `Barrier` head word plus its non-body argument words into
/// `vars_found`. `Body`-role args (loop / `if` / `catch` scripts) are skipped —
/// they are lowered into their own CFG blocks. Extracted from [`uses_of`].
fn scan_command_words(
    command: &str,
    canonical_command: Option<&str>,
    args: &[String],
    tokens: Option<&CommandTokens>,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    out: &mut ClassifiedUses,
) {
    out.substituted.extend(scanner.scan_word(command, registry));
    // Registry lookups use the canonical name when the lowering resolved one
    // (a bare `test` under `namespace import ::tcltest::*` canonicalises to
    // `tcltest::test`; the raw spelling alone is not a registry key).
    let lookup = canonical_command.unwrap_or(command);
    let body_indices = structural_body_indices(lookup, args, tokens, registry);
    // A **brace-quoted word in a variable-name position** is a literal name,
    // not a template: `unset {$n}` destroys the variable called `$n` and reads
    // nothing (tclsh 9.0.4 / 8.6.14 — `set {$n} v; unset {$n}` leaves `n`
    // untouched).  Scanning its de-braced content records a phantom read of
    // `n`, which surfaces as `W213 Variable 'n' may not exist`.
    // Only name roles are exempt: a braced `Expr` word (`expr {$a + $b}`)
    // really does substitute, so its reads must still be seen.
    let name_role_braced: std::collections::HashSet<usize> =
        tokens.map_or_else(std::collections::HashSet::new, |t| {
            let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
            let mut idx =
                registry.arg_indices_for_role(lookup, &arg_strs, tcl_registry::ArgRole::VarWrite);
            idx.extend(registry.arg_indices_for_role(
                lookup,
                &arg_strs,
                tcl_registry::ArgRole::VarRead,
            ));
            idx.into_iter()
                .filter(|&i| t.arg_is_braced_literal(i))
                .collect()
        });
    // Positions whose brace-quoted word the callee still evaluates in *this*
    // frame — `expr {$a + $b}`, `if {$c} …`. Registry-driven, and asked of
    // the registry's own owner for the question, never of a command name.
    let in_frame_braced: std::collections::HashSet<usize> = {
        let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
        registry
            .arg_indices_evaluated_in_frame(lookup, &arg_strs)
            .into_iter()
            .collect()
    };
    let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
    let expr_indices =
        registry.arg_indices_for_role(lookup, &arg_strs, tcl_registry::ArgRole::Expr);
    let own_frame_bodies =
        registry.arg_indices_for_role(lookup, &arg_strs, tcl_registry::ArgRole::Body);
    // Whether the registry describes this command at all — the difference
    // between a braced word that is known **data** and one that is merely
    // *unclassified*. See [`braced_word_class`].
    let described = registry_describes(registry, lookup);
    for (idx, arg) in args.iter().enumerate() {
        if body_indices.contains(&idx) || name_role_braced.contains(&idx) {
            continue;
        }
        let braced = tokens.is_some_and(|t| t.arg_is_braced_literal(idx));
        if braced && expr_indices.contains(&idx) {
            let expr = crate::parse_expr_for_profile(arg, registry.profile());
            out.substituted
                .extend(scanner.scan_expression(&expr, registry));
            continue;
        }
        let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
        let read = if braced && own_frame_bodies.contains(&idx) && arg.contains('$') {
            in_frame_script(arg, config, registry, 0)
        } else {
            std::borrow::Cow::Borrowed(arg.as_str())
        };
        // Text that spells a command is no read here, but something may run it.
        let if_run = scanner.names_read_if_run(&read, registry);
        let mut names = scanner.scan_word(&read, registry);
        if braced {
            names.extend(if_run);
        } else {
            out.quoted.extend(if_run);
        }
        for name in names {
            let class = braced_word_class(&BracedWordSite {
                braced,
                evaluated_in_frame: in_frame_braced.contains(&idx),
                described: described || canonical_command == Some(""),
                word: arg,
                name: &name,
                registry,
                config,
            });
            match class {
                UseClass::Quoted => out.quoted.insert(name),
                UseClass::Substituted => out.substituted.insert(name),
                // `braced_word_class` classifies a *word*, and a word is
                // never a name argument — those never reach the scanner.
                UseClass::Name => out.by_name.insert(name),
            };
        }
    }
    scan_nested_substitution_words(tokens, scanner, registry, &mut out.substituted);
}

/// Record the reads inside a nested `[cmd …]`'s brace-quoted words that the
/// nested command evaluates in *this* frame.
///
/// The loop above applies exactly this rule to a **statement's** words: a
/// braced word in an [`ArgRole`](tcl_registry::ArgRole) position whose
/// `braced_word_evaluated_in_frame` holds is [`UseClass::Substituted`] — "a
/// genuine read, here and now" — which is why `expr {$x + 1}` written as a
/// statement records `x`.
///
/// A nested substitution never becomes a statement, so its words never
/// reached that rule, and `$x` in `puts [expr {$x + 1}]` was recorded
/// nowhere: [`VarReferenceScanner::scan_word`] correctly declines to
/// substitute inside the braces (the *command* parser does not), and nothing
/// then asked `expr` whether it substitutes them itself (it does). The read
/// vanished from `SsaStatement::uses`, and with it from every consumer of
/// that map — SCCP, taint, type inference, def-use, GVN, interval bounds and
/// the shimmer detectors. It was observable in taint, where only a pair of
/// braces separated the two spellings:
///
/// ```tcl
/// eval [expr $tainted]      ;# T100
/// eval [expr {$tainted}]    ;# nothing, before this
/// expr {$tainted}           ;# T100 again, once it is a statement
/// ```
///
/// So this applies the same registry-driven rule at the nested positions,
/// rather than teaching any consumer about substitutions. A braced word the
/// nested command merely carries as data is left to the conservative `Quoted`
/// handling the enclosing word already got.
///
/// Writes only substituted names — a word the nested command evaluates in this
/// frame is a genuine read — so it takes that half directly rather than the
/// whole [`ClassifiedUses`], which lets the assignment path (whose collector
/// *is* the substituted set) share the one owner.
///
/// # Why `Expr` only, and not every in-frame role
///
/// [`ArgRole::braced_word_evaluated_in_frame`](tcl_registry::ArgRole::braced_word_evaluated_in_frame)
/// answers for `Body` as well as `Expr`, and for a **statement** that is right:
/// `foreach x $l {…}` runs its body in this frame, and the lowerer gives that
/// body its own CFG block, so the loop variable is *defined* where the body's
/// reads are seen.
///
/// A nested substitution gets no such block — that is the representational gap
/// this whole module works around — so a nested body's reads would arrive with
/// none of its own definitions:
///
/// ```tcl
/// set r [join [lmap x $lines {string toupper $x}] ","]
/// ```
///
/// scanning the `lmap` body records a read of `x` that nothing in the frame
/// ever writes, and `W210 read before it is set` fires on the loop variable.
/// `Expr` is the role that both substitutes here *and* binds nothing of its
/// own, which is exactly what the `[expr {$x + 1}]` case this exists for
/// needs; `Body` is left to the conservative handling until a nested
/// substitution is lowered as a command.
fn scan_nested_substitution_words(
    tokens: Option<&CommandTokens>,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    substituted: &mut BTreeSet<String>,
) {
    for (_, expr) in nested_word_expressions(tokens, registry, scanner.lexer_config()) {
        substituted.extend(scanner.scan_expression(&expr, registry));
    }
}

/// The reads of a substituted word kept as text, without its tokens: an
/// `incr` amount, the list of a loop header, the name an assignment writes.
pub(crate) fn substituted_text_reads(
    text: &str,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let mut reads = scanner.scan_word(text, registry);
    if !text.contains('[') {
        return reads;
    }
    let lifted = crate::word_subst::lifted_calls_in_value(text, scanner.lexer_config());
    for (_, expr) in word_expressions(lifted, registry) {
        reads.extend(scanner.scan_expression(&expr, registry));
    }
    reads
}

/// Expressions reached by ordinary command-level substitutions in a word.
/// The unbraced words are already scanned for their eager substitutions.
pub(crate) fn nested_word_expressions(
    tokens: Option<&CommandTokens>,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> Vec<(String, crate::expr_ast::ExprNode)> {
    word_expressions(crate::word_subst::lifted_calls(tokens, config), registry)
}

pub(crate) fn word_expressions(
    lifted: Vec<crate::word_subst::LiftedCall>,
    registry: &CommandRegistry,
) -> Vec<(String, crate::expr_ast::ExprNode)> {
    let mut expressions = Vec::new();
    for call in lifted {
        let args: Vec<&str> = call.args.iter().map(String::as_str).collect();
        let spec = registry.get(&call.command);
        let joins = spec.is_some_and(|spec| {
            spec.traits
                .contains(tcl_registry::Traits::EXPR_CONCATENATES_ARGS)
        });
        // Every word of a joined expression is read, not only the first.
        let indices = if joins {
            (0..args.len()).collect()
        } else {
            registry.arg_indices_for_role(&call.command, &args, tcl_registry::ArgRole::Expr)
        };
        if joins
            && args.len() > 1
            && call.arg_words.len() == args.len()
            && call.arg_words.iter().all(|word| {
                matches!(
                    word,
                    WordExpr::Literal { .. } | WordExpr::BracedLiteral { .. }
                )
            })
        {
            if call
                .arg_words
                .iter()
                .any(|word| matches!(word, WordExpr::BracedLiteral { .. }))
            {
                // `args` keeps each word's braces, which would make a braced
                // word a string operand: `expr {$k} + 1` reads `k` (#3423).
                let words: Vec<String> = call.arg_words.iter().map(WordExpr::legacy_text).collect();
                let expr = crate::parse_expr_for_profile(&words.join(" "), registry.profile());
                expressions.push((call.command, expr));
            }
            continue;
        }
        for idx in indices {
            if let Some(WordExpr::BracedLiteral { text, .. }) = call.arg_words.get(idx) {
                expressions.push((
                    call.command.clone(),
                    crate::parse_expr_for_profile(text, registry.profile()),
                ));
            }
        }
    }
    expressions
}

/// Whether the registry describes `name` — accepting a space-joined
/// *ensemble subcommand* spelling (`dict for`, `dict map`) as well as a plain
/// command name.
///
/// The CFG's synthetic loop header names itself that way
/// (`cfg_builder::cfg_lower::lower_foreach`), and `registry.get` keys only on
/// whole command names, so a plain `get` would report a `dict for` header as
/// *unclassified* and read its braced value word as a substitution.  Mirrors
/// the base/sub split `shimmer::use_site::foreach_header_expected_type`
/// already does for the same statement.
fn registry_describes(registry: &CommandRegistry, name: &str) -> bool {
    if registry.get(name).is_some() {
        return true;
    }
    name.split_once(' ').is_some_and(|(base, sub)| {
        registry
            .get(base)
            .is_some_and(|spec| spec.resolve_subcommand(sub).is_some())
    })
}

/// One `(argument word, name found in it)` pair, with the facts
/// [`braced_word_class`] decides on.
struct BracedWordSite<'a> {
    /// The word is a brace-quoted literal — Tcl substitutes nothing in it.
    braced: bool,
    /// The registry gives this position a role whose word the callee
    /// re-evaluates in the *calling* frame (`Body` / `Expr`).
    evaluated_in_frame: bool,
    /// The registry has a `CommandSpec` for this command at all.
    described: bool,
    /// The word's text (braces already stripped).
    word: &'a str,
    /// The name the scan found inside it.
    name: &'a str,
    /// The registry, asked which words of the word's own commands bind a
    /// variable — see [`crate::script_binds::script_binds_name`].
    registry: &'a CommandRegistry,
    /// The document's lexing configuration — the word is re-segmented as a
    /// script below, and that re-read must draw the same word boundaries the
    /// document's own grammar draws.
    config: tcl_lexer::LexerConfig,
}

/// How this statement consumes `site.name`.
///
/// Tcl substitutes nothing inside `{…}`, so a braced word is never read *at*
/// the call site. What the word then **is** falls into three kinds, and the
/// answer differs per kind:
///
/// - **script, this frame** — `expr {$a + $b}`, `if {$c} …`: the callee
///   re-evaluates the text where the caller's variables are in scope, so the
///   name really is read here. [`UseClass::Substituted`].
/// - **data** — a braced word of a command the registry *describes*, at a
///   role that never evaluates it: `puts {$y}`, `string match {$pat*} …`,
///   `lsort -command {cmp $x}`. The registry is the authority that nothing
///   here evaluates the word in this frame, so there is no read.
///   [`UseClass::Quoted`].
/// - **unclassified** — a braced word of a command the registry does *not*
///   describe: a user proc, an unknown definer. It may be a script, and if it
///   is it may run in this frame — a wrapper that hands it to an
///   `uplevel`-ing worker does exactly that, and tclsh then errors on an
///   unset name — so the read stands. **Unless** the word binds the name
///   itself: then the read is of that script's own local whichever frame it
///   runs in, which is the shape an un-hooked definer body takes.
fn braced_word_class(site: &BracedWordSite<'_>) -> UseClass {
    if !site.braced || site.evaluated_in_frame {
        return UseClass::Substituted;
    }
    if site.described
        || crate::script_binds::script_binds_name(
            site.word,
            site.name,
            crate::script_binds::Ownership::Bindings,
            site.registry,
            site.config,
        )
    {
        return UseClass::Quoted;
    }
    UseClass::Substituted
}

/// Reads of a non-lowered (`-glob`/`-regexp`, or `-exact` with a fall-through
/// arm) `switch` kept opaque in a CFG block: the subject word, every arm
/// pattern, and the *free* reads of each arm/default body.
///
/// The arm bodies are the *only* scripts in the pipeline that reach SSA
/// un-lowered, so this walk is the one place a `UseClass` would otherwise be
/// invented rather than derived. It is threaded through instead: a
/// brace-quoted data word inside an arm keeps the same
/// [`UseClass::Quoted`] it would carry had the arm been lowered, so
/// read-before-set skips it while liveness still honours it.
///
/// The subject is read before any arm assigns, and so is every name an arm
/// reads before its own write ([`arm_entry_reads`]): `default {lappend r d}`
/// reads the `r` the `switch` began with even when every arm writes `r`
/// (#3080). Both go to `reads_own_def`, so a name the `switch` defines keeps
/// those reads.
///
/// Every SSA pass and read walk of an enclosing script asks again, and each
/// answer lowers the arms, which asks again for any `switch` nested in them.
/// The answers are memoised by the `switch`'s content for the duration of the
/// outermost call, so a chain of nested switches costs one analysis each.
fn switch_reads(
    subject: &str,
    arms: &[crate::ir::SwitchArm],
    default_body: Option<&crate::ir::Script>,
    patterns_braced: bool,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    reads_own_def: &mut BTreeSet<String>,
) -> ClassifiedUses {
    type Key = (
        String,
        Vec<crate::ir::SwitchArm>,
        Option<crate::ir::Script>,
        bool,
    );
    type Memo = (usize, HashMap<Key, (ClassifiedUses, BTreeSet<String>)>);
    thread_local! {
        static MEMO: std::cell::RefCell<Memo> = std::cell::RefCell::new((0, HashMap::new()));
    }
    let key: Key = (
        subject.to_owned(),
        arms.to_vec(),
        default_body.cloned(),
        patterns_braced,
    );
    if let Some((reads, own)) = MEMO.with(|memo| memo.borrow().1.get(&key).cloned()) {
        reads_own_def.extend(own);
        return reads;
    }
    MEMO.with(|memo| memo.borrow_mut().0 += 1);
    let mut own = BTreeSet::new();
    let reads = switch_reads_uncached(
        subject,
        arms,
        default_body,
        patterns_braced,
        scanner,
        registry,
        &mut own,
    );
    MEMO.with(|memo| {
        let mut memo = memo.borrow_mut();
        memo.0 -= 1;
        if memo.0 == 0 {
            memo.1.clear();
        } else {
            memo.1.insert(key, (reads.clone(), own.clone()));
        }
    });
    reads_own_def.extend(own);
    reads
}

fn switch_reads_uncached(
    subject: &str,
    arms: &[crate::ir::SwitchArm],
    default_body: Option<&crate::ir::Script>,
    patterns_braced: bool,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
    reads_own_def: &mut BTreeSet<String>,
) -> ClassifiedUses {
    let mut reads = ClassifiedUses {
        substituted: scanner.scan_word(subject, registry),
        quoted: BTreeSet::new(),
        by_name: BTreeSet::new(),
    };
    reads_own_def.extend(reads.substituted.iter().cloned());
    for arm in arms {
        // A pattern from the canonical single braced `{pat body …}` block is a
        // literal list element — tclsh 9.0.4: `proc f {z} {switch -glob $z
        // {$a* {puts hit} default {puts miss}}}; f {$a}` prints `hit` with `a`
        // undefined. Supplied as separate words (`switch $s $pat {body}`) the
        // pattern does substitute. Same classification the lowered `-exact`
        // path already applies to its patterns.
        let pattern_sink = if patterns_braced {
            &mut reads.quoted
        } else {
            &mut reads.substituted
        };
        pattern_sink.extend(scanner.scan_word(&arm.pattern, registry));
    }
    for body in arms
        .iter()
        .filter_map(|arm| arm.body.as_ref())
        .chain(default_body)
    {
        // The read keeps the store before the `switch` live. It is quoted:
        // whether it may see an unset cell depends on guards, conditions and
        // completions inside the arm that the collapsed statement cannot
        // carry, so read-before-set is left to the lowered pipeline.
        let at_entry = arm_entry_reads(body, scanner, registry);
        let mut free = free_reads_in_script(body, scanner, registry);
        // A substitution in the arm sets the name before every read of it
        // (`set rc [catch {…} err]; puts $err`).
        if !destroys_a_variable(body, registry) {
            let mut written = BTreeSet::new();
            nested_writes(body, registry, &mut written);
            (free.substituted).retain(|name| at_entry.contains(name) || !written.contains(name));
        }
        reads.merge(free);
        reads.quoted.extend(at_entry.iter().cloned());
        reads_own_def.extend(at_entry);
    }
    reads
}

/// Whether a command of `body`, or one in a `[…]` there, unsets a variable.
fn destroys_a_variable(body: &crate::ir::Script, registry: &CommandRegistry) -> bool {
    use crate::ir_helpers::{destroyed_by_commands, evaluated_command_substitutions};
    let mut found = false;
    crate::ir::for_each_statement(body, &mut |stmt| {
        found = found
            || crate::cfg_builder::destroyed_names(stmt, registry).is_some()
            || !destroyed_by_commands(
                evaluated_command_substitutions(stmt, registry).all_commands(),
                registry,
            )
            .is_empty();
    });
    found
}

/// The names `body`, run as an opaque `switch` arm, may read before it writes
/// them: a read whose SSA version may be the one the arm began with, through
/// φs and the bindings of clobbered versions. The arm is built as its own CFG
/// and SSA, so conditions, short-circuits, loops and jumps order the reads
/// exactly as they do everywhere else. Unreachable blocks read nothing.
fn arm_entry_reads(
    body: &crate::ir::Script,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> BTreeSet<String> {
    let func =
        crate::cfg_builder::build_cfg_function("::__switch_arm", body, true, registry, false);
    let ssa = build_ssa(&func, registry);
    let mut phis: HashMap<(Symbol, Version), Vec<Version>> = HashMap::new();
    for block in ssa.blocks.values() {
        for phi in &block.phis {
            phis.insert(
                (phi.name, phi.version),
                phi.incoming.values().copied().collect(),
            );
        }
    }
    let entry = |symbol: Symbol, version: Version| {
        reaches_entry(&ssa, &phis, symbol, version, &mut HashSet::new())
    };
    let mut out = BTreeSet::new();
    let reachable = func.reachable_blocks();
    for (id, block) in ssa.blocks.iter().filter(|(id, _)| reachable.contains(*id)) {
        for statement in &block.statements {
            for (&symbol, &version) in &statement.uses {
                if entry(symbol, version) {
                    out.insert(ssa.var_name(symbol).to_owned());
                }
            }
        }
        let terminator = func.blocks.get(id).and_then(|b| b.terminator.as_ref());
        let terminator_reads = scanner.scan_terminator(terminator, registry);
        for name in terminator_reads {
            let version = ssa
                .var_symbol(&name)
                .and_then(|symbol| block.exit_versions.get(&symbol))
                .copied()
                .unwrap_or(0);
            if ssa
                .var_symbol(&name)
                .is_none_or(|symbol| entry(symbol, version))
            {
                out.insert(name);
            }
        }
    }
    out
}

/// Whether `version` of `symbol` may be the value the function began with.
fn reaches_entry(
    ssa: &SsaFunction,
    phis: &HashMap<(Symbol, Version), Vec<Version>>,
    symbol: Symbol,
    version: Version,
    seen: &mut HashSet<(Symbol, Version)>,
) -> bool {
    let version = ssa.binding_version(symbol, version);
    if version == 0 {
        return true;
    }
    if !seen.insert((symbol, version)) {
        return false;
    }
    phis.get(&(symbol, version)).is_some_and(|incoming| {
        incoming
            .iter()
            .any(|&v| reaches_entry(ssa, phis, symbol, v, seen))
    })
}

/// Reads a collapsed body consumes from the *outer* scope: its reads minus its
/// own defs (so arm-local temporaries — `set tmp 1; puts $tmp` — aren't seen as
/// outer reads). The def set is completed with the `for`-init/next and
/// if/while/for condition command-sub defs that `defs_from_ir_script` omits.
fn free_reads_in_script(
    script: &crate::ir::Script,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> ClassifiedUses {
    let mut defs: HashSet<String> = crate::ir_helpers::defs_from_ir_script(script)
        .into_iter()
        .collect();
    defs.extend(collapsed_extra_defs(script, registry, 0));
    let mut reads = reads_in_script(script, scanner, registry);
    reads.remove_defs(&defs);
    reads
}

/// Recursively collect classified variable reads from an un-lowered IR script.
fn reads_in_script(
    script: &crate::ir::Script,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> ClassifiedUses {
    let mut reads = ClassifiedUses::default();
    for stmt in &script.statements {
        reads.merge(reads_in_stmt(stmt, scanner, registry));
    }
    reads
}

/// Classified variable reads of a single statement, recursing into nested
/// bodies. Leaf reads come from [`uses_of_classified`] (which resolves a
/// nested `Statement::Switch` via [`switch_reads`]); structured statements are
/// walked here because they are not lowered inside an opaque switch arm.
///
/// Every context this walk adds by hand — an `if`/`while`/`for` condition, a
/// loop's value word, a nested body — is one the enclosing frame really does
/// evaluate, so it is [`UseClass::Substituted`]; the single exception is a
/// **braced** loop value word, which is literal list text.
fn reads_in_stmt(
    stmt: &Statement,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) -> ClassifiedUses {
    let mut reads = ClassifiedUses::default();
    reads.merge_classified(uses_of_classified(stmt, scanner, registry));
    match stmt {
        Statement::If {
            clauses, else_body, ..
        } => {
            for clause in clauses {
                reads
                    .substituted
                    .extend(scanner.scan_expression(&clause.condition, registry));
                reads.merge(reads_in_script(&clause.body, scanner, registry));
            }
            if let Some(eb) = else_body {
                reads.merge(reads_in_script(eb, scanner, registry));
            }
        }
        Statement::While {
            condition, body, ..
        } => {
            reads
                .substituted
                .extend(scanner.scan_expression(condition, registry));
            reads.merge(reads_in_script(body, scanner, registry));
        }
        Statement::For {
            init,
            condition,
            next,
            body,
            ..
        } => {
            reads.merge(reads_in_script(init, scanner, registry));
            reads
                .substituted
                .extend(scanner.scan_expression(condition, registry));
            reads.merge(reads_in_script(next, scanner, registry));
            reads.merge(reads_in_script(body, scanner, registry));
        }
        Statement::Foreach {
            iterators, body, ..
        } => {
            for it in iterators {
                if let Some(word) = &it.vars_word {
                    reads.substituted.extend(scanner.scan_word(word, registry));
                }
                // A braced value word is literal list text — `foreach n {a $b
                // c}` iterates the three characters `$b`, it does not read
                // `b`. The name is still *recorded*, as `Quoted`: dropping it
                // here would take its liveness use with it and draw a false
                // W220 on a store whose only mention is that word.
                // Classifying is what separates the two.
                let sink = if it.list_braced {
                    &mut reads.quoted
                } else {
                    &mut reads.substituted
                };
                sink.extend(scanner.scan_word(&it.list_arg, registry));
            }
            reads
                .by_name
                .extend(stmt.iterated_array().map(str::to_owned));
            reads.merge(reads_in_script(body, scanner, registry));
        }
        Statement::Catch { body, .. } => {
            reads.merge(reads_in_script(body, scanner, registry));
        }
        Statement::Try {
            body,
            handlers,
            finally_body,
            ..
        } => {
            reads.merge(reads_in_script(body, scanner, registry));
            for handler in handlers {
                for word in handler.substituted_words() {
                    reads.substituted.extend(scanner.scan_word(word, registry));
                }
                reads.merge(reads_in_script(&handler.body, scanner, registry));
            }
            if let Some(fb) = finally_body {
                reads.merge(reads_in_script(fb, scanner, registry));
            }
        }
        _ => {}
    }
    reads
}

/// Depth cap for [`collapsed_extra_defs`]'s recursion over nested
/// `if`/`while`/`for`/`foreach`/`catch`/`try`/`switch` bodies.
/// Transitively bounded via `MAX_LOWER_NEST_DEPTH` (every `Script`
/// feeding SSA construction was built by `crate::lowering`, which already
/// caps its own construction at 256), capped here independently for
/// defence-in-depth and consistency with every other full-tree walker in
/// this crate.
const MAX_COLLAPSED_EXTRA_DEFS_DEPTH: tcl_core_types::RecursionLimit =
    tcl_core_types::RecursionLimit(256);

/// `for`-init/next clause defs and if/while/for condition command-sub defs
/// (`[regexp … -> v]`) that [`crate::ir_helpers::defs_from_ir_script`] does not
/// recurse — recovered for the collapsed-body read subtraction only.
fn collapsed_extra_defs(
    script: &crate::ir::Script,
    registry: &CommandRegistry,
    depth: u32,
) -> BTreeSet<String> {
    use crate::ir_helpers::{defs_from_expr, defs_from_ir_script};
    let mut extra = BTreeSet::new();
    if MAX_COLLAPSED_EXTRA_DEFS_DEPTH.exceeded(depth) {
        return extra;
    }
    for stmt in &script.statements {
        match stmt {
            Statement::If {
                clauses, else_body, ..
            } => {
                for clause in clauses {
                    extra.extend(defs_from_expr(&clause.condition, registry));
                    extra.extend(collapsed_extra_defs(&clause.body, registry, depth + 1));
                }
                if let Some(eb) = else_body {
                    extra.extend(collapsed_extra_defs(eb, registry, depth + 1));
                }
            }
            Statement::While {
                condition, body, ..
            } => {
                extra.extend(defs_from_expr(condition, registry));
                extra.extend(collapsed_extra_defs(body, registry, depth + 1));
            }
            Statement::For {
                init,
                condition,
                next,
                body,
                ..
            } => {
                extra.extend(defs_from_ir_script(init));
                extra.extend(defs_from_ir_script(next));
                extra.extend(defs_from_expr(condition, registry));
                extra.extend(collapsed_extra_defs(init, registry, depth + 1));
                extra.extend(collapsed_extra_defs(next, registry, depth + 1));
                extra.extend(collapsed_extra_defs(body, registry, depth + 1));
            }
            Statement::Foreach { body, .. } | Statement::Catch { body, .. } => {
                extra.extend(collapsed_extra_defs(body, registry, depth + 1));
            }
            Statement::Try {
                body,
                handlers,
                finally_body,
                ..
            } => {
                extra.extend(collapsed_extra_defs(body, registry, depth + 1));
                for handler in handlers {
                    extra.extend(collapsed_extra_defs(&handler.body, registry, depth + 1));
                }
                if let Some(fb) = finally_body {
                    extra.extend(collapsed_extra_defs(fb, registry, depth + 1));
                }
            }
            Statement::Switch {
                arms, default_body, ..
            } => {
                for arm in arms {
                    if let Some(body) = &arm.body {
                        extra.extend(collapsed_extra_defs(body, registry, depth + 1));
                    }
                }
                if let Some(db) = default_body {
                    extra.extend(collapsed_extra_defs(db, registry, depth + 1));
                }
            }
            _ => {}
        }
    }
    extra
}

/// Frame for the iterative rename walk (avoids deep recursion).
struct RenameFrame {
    block: BlockId,
    child_index: usize,
    pushed_vars: Vec<String>,
    phase: RenamePhase,
}

/// Phase within a single rename frame.
enum RenamePhase {
    /// Process phi nodes and statements for this block.
    Enter,
    /// Iterate over dominator-tree children.
    ProcessChildren,
}

/// Name-keyed per-block state produced by the rename walk and consumed when
/// assembling the final SSA blocks. Bundled so the walk and the assembly step
/// share one value instead of threading five parallel maps.
#[derive(Default)]
struct RenameOutputs {
    phi_versions: HashMap<BlockId, HashMap<String, Version>>,
    phi_incoming: HashMap<BlockId, HashMap<String, HashMap<BlockId, Version>>>,
    entry_versions: HashMap<BlockId, HashMap<String, Version>>,
    exit_versions: HashMap<BlockId, HashMap<String, Version>>,
    stmt_infos: HashMap<BlockId, Vec<SsaStatement>>,
    /// The versions live at each call that [`may_read_any_name`].
    unseen_call_versions: Vec<(String, Version)>,
    /// Those of them that a diagnostic counts as read, with every version they
    /// merge.
    named_call_versions: Vec<(String, Version)>,
    /// Those of them that a diagnostic counts as read by themselves.
    plain_call_versions: Vec<(String, Version)>,
}

/// Add variable definitions introduced through a registry-typed instance's
/// class option table (for example a widget's linked input variable).
///
/// The ordinary registry def scan sees direct command heads. Runtime object
/// commands (`.entry configure …`, `$widget configure …`) need the same scan
/// after resolving their receiver class. The method opt-in and the option's
/// external-input bit are both registry data; this layer names neither a
/// method nor an option.
fn enrich_instance_option_defs(
    func: &cfg::Function,
    registry: &CommandRegistry,
) -> Option<cfg::Function> {
    let mut enriched = func.clone();
    let defs = enrich_instance_option_defs_with_initial(
        &mut enriched,
        registry,
        &crate::taint::InstanceClassState::new(),
    );
    (!defs.is_empty()).then_some(enriched)
}

/// Mirror a registry-proven top-level global option definition under Tcl's
/// equivalent bare spelling.
///
/// A widget's deferred `-textvariable` must name a global so it outlives the
/// constructor frame.  The registry/lowerer therefore records its static
/// `VarWrite` as `::name`. At module scope, however, Tcl resolves `$name` to
/// that same global variable.  SSA otherwise interns those spellings as two
/// unrelated variables and loses the input source at the overwhelmingly
/// common top-level `$name` read.  Only the one-segment global spelling has
/// this equivalence: `::ns::name` is not a bare `name` in `::top`.
///
/// This is a scope rule, not a Tk rule. Any registry option declaring a global
/// `VarWrite` gets the same top-level alias, while an ordinary qualified write
/// (`set ::x`, `unset ::x`) does not manufacture a second SSA definition.
/// Procedure bodies retain Tcl's strict local/global distinction.
fn mirror_top_level_global_option_defs(
    func: &mut cfg::Function,
    registry: &CommandRegistry,
) -> bool {
    let mut changed = false;
    for block in func.blocks.values_mut() {
        for statement in &mut block.statements {
            let Statement::Call {
                command,
                canonical_command,
                args,
                defs,
                tokens,
                ..
            } = statement
            else {
                continue;
            };
            let name = canonical_command.as_deref().unwrap_or(command);
            let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let aliases: Vec<String> = registry
                .arg_indices_for_role(name, &arg_refs, tcl_registry::ArgRole::VarWrite)
                .into_iter()
                .filter(|&index| {
                    registry.option_variable_scope(
                        name,
                        &arg_refs,
                        index,
                        registry.own_surface_query(),
                    ) == Some(tcl_registry::VariableScope::Global)
                })
                .filter_map(|index| {
                    let raw = args.get(index)?;
                    let braced = tokens
                        .as_ref()
                        .is_some_and(|tokens| tokens.arg_is_braced_literal(index));
                    let declared = crate::naming::element_var_name_braced(raw, braced);
                    let global = if declared.starts_with("::") {
                        declared.to_owned()
                    } else {
                        format!("::{declared}")
                    };
                    let bare = global.strip_prefix("::")?;
                    (!bare.is_empty() && !bare.contains("::") && defs.contains(&global))
                        .then_some(bare.to_owned())
                })
                .filter(|alias| !defs.contains(alias))
                .collect();
            changed |= !aliases.is_empty();
            defs.extend(aliases);
        }
    }
    changed
}

/// In-place form used by module CFG construction when a procedure begins with
/// proven interpreter-global receiver facts.
pub(crate) fn enrich_instance_option_defs_with_initial(
    func: &mut cfg::Function,
    registry: &CommandRegistry,
    initial: &crate::taint::InstanceClassState,
) -> HashSet<String> {
    let is_top_level = func.top_level;
    let classes = crate::taint::local_instance_classes_with_initial(func, registry, initial);
    let mut instance_defs = HashSet::new();
    for block in func.blocks.values_mut() {
        for statement in &mut block.statements {
            let Statement::Call {
                span,
                command,
                args,
                defs,
                ..
            } = statement
            else {
                continue;
            };
            if args.is_empty() {
                continue;
            }
            let Some(class) =
                crate::taint::unique_instance_class(command, Some(&classes), Some(span.start()))
            else {
                continue;
            };
            let invocation_args: Vec<&str> = args.iter().map(String::as_str).collect();
            let Some(invocation) = registry.resolve_instance_invocation(
                class,
                command,
                &invocation_args,
                registry.own_surface_query(),
            ) else {
                continue;
            };
            if !invocation
                .semantics
                .traits
                .contains(tcl_registry::Traits::CONFIGURES_INSTANCE_OPTIONS)
            {
                continue;
            }
            let option_args: Vec<&str> = args[1..].iter().map(String::as_str).collect();
            for (option_index, candidate) in args[1..].iter().enumerate() {
                if candidate.is_empty() || candidate.contains(['$', '[']) {
                    continue;
                }
                if tcl_registry::taint::taints_var_write(
                    registry,
                    class,
                    &option_args,
                    registry.own_surface_query(),
                    candidate,
                ) {
                    let name = crate::naming::element_var_name(candidate);
                    let name = if registry.option_variable_scope(
                        class,
                        &option_args,
                        option_index,
                        registry.own_surface_query(),
                    ) == Some(tcl_registry::VariableScope::Global)
                        && !name.starts_with("::")
                    {
                        format!("::{name}")
                    } else {
                        name.to_owned()
                    };
                    if !name.is_empty() {
                        instance_defs.insert(name.clone());
                        if !defs.contains(&name) {
                            defs.push(name.clone());
                        }
                        if is_top_level
                            && let Some(bare) = name.strip_prefix("::")
                            && !bare.is_empty()
                            && !bare.contains("::")
                        {
                            instance_defs.insert(bare.to_owned());
                            if !defs.iter().any(|defined| defined == bare) {
                                defs.push(bare.to_owned());
                            }
                        }
                    }
                }
            }
        }
    }
    instance_defs
}

/// Build SSA with dominator-based phi placement and renaming.
///
/// Computes dominators, places phi nodes, then walks the dominator
/// tree to assign SSA version numbers to every variable definition
/// and use.
///
/// This function is inherently long because the rename walk couples
/// version counters, stacks, phi versions, incoming edges, and
/// per-statement use/def maps — splitting it would just scatter the
/// state across many parameters.
// Long renumbering pass with sequential block-walk phases.
/// Intern names that appear *only* in a terminator (a `return $x` value /
/// expr, or a branch condition). The rename walk interns statement and phi
/// names but not terminator reads, so a parameter read solely in the return
/// (`proc p {x} { return $x }`) would otherwise be absent from the interner —
/// leaving `var_symbol` unable to resolve it, which breaks any consumer that
/// resolves such a name (e.g. the interprocedural O103 seed for an
/// argument-sensitive passthrough). Interning is map-membership only; no SSA
/// statement / version map changes, so every analysis result is unaffected.
fn intern_terminator_reads(
    func: &cfg::Function,
    interner: &mut VarInterner,
    scanner: &mut VarReferenceScanner,
    registry: &CommandRegistry,
) {
    for block in func.blocks.values() {
        for u in scanner.scan_terminator(block.terminator.as_ref(), registry) {
            interner.intern(&u);
        }
    }
}

/// Assemble the final [`SsaBlock`] map from the rename walk's outputs: build
/// each block's phi list and intern its name-keyed entry / exit version maps
/// onto the persisted [`Symbol`]-keyed form. Extracted from [`build_ssa`].
fn assemble_ssa_blocks(
    func: &cfg::Function,
    phi_vars: &HashMap<BlockId, HashSet<String>>,
    interner: &mut VarInterner,
    out: &mut RenameOutputs,
) -> HashMap<BlockId, SsaBlock> {
    let mut ssa_blocks: HashMap<BlockId, SsaBlock> = HashMap::new();
    for (bn, block) in &func.blocks {
        let mut phis: Vec<Phi> = Vec::new();
        let mut phi_var_list: Vec<String> = phi_vars
            .get(bn)
            .map_or_default(|s| s.iter().cloned().collect());
        phi_var_list.sort();

        for var in &phi_var_list {
            phis.push(Phi {
                name: interner.intern(var),
                version: out
                    .phi_versions
                    .get(bn)
                    .and_then(|m| m.get(var))
                    .copied()
                    .unwrap_or(0),
                incoming: out
                    .phi_incoming
                    .get(bn)
                    .and_then(|m| m.get(var))
                    .cloned()
                    .unwrap_or_default(),
            });
        }

        // Intern the entry / exit version maps (built name-keyed during the
        // walk) onto the persisted [`Symbol`]-keyed block.
        let intern_versions = |interner: &mut VarInterner, m: HashMap<String, Version>| {
            m.into_iter()
                .map(|(name, ver)| (interner.intern(&name), ver))
                .collect::<HashMap<Symbol, Version>>()
        };
        let entry_v = intern_versions(interner, out.entry_versions.remove(bn).unwrap_or_default());
        let exit_v = intern_versions(interner, out.exit_versions.remove(bn).unwrap_or_default());

        ssa_blocks.insert(
            *bn,
            SsaBlock {
                name: block.name.clone(),
                phis,
                statements: out.stmt_infos.remove(bn).unwrap_or_default(),
                entry_versions: entry_v,
                exit_versions: exit_v,
            },
        );
    }
    ssa_blocks
}

/// Mutable state threaded through the dominator-tree rename walk: the live
/// version stacks / counters keyed by variable name, the use-scanner and
/// name interner, and the accumulated per-block [`RenameOutputs`].
struct RenameWalk {
    version_counter: HashMap<String, Version>,
    stacks: HashMap<String, Vec<Version>>,
    /// Names whose top version changed since the last unseen call marker.
    moved_since_marker: HashSet<String>,
    interner: VarInterner,
    out: RenameOutputs,
    value_clobbers: ValueClobbers,
    clobber_bindings: FxHashMap<(Symbol, Version), Version>,
    /// For each merge placed only for a call to unseen code, the version its
    /// block would otherwise start with.
    before_merge: HashMap<(String, Version), Version>,
}

impl RenameWalk {
    fn new(func: &cfg::Function) -> Self {
        let mut out = RenameOutputs::default();
        for id in func.blocks.keys() {
            out.phi_versions.insert(*id, HashMap::new());
            out.phi_incoming.insert(*id, HashMap::new());
            out.entry_versions.insert(*id, HashMap::new());
            out.exit_versions.insert(*id, HashMap::new());
            out.stmt_infos.insert(*id, Vec::new());
        }
        Self {
            version_counter: HashMap::new(),
            stacks: HashMap::new(),
            moved_since_marker: HashSet::new(),
            interner: VarInterner::default(),
            out,
            value_clobbers: HashMap::new(),
            clobber_bindings: FxHashMap::default(),
            before_merge: HashMap::new(),
        }
    }

    /// Top (current) version of `var`, or `0` when none is live.
    fn top(&self, var: &str) -> Version {
        self.stacks
            .get(var)
            .and_then(|s| s.last().copied())
            .unwrap_or(0)
    }

    /// The names with a live version that `mentions` may read.
    fn mentioned(&self, mentions: &ScriptMentions) -> BTreeSet<String> {
        mentions.among(
            self.stacks
                .iter()
                .filter(|(_, versions)| !versions.is_empty())
                .map(|(name, _)| name.as_str()),
        )
    }

    /// Allocate a fresh version for `var` and push it onto its live stack.
    fn push_new(&mut self, var: &str) -> Version {
        let vn = self.version_counter.get(var).copied().unwrap_or(0) + 1;
        self.version_counter.insert(var.to_owned(), vn);
        self.stacks.entry(var.to_owned()).or_default().push(vn);
        self.moved_since_marker.insert(var.to_owned());
        vn
    }

    /// Snapshot the currently-visible (var, version) pairs (those with a live
    /// version > 0).
    fn visible_versions(&self) -> HashMap<String, Version> {
        self.stacks
            .iter()
            .filter_map(|(name, versions)| {
                let top = *versions.last()?;
                (top > 0).then(|| (name.clone(), top))
            })
            .collect()
    }

    /// Record the versions that the call `marker` marks may read, and which of
    /// them a diagnostic counts as read by it. An alias the call does not place
    /// can only be to a name in a computed word (`p $name`).
    ///
    /// Only a version that moved since the previous marker needs a record: the
    /// others have theirs. A name the call spells keeps its version pending,
    /// because the next call may not spell it.
    fn record_call_reads(&mut self, marker: &Statement, block: &[Statement]) {
        let unseen = is_unseen_call_marker(marker);
        let args = block.iter().find_map(|stmt| match stmt {
            Statement::Call { args, .. }
                if stmt.span() == marker.span() && !is_effect_marker(stmt) =>
            {
                Some(args.as_slice())
            }
            _ => None,
        });
        let any_name =
            !unseen && args.is_none_or(|args| args.iter().any(|arg| arg.contains(['$', '['])));
        if any_name {
            let live = self.visible_versions();
            self.out.unseen_call_versions.extend(live.clone());
            self.out.named_call_versions.extend(live);
            return;
        }
        let args = args.unwrap_or_default();
        for name in args {
            let top = self.top(name);
            if top > 0 {
                self.out.named_call_versions.push((name.clone(), top));
            }
        }
        for name in std::mem::take(&mut self.moved_since_marker) {
            let mut version = self.top(&name);
            if version == 0 {
                continue;
            }
            self.out.unseen_call_versions.push((name.clone(), version));
            if args.contains(&name) {
                self.moved_since_marker.insert(name);
                continue;
            }
            while let Some(&before) = self.before_merge.get(&(name.clone(), version)) {
                version = before;
            }
            if version > 0 {
                self.out.plain_call_versions.push((name, version));
            }
        }
    }

    /// Rename one statement's uses and defs into SSA form: look up each read's
    /// current version (carrying its [`UseClass`] through to `quoted_uses`),
    /// then push a fresh version for each def. Extracted from
    /// [`Self::enter_block`].
    fn rename_statement(
        &mut self,
        stmt: &Statement,
        read: &StatementRead,
        switch_may: &[String],
        frame: &mut RenameFrame,
        registry: &CommandRegistry,
        elems: &ArrayElems,
    ) -> SsaStatement {
        let classified = &read.uses;
        let class_of: HashMap<&str, UseClass> = classified
            .iter()
            .map(|(name, class)| (name.as_str(), *class))
            .collect();
        let uses_list: Vec<String> = classified.iter().map(|(name, _)| name.clone()).collect();
        let mut uses_map: HashMap<Symbol, Version> = HashMap::new();
        let mut quoted_uses: HashSet<Symbol> = HashSet::new();
        let mut name_only_uses: HashSet<Symbol> = HashSet::new();
        // A base read (`$a($i)`, `array get a`) reads every known
        // constant-keyed element — record their versions so the element chains
        // are live. A fanned element inherits its base's class: reached only
        // through a quoted base mention it is no more definite than that
        // mention.
        let fanned = expand_uses(&uses_list, &[], elems);
        for var in uses_list.iter().chain(fanned.iter()) {
            let v = self.top(var);
            let sym = self.interner.intern(var);
            if uses_map.insert(sym, v).is_some() {
                continue;
            }
            let class = class_of.get(var.as_str()).copied().or_else(|| {
                let base = &var[..var.find('(')?];
                class_of.get(base).copied()
            });
            match class {
                // No store feeds the first version, so a header that may bind
                // nothing keeps none.
                Some(UseClass::Quoted) if v == 0 && may_keep_its_names(stmt) => {
                    uses_map.remove(&sym);
                }
                // Nor does one make the scalar that `array set` fails on.
                Some(UseClass::Name)
                    if v == 0
                        && only_checks_its_array(
                            stmt,
                            var.split('(').next().unwrap_or(var),
                            registry,
                        ) =>
                {
                    uses_map.remove(&sym);
                }
                Some(UseClass::Quoted) => {
                    quoted_uses.insert(sym);
                }
                Some(UseClass::Name) => {
                    name_only_uses.insert(sym);
                }
                Some(UseClass::Substituted) | None => {}
            }
        }

        let direct_defs = &read.defs;
        // The names an opaque `switch`'s arms may write are may-defs too: the
        // statement leaves each as it was when no arm runs.
        let all_defs: Vec<String> = direct_defs.iter().chain(switch_may).cloned().collect();
        let expanded = expand_defs(&all_defs, elems);
        // A fanned element def is a *may*-write — the dynamic-key /
        // whole-array write may have hit it: record a use of its prior version
        // so type inference joins old and new rather than trusting the written
        // value alone. (The base refresh of an element write is also a may-def,
        // but reads nothing — an extra base use would make dead-store analysis
        // see every element write as an observation of the whole array.)
        for var in self.mentioned(&read.mentions) {
            let version = self.top(&var);
            let symbol = self.interner.intern(&var);
            if let std::collections::hash_map::Entry::Vacant(slot) = uses_map.entry(symbol) {
                slot.insert(version);
                quoted_uses.insert(symbol);
            }
        }
        for var in expanded
            .iter()
            .filter(|v| !direct_defs.contains(v) && v.contains('('))
        {
            let ver = self.top(var);
            uses_map.entry(self.interner.intern(var)).or_insert(ver);
        }
        // An arm's write does not replace the prior value on the paths where
        // no arm runs, so the statement uses it: liveness keeps the store that
        // feeds it and the solver joins the two. The use is `Quoted` — real
        // for liveness, but not a read the source states, so read-before-set
        // never reports it. An element's base refresh is a may-def of the
        // same kind: where no arm writes the element, the array — or the
        // scalar the write would have raised on — holds what it held, so the
        // store before it is used too ([`refreshed_bases`]).
        let may_bases = bases_refreshed_by(switch_may);
        for var in switch_may.iter().cloned().chain(may_bases) {
            let sym = self.interner.intern(&var);
            if let std::collections::hash_map::Entry::Vacant(slot) = uses_map.entry(sym) {
                slot.insert(self.top(&var));
                quoted_uses.insert(sym);
            }
        }
        let mut defs_map: HashMap<Symbol, Version> = HashMap::new();
        let mut may_defs: HashSet<Symbol> = HashSet::new();
        for var in expanded {
            let ver = self.push_new(&var);
            frame.pushed_vars.push(var.clone());
            let sym = self.interner.intern(&var);
            defs_map.insert(sym, ver);
            if !direct_defs.contains(&var) {
                may_defs.insert(sym);
            }
        }

        SsaStatement {
            statement: stmt.clone(),
            uses: uses_map,
            defs: defs_map,
            may_defs,
            quoted_uses,
            name_only_uses,
        }
    }

    /// Process one block on first visit: assign phi versions, record entry /
    /// exit versions, rename statement uses/defs, and seed successors' phi
    /// incoming edges. Extracted from [`build_ssa`]'s rename walk.
    fn enter_block(
        &mut self,
        frame: &mut RenameFrame,
        phi_vars: &HashMap<BlockId, HashSet<String>>,
        inputs: &RenameInputs<'_>,
        clobbers: &UnseenCallClobberNames,
    ) {
        let bn = frame.block;
        let (func, registry, elems) = (inputs.func, inputs.registry, inputs.elems);

        // Process phi nodes — push new versions.
        let mut phi_var_list: Vec<String> = phi_vars
            .get(&bn)
            .map_or_default(|s| s.iter().cloned().collect());
        phi_var_list.sort();

        for var in &phi_var_list {
            let before = self.top(var);
            let ver = self.push_new(var);
            if inputs.merged_for_calls.contains(var) {
                self.before_merge.insert((var.clone(), ver), before);
            }
            frame.pushed_vars.push(var.clone());
            self.out
                .phi_versions
                .get_mut(&bn)
                .unwrap()
                .insert(var.clone(), ver);
            self.out
                .phi_incoming
                .get_mut(&bn)
                .unwrap()
                .entry(var.clone())
                .or_default();
        }

        // Record entry versions.
        let ev = self.visible_versions();
        *self.out.entry_versions.get_mut(&bn).unwrap() = ev;

        // Process statements.
        if let Some(block) = func.blocks.get(&bn) {
            let stmts: Vec<Statement> = block.statements.clone();
            for (index, (stmt, read)) in stmts.iter().zip(inputs.reads.of_block(bn)).enumerate() {
                let info = self.rename_statement(
                    stmt,
                    read,
                    &may_defs_in(func, stmt, registry),
                    frame,
                    registry,
                    elems,
                );
                // The versions held where the call runs, before the fresh
                // ones it leaves are pushed below: the code it reaches may
                // read each of them.
                if may_read_any_name(stmt) {
                    self.record_call_reads(stmt, &stmts);
                }
                self.out.stmt_infos.get_mut(&bn).unwrap().push(info);
                if let Some(names) = clobbers.get(&bn).and_then(|markers| markers.get(&index)) {
                    let mut versions = HashMap::new();
                    for name in names {
                        let prior = self.top(name);
                        let fresh = self.push_new(name);
                        frame.pushed_vars.push(name.clone());
                        let symbol = self.interner.intern(name);
                        versions.insert(symbol, (prior, fresh));
                        // Any clobber that supplied the live version has
                        // already been visited by the rename walk.
                        let binding = self
                            .clobber_bindings
                            .get(&(symbol, prior))
                            .copied()
                            .unwrap_or(prior);
                        self.clobber_bindings.insert((symbol, fresh), binding);
                    }
                    self.value_clobbers
                        .entry(bn)
                        .or_default()
                        .insert(index, versions);
                }
            }
            if let Some(infos) = self.out.stmt_infos.get_mut(&bn) {
                demote_reads_beside_writes(infos);
                drop_reads_of_own_writes(infos);
            }
        }

        // Record exit versions.
        let xv = self.visible_versions();
        *self.out.exit_versions.get_mut(&bn).unwrap() = xv;

        // Fill in phi incoming edges for successors — the terminator's
        // successors plus any `try` exception-edge handler targets, so
        // a handler block's phis see this block's versions.
        for succ in func.block_successors(bn) {
            if !func.blocks.contains_key(&succ) {
                continue;
            }
            let mut succ_phis: Vec<String> = phi_vars
                .get(&succ)
                .map_or_default(|s| s.iter().cloned().collect());
            succ_phis.sort();
            for var in &succ_phis {
                let v = self.top(var);
                self.out
                    .phi_incoming
                    .get_mut(&succ)
                    .unwrap()
                    .entry(var.clone())
                    .or_default()
                    .insert(bn, v);
            }
        }
    }
}

/// Build SSA with dominator-based phi placement and renaming.
///
/// Computes dominators, places phi nodes, then walks the dominator
/// tree to assign SSA version numbers to every variable definition
/// and use.
#[must_use]
pub fn build_ssa(func: &cfg::Function, registry: &CommandRegistry) -> SsaFunction {
    build_ssa_with_config(
        func,
        registry,
        tcl_lexer::LexerConfig::for_profile(registry.profile()),
    )
}

/// Build SSA under the exact lexer configuration that produced `func`.
///
/// Unlike [`build_ssa`], this entry preserves environment-only grammar axes
/// (notably `JimTcl`, which deliberately has no catalogue profile) and host
/// overrides through phi placement, renaming, and terminator-read interning.
#[must_use]
pub fn build_ssa_with_config(
    func: &cfg::Function,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
) -> SsaFunction {
    let mut ssa = build_ssa_for_entry(func, registry, config, None);
    crate::cell_reads::compute(func, &mut ssa, registry);
    ssa
}

/// With known entry bindings, only bound version-zero values need clobbers.
/// A first local store must not follow a fabricated value definition. The
/// caller adds the reads of shared cells, over the edges SCCP leaves
/// ([`crate::cell_reads::restrict_to_edges`]).
pub(crate) fn build_ssa_for_entry(
    func: &cfg::Function,
    registry: &CommandRegistry,
    config: tcl_lexer::LexerConfig,
    entry_bindings: Option<&[String]>,
) -> SsaFunction {
    // Complexity guard: skip the O(blocks·vars) phi placement + rename walk
    // for a pathologically large (usually generated) body. Returns a trivial
    // SSA; the compilation-unit builder likewise produces a trivial analysis
    // and flags the function so per-proc diagnostic passes skip it.
    if is_complexity_guarded(func) {
        return SsaFunction::trivial(func.name.clone(), func.entry, func.block_names().to_vec());
    }

    let config = config.nested().normalized();
    let mut enriched = enrich_instance_option_defs(func, registry);
    if func.top_level {
        let target = enriched.get_or_insert_with(|| func.clone());
        let _ = mirror_top_level_global_option_defs(target, registry);
    }
    let effective = enriched.as_ref().unwrap_or(func);

    // 1. Compute dominance information.  Use the Cooper-Harvey-
    //    Kennedy immediate-dominator algorithm directly — it is
    //    O(N) memory, where the set-based `compute_dominators` is
    //    O(N²) and exhausts memory on a single huge generated proc
    //    (tens of thousands of CFG blocks).
    let idom = compute_idom_fast(effective);
    let df = compute_dominance_frontier(effective, &idom);
    let tree = build_dom_tree(&idom);
    let reads = StatementReads::of(effective, registry, config);
    let elems = collect_array_elems(effective, registry, &reads, config);
    let reachable = effective.reachable_blocks();
    let PhiCandidates {
        nonlocal_names,
        mut defsites,
        merged_for_calls,
    } = nonlocal_names_and_defsites(effective, &reachable, registry, &elems, &reads, config);
    let phi_vars = place_phi_vars(effective, &df, &nonlocal_names, &defsites);
    let inputs = RenameInputs {
        func: effective,
        reads: &reads,
        registry,
        config,
        tree: &tree,
        elems: &elems,
        merged_for_calls: &merged_for_calls,
    };
    let initial = build_ssa_inner(&inputs, &phi_vars, &HashMap::new());
    let clobbers = unseen_call_clobbers(func, &initial, registry, entry_bindings);
    let mut result = if clobbers.is_empty() {
        initial
    } else {
        for (&block, markers) in &clobbers {
            for name in markers.values().flatten() {
                defsites.entry(name.clone()).or_default().insert(block);
            }
        }
        let phi_vars = place_phi_vars(effective, &df, &nonlocal_names, &defsites);
        build_ssa_inner(&inputs, &phi_vars, &clobbers)
    };
    result.idom = idom;
    result.dominance_frontier = df
        .into_iter()
        .map(|(block, frontier)| {
            let mut sorted: Vec<BlockId> = frontier.into_iter().collect();
            sorted.sort_unstable();
            (block, sorted)
        })
        .collect();
    result.dominator_tree = tree;
    result.frame_links = crate::cell_reads::frame_links(effective, &result, registry);
    result
}

/// `versions` and every version a phi among them merges: code that reads the
/// merge reads whichever store ran.
fn with_merged_versions(
    mut versions: HashSet<ValueKey>,
    blocks: &HashMap<BlockId, SsaBlock>,
) -> HashSet<ValueKey> {
    if versions.is_empty() {
        return versions;
    }
    let phis: HashMap<ValueKey, &Phi> = blocks
        .values()
        .flat_map(|block| &block.phis)
        .map(|phi| ((phi.name, phi.version), phi))
        .collect();
    let mut pending: Vec<ValueKey> = versions.iter().copied().collect();
    while let Some(key) = pending.pop() {
        for &version in phis
            .get(&key)
            .into_iter()
            .flat_map(|phi| phi.incoming.values())
        {
            if versions.insert((key.0, version)) {
                pending.push((key.0, version));
            }
        }
    }
    versions
}

fn unseen_call_clobbers(
    func: &cfg::Function,
    initial: &SsaFunction,
    registry: &CommandRegistry,
    entry_bindings: Option<&[String]>,
) -> UnseenCallClobberNames {
    let live = crate::slot_allocation::unseen_call_live_names(func, initial, registry);
    live.into_iter()
        .filter_map(|(block, markers)| {
            if markers.is_empty() {
                return None;
            }
            let block_ssa = &initial.blocks[&block];
            let statements = &block_ssa.statements;
            // A prior definition is enough to rule out version zero.
            let entry_and_defs = entry_bindings.map(|bindings| {
                let mut first_defs = FxHashMap::default();
                for (index, statement) in statements.iter().enumerate() {
                    for &symbol in statement.defs.keys() {
                        first_defs.entry(symbol).or_insert(index);
                    }
                }
                (bindings, first_defs)
            });
            let markers: HashMap<_, _> = markers
                .into_iter()
                .filter_map(|(index, symbols)| {
                    let preceding_defs = index
                        .checked_sub(1)
                        .and_then(|prior| statements.get(prior))
                        .filter(|prior| {
                            prior.statement.is_executable_invocation()
                                && prior.statement.span() == statements[index].statement.span()
                        })
                        .map(|prior| &prior.defs);
                    // The invocation's own outputs already have fresh versions.
                    // Keep their binding evidence; clobber only values carried
                    // through the invocation without an explicit definition.
                    let mut names: Vec<_> = symbols
                        .into_iter()
                        .filter(|symbol| {
                            preceding_defs.is_none_or(|defs| !defs.contains_key(symbol))
                                && entry_and_defs
                                    .as_ref()
                                    .is_none_or(|(bindings, first_defs)| {
                                        block_ssa.entry_versions.contains_key(symbol)
                                            || first_defs
                                                .get(symbol)
                                                .is_some_and(|&def| def < index)
                                            || bindings
                                                .iter()
                                                .any(|name| name == initial.var_name(*symbol))
                                    })
                        })
                        .map(|symbol| initial.var_name(symbol).to_owned())
                        .collect();
                    names.sort();
                    (!names.is_empty()).then_some((index, names))
                })
                .collect();
            (!markers.is_empty()).then_some((block, markers))
        })
        .collect()
}

struct RenameInputs<'a> {
    func: &'a cfg::Function,
    reads: &'a StatementReads,
    registry: &'a CommandRegistry,
    config: tcl_lexer::LexerConfig,
    tree: &'a HashMap<BlockId, Vec<BlockId>>,
    elems: &'a ArrayElems,
    merged_for_calls: &'a FxHashSet<String>,
}

fn build_ssa_inner(
    inputs: &RenameInputs<'_>,
    phi_vars: &HashMap<BlockId, HashSet<String>>,
    clobbers: &UnseenCallClobberNames,
) -> SsaFunction {
    let RenameInputs {
        func,
        registry,
        config,
        tree,
        ..
    } = *inputs;

    // 2. Set up rename state: the transient version stacks / counters, the
    // use-scanner, name interner, and per-block outputs (keyed by variable
    // name / version, interned to `Symbol` when blocks are assembled).
    let mut walk = RenameWalk::new(func);

    // 3. Rename walk — iterative using an explicit stack to avoid
    //    deep recursion on large dominator trees.
    let mut stack: Vec<RenameFrame> = Vec::new();

    if func.blocks.contains_key(&func.entry) {
        stack.push(RenameFrame {
            block: func.entry,
            child_index: 0,
            pushed_vars: Vec::new(),
            phase: RenamePhase::Enter,
        });
    }

    while let Some(frame) = stack.last_mut() {
        match frame.phase {
            RenamePhase::Enter => {
                walk.enter_block(frame, phi_vars, inputs, clobbers);
                frame.phase = RenamePhase::ProcessChildren;
            }

            RenamePhase::ProcessChildren => {
                if let Some(&child) = tree
                    .get(&frame.block)
                    .and_then(|children| children.get(frame.child_index))
                {
                    frame.child_index += 1;
                    stack.push(RenameFrame {
                        block: child,
                        child_index: 0,
                        pushed_vars: Vec::new(),
                        phase: RenamePhase::Enter,
                    });
                } else {
                    // Pop versions pushed in this block.
                    for var in frame.pushed_vars.iter().rev() {
                        if let Some(s) = walk.stacks.get_mut(var) {
                            s.pop();
                            if s.is_empty() {
                                walk.stacks.remove(var);
                            }
                        }
                        walk.moved_since_marker.insert(var.clone());
                    }
                    stack.pop();
                }
            }
        }
    }

    // 4. Assemble SSA blocks.
    let ssa_blocks = assemble_ssa_blocks(func, phi_vars, &mut walk.interner, &mut walk.out);

    let mut scanner = VarReferenceScanner::with_config(RENAME_SCAN, config);
    intern_terminator_reads(func, &mut walk.interner, &mut scanner, registry);

    let unseen_call_versions = std::mem::take(&mut walk.out.unseen_call_versions)
        .into_iter()
        .map(|(name, version)| (walk.interner.intern(&name), version))
        .collect();
    let unseen_call_versions = with_merged_versions(unseen_call_versions, &ssa_blocks);
    let named = std::mem::take(&mut walk.out.named_call_versions)
        .into_iter()
        .map(|(name, version)| (walk.interner.intern(&name), version))
        .collect();
    let mut apparent_call_versions = with_merged_versions(named, &ssa_blocks);
    for (name, version) in std::mem::take(&mut walk.out.plain_call_versions) {
        apparent_call_versions.insert((walk.interner.intern(&name), version));
    }
    let call_merges = std::mem::take(&mut walk.before_merge)
        .into_keys()
        .map(|(name, version)| (walk.interner.intern(&name), version))
        .collect();
    SsaFunction {
        name: func.name.clone(),
        entry: func.entry,
        blocks: ssa_blocks,
        value_clobbers: walk.value_clobbers,
        clobber_bindings: walk.clobber_bindings,
        idom: HashMap::new(),
        dominance_frontier: HashMap::new(),
        dominator_tree: HashMap::new(),
        block_names: func.block_names().to_vec(),
        var_names: walk.interner.names,
        var_to_symbol: walk.interner.to_symbol,
        unseen_call_versions,
        apparent_call_versions,
        call_merges,
        cell_reads: HashMap::new(),
        cell_ties: HashSet::new(),
        frame_links: Vec::new(),
        nested: crate::taint::NestedCache::default(),
    }
}

/// A statement whose `[…]` substitutions write a name reads it before,
/// between and after the write, and the statement's word effects, the
/// definition point the CFG builder pairs with it, define the name, so the
/// statement's own use names the version after the write. No word of it is an
/// operand something may rewrite: each such use becomes a read by name, and
/// the definition point reads the version before the write on the
/// statement's behalf.
fn demote_reads_beside_writes(infos: &mut [SsaStatement]) {
    for call in 0..infos.len() {
        let Some(host) = word_effects_host(infos, call) else {
            continue;
        };
        let written: Vec<Symbol> = infos[call].defs.keys().copied().collect();
        for symbol in written {
            if infos[host].uses.contains_key(&symbol) && !infos[host].quoted_uses.contains(&symbol)
            {
                infos[host].name_only_uses.insert(symbol);
            }
        }
    }
}

/// A script a statement keeps inside itself reads a name it writes as its
/// own: what it consumes of the frame is its reads less its writes, the rule
/// an opaque `switch`'s arms are read by ([`free_reads_in_script`]). An
/// opaque `catch` or a deferred `try` runs its scripts before the call
/// assigns its result and options variables, so the CFG builder states what
/// they write in the marker ahead of the call ([`arm_writes_host`]), and the
/// call's reads of those names are dropped: `catch {set i 0; puts $i}` reads
/// nothing of `i` from the frame. A read after the call reads the marker's
/// may-definition, so a name the scripts only may write is still undefined
/// there on the path where they did not. Like the arms' rule this is blind to
/// order inside the script: a read before the script's own write of the name
/// is dropped too.
fn drop_reads_of_own_writes(infos: &mut [SsaStatement]) {
    for marker in 0..infos.len() {
        let Some(host) = arm_writes_host(infos, marker) else {
            continue;
        };
        let written: Vec<Symbol> = infos[marker].defs.keys().copied().collect();
        for symbol in written {
            infos[host].uses.remove(&symbol);
            infos[host].quoted_uses.remove(&symbol);
            infos[host].name_only_uses.remove(&symbol);
        }
    }
}

/// The statement the [`crate::ir::SyntheticMarker::ArmWrites`] marker at
/// `marker` states the writes of when it stands ahead of it — an opaque
/// `catch` or a deferred `try`: the first statement after it that is no
/// marker, when it shares the marker's span, as the CFG builder puts them.
/// `None` for any other statement, and for the marker that follows an opaque
/// `switch`, whose arms' reads are already free of their own writes.
pub(crate) fn arm_writes_host(infos: &[SsaStatement], marker: usize) -> Option<usize> {
    let statement = &infos.get(marker)?.statement;
    if !is_arm_writes_marker(statement) {
        return None;
    }
    let host = (marker + 1..infos.len()).find(|&i| !is_synthetic_statement(&infos[i].statement))?;
    (infos[host].statement.span() == statement.span()).then_some(host)
}

/// The statement whose words the definition point at `index` states the
/// effects of ([`crate::ir::SyntheticMarker::WordEffects`]): the statement
/// right after it, which the CFG builder pairs with it
/// ([`crate::ir::WordEffectsHost::Statement`]). `None` for any other
/// statement, and for a control statement's words, which no statement holds.
pub(crate) fn word_effects_host(infos: &[SsaStatement], index: usize) -> Option<usize> {
    match infos.get(index)?.statement.word_effects_host()? {
        crate::ir::WordEffectsHost::Statement => {
            let host = index + 1;
            (host < infos.len()).then_some(host)
        }
        crate::ir::WordEffectsHost::Dispatch => None,
    }
}

/// Whether `stmt` is the marker the CFG builder puts where a call to a
/// command the module cannot see runs ([`crate::ir::SyntheticMarker::
/// UnseenCall`]).
pub(crate) fn is_unseen_call_marker(stmt: &Statement) -> bool {
    matches!(
        stmt,
        Statement::Call { tokens: Some(tokens), .. }
            if tokens.synthetic == Some(crate::ir::SyntheticMarker::UnseenCall)
    )
}

/// Whether `stmt` marks a call that may read any name of this frame: one to
/// code the module cannot see, or to a procedure whose `upvar` alias the call
/// does not place (`p $name`).
pub(crate) fn may_read_any_name(stmt: &Statement) -> bool {
    is_unseen_call_marker(stmt)
        || matches!(
            stmt,
            Statement::Barrier { tokens: Some(tokens), .. }
                if tokens.synthetic == Some(crate::ir::SyntheticMarker::CallerFrameOpaque)
        )
}

/// Whether `stmt` is the marker the CFG builder puts beside an opaque
/// `switch`, `catch` or `try` for the names its scripts write
/// ([`crate::ir::SyntheticMarker::ArmWrites`]).
pub(crate) fn is_arm_writes_marker(stmt: &Statement) -> bool {
    matches!(
        stmt,
        Statement::Call { tokens: Some(tokens), .. }
            if tokens.synthetic == Some(crate::ir::SyntheticMarker::ArmWrites)
    )
}

/// Whether `stmt` is the marker for the names a call passes to a command whose
/// registry entry does not describe them
/// ([`crate::ir::SyntheticMarker::PassedNames`]).
pub(crate) fn is_passed_names_marker(stmt: &Statement) -> bool {
    stmt.synthetic_marker() == Some(crate::ir::SyntheticMarker::PassedNames)
}

/// Whether `stmt` is a marker that only states an effect the statement beside
/// it has: where code the module cannot see runs, what the scripts it keeps
/// inside itself write or link, or which names it passes to a command the
/// registry does not describe. It shares its host's span and is no command to run or
/// plan.
pub(crate) fn is_effect_marker(stmt: &Statement) -> bool {
    is_unseen_call_marker(stmt)
        || is_arm_writes_marker(stmt)
        || is_passed_names_marker(stmt)
        || stmt.synthetic_marker() == Some(crate::ir::SyntheticMarker::ScriptLinks)
}

/// Whether `stmt` states may-definitions of the kind [`switch_may_defs`]
/// returns: an opaque `switch`, or a marker.
pub(crate) fn has_arm_may_defs(stmt: &Statement) -> bool {
    matches!(stmt, Statement::Switch { .. }) || is_effect_marker(stmt)
}

/// Whether `stmt` is the header the CFG builder gives a `foreach`-like loop.
pub(crate) fn is_foreach_header(stmt: &Statement) -> bool {
    matches!(
        stmt,
        Statement::Call {
            foreach_groups: Some(_),
            ..
        }
    )
}

/// Whether `stmt` may leave each name it defines as it was, without reading it:
/// the header of a loop that may run no pass, or the names a `try` handler that
/// shares its body may bind.
fn may_keep_its_names(stmt: &Statement) -> bool {
    let is_handler_binding = matches!(
        stmt,
        Statement::Call {
            args,
            tokens: None,
            reads_own_defs: true,
            ..
        } if args.is_empty()
    );
    is_foreach_header(stmt) || is_handler_binding
}

/// Whether `stmt` writes the whole array `name` and names it nowhere else, so
/// its read of `name` is only the check that no scalar has that name (#3403).
fn only_checks_its_array(stmt: &Statement, name: &str, registry: &CommandRegistry) -> bool {
    let Statement::Call {
        command,
        canonical_command,
        args,
        defs,
        reads,
        reads_own_defs: false,
        ..
    } = stmt
    else {
        return false;
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let is_name = |read: &String| read == name;
    defs.iter().any(is_name)
        && !reads.iter().any(is_name)
        && registry
            .invocation_traits(
                canonical_command.as_deref().unwrap_or(command),
                &args,
                registry.own_surface_query(),
            )
            .contains(tcl_registry::Traits::WHOLE_ARRAY_ARG)
}

/// Whether `stmt` is a statement the CFG builder synthesised to carry an
/// effect ([`crate::ir::SyntheticMarker`]).
pub(crate) fn is_synthetic_statement(stmt: &Statement) -> bool {
    match stmt {
        Statement::Call { tokens, .. } | Statement::Barrier { tokens, .. } => tokens
            .as_ref()
            .is_some_and(|tokens| tokens.synthetic.is_some()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cfg::{Block, Function, Terminator};
    use crate::expr_ast::ExprNode;
    use tcl_lexer::Span;

    /// Intern `name` into `func` and insert a fresh block for it, returning
    /// the [`BlockId`]. The shared test idiom for building a CFG by hand.
    fn block(func: &mut Function, name: &str) -> BlockId {
        let id = func.intern_block(name);
        func.blocks.insert(id, Block::new(name));
        id
    }

    fn make_goto(target: BlockId) -> Terminator {
        Terminator::Goto { target, span: None }
    }

    fn make_branch(cond: &str, t: BlockId, f: BlockId) -> Terminator {
        Terminator::Branch {
            condition: ExprNode::Raw { text: cond.into() },
            true_target: t,
            false_target: f,
            span: None,
            condition_base: None,
        }
    }

    fn make_return() -> Terminator {
        Terminator::Return {
            value: None,
            value_word: None,
            span: None,
            expr: None,
            braced: false,
        }
    }

    fn call(span: Span, command: &str, args: &[&str], defs: &[&str]) -> Statement {
        Statement::Call {
            span,
            command: command.into(),
            canonical_command: None,
            args: args.iter().map(|arg| (*arg).into()).collect(),
            defs: defs.iter().map(|name| (*name).into()).collect(),
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        }
    }

    /// `(func, [entry, then, else, end])` for a diamond CFG:
    /// entry → branch → then/else → end → return.
    fn diamond_cfg() -> Function {
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let then = block(&mut func, "then");
        let els = block(&mut func, "else");
        let end = block(&mut func, "end");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_branch("$x", then, els));
        func.blocks.get_mut(&then).unwrap().terminator = Some(make_goto(end));
        func.blocks.get_mut(&els).unwrap().terminator = Some(make_goto(end));
        func.blocks.get_mut(&end).unwrap().terminator = Some(make_return());
        func
    }

    /// Build a loop CFG: entry → header → branch → body → header / end
    fn loop_cfg() -> Function {
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let header = block(&mut func, "header");
        let body = block(&mut func, "body");
        let end = block(&mut func, "end");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(header));
        func.blocks.get_mut(&header).unwrap().terminator = Some(make_branch("$i < 10", body, end));
        func.blocks.get_mut(&body).unwrap().terminator = Some(make_goto(header));
        func.blocks.get_mut(&end).unwrap().terminator = Some(make_return());
        func
    }

    /// Resolve a block name to its id in `func` (test convenience).
    fn id_of(func: &Function, name: &str) -> BlockId {
        func.block_id(name).expect("block name interned")
    }

    // Data structure tests

    #[test]
    fn phi_construction() {
        let phi = Phi {
            name: Symbol(0),
            version: 3,
            incoming: HashMap::from([(BlockId(1), 1), (BlockId(2), 2)]),
        };
        assert_eq!(phi.name, Symbol(0));
        assert_eq!(phi.version, 3);
        assert_eq!(phi.incoming.len(), 2);
    }

    #[test]
    fn ssa_statement_construction() {
        let stmt = SsaStatement {
            statement: Statement::AssignConst {
                span: Span::new(0, 10),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            },
            uses: HashMap::new(),
            defs: HashMap::from([(Symbol(0), 1)]),
            may_defs: std::collections::HashSet::new(),
            quoted_uses: std::collections::HashSet::new(),
            name_only_uses: std::collections::HashSet::new(),
        };
        assert_eq!(stmt.defs[&Symbol(0)], 1);
        assert!(stmt.uses.is_empty());
    }

    #[test]
    fn ssa_block_construction() {
        let block = SsaBlock {
            name: "entry".into(),
            phis: vec![],
            statements: vec![],
            entry_versions: HashMap::new(),
            exit_versions: HashMap::from([(Symbol(0), 1)]),
        };
        assert_eq!(block.name, "entry");
        assert!(block.phis.is_empty());
    }

    #[test]
    fn ssa_function_construction() {
        let func = SsaFunction {
            name: "::test".into(),
            entry: BlockId(0),
            blocks: HashMap::new(),
            value_clobbers: HashMap::new(),
            clobber_bindings: FxHashMap::default(),
            idom: HashMap::new(),
            dominance_frontier: HashMap::new(),
            dominator_tree: HashMap::new(),
            block_names: vec!["entry".into()],
            var_names: Vec::new(),
            var_to_symbol: rustc_hash::FxHashMap::default(),
            unseen_call_versions: HashSet::new(),
            apparent_call_versions: HashSet::new(),
            call_merges: HashSet::new(),
            cell_reads: HashMap::new(),
            cell_ties: HashSet::new(),
            frame_links: Vec::new(),
            nested: crate::taint::NestedCache::default(),
        };
        assert_eq!(func.name, "::test");
    }

    #[test]
    fn var_interner_assigns_first_seen_order_symbols() {
        let mut func = SsaFunction::trivial("::test", BlockId(0), vec!["entry".into()]);
        let x = func.intern_var("x");
        let y = func.intern_var("y");
        assert_eq!(x, Symbol(0));
        assert_eq!(y, Symbol(1));
        // Re-interning a known name returns the existing symbol.
        assert_eq!(func.intern_var("x"), x);
        assert_eq!(func.var_symbol("y"), Some(y));
        assert_eq!(func.var_symbol("missing"), None);
        assert_eq!(func.var_name(x), "x");
        assert_eq!(func.var_names(), ["x".to_string(), "y".to_string()]);
    }

    // defs_of tests

    #[test]
    fn defs_of_assign_const() {
        let stmt = Statement::AssignConst {
            span: Span::new(0, 10),
            name: "x".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        };
        assert_eq!(defs_of(&stmt), vec!["x"]);
    }

    #[test]
    fn defs_of_dynamic_target_name_has_no_static_def() {
        // `set $p 1` / `set ${p} 1` write the variable *named by* `$p`, not
        // `p` itself — an opaque place, so there is no static def.
        for name in ["$p", "${p}", "a$b", "[gen]"] {
            let stmt = Statement::AssignValue {
                span: Span::new(0, 10),
                name: name.into(),
                name_braced: false,
                value: "1".into(),
                value_needs_backsubst: false,
                tokens: None,
            };
            assert!(
                defs_of(&stmt).is_empty(),
                "dynamic target {name:?} must not be a static def"
            );
        }
        // A constant-keyed array element defs its own per-element variable
        // (the rename walk adds the base def alongside); a dynamic key
        // stays on the base.
        let arr = Statement::AssignValue {
            span: Span::new(0, 10),
            name: "arr(idx)".into(),
            name_braced: false,
            value: "1".into(),
            value_needs_backsubst: false,
            tokens: None,
        };
        assert_eq!(defs_of(&arr), vec!["arr(idx)"]);
        let dyn_key = Statement::AssignValue {
            span: Span::new(0, 10),
            name: "arr($i)".into(),
            name_braced: false,
            value: "1".into(),
            value_needs_backsubst: false,
            tokens: None,
        };
        assert_eq!(defs_of(&dyn_key), vec!["arr"]);
        // Braces suppress substitution: the key is the literal text `$i`.
        let braced = Statement::AssignValue {
            span: Span::new(0, 10),
            name: "arr($i)".into(),
            name_braced: true,
            value: "1".into(),
            value_needs_backsubst: false,
            tokens: None,
        };
        assert_eq!(defs_of(&braced), vec!["arr($i)"]);
    }

    #[test]
    fn is_dynamic_write_target_classifies_names() {
        assert!(is_dynamic_write_target("$p", false));
        assert!(is_dynamic_write_target("${p}", false));
        assert!(is_dynamic_write_target("a$b", false));
        assert!(is_dynamic_write_target("[gen]", false));
        assert!(!is_dynamic_write_target("p", false));
        assert!(!is_dynamic_write_target("arr(idx)", false));
        assert!(!is_dynamic_write_target("ns::var", false));
    }

    #[test]
    fn brace_quoted_write_target_is_not_dynamic() {
        // `set {$n} 1` names the literal variable `$n`; the braces suppress
        // every substitution, so nothing about the target is computed.
        // tclsh 9.0.4 / 8.6.14 (identical):
        //   set {$n} v; info exists {$n} → 1 ; info exists n → 0
        assert!(!is_dynamic_write_target("$n", true));
        assert!(!is_dynamic_write_target("${n}", true));
        assert!(!is_dynamic_write_target("[gen]", true));
        assert!(!is_dynamic_write_target("$a(k)", true));
        // TN control: the same spellings *unbraced* are still dynamic.
        assert!(is_dynamic_write_target("$n", false));
        assert!(is_dynamic_write_target("[gen]", false));
    }

    #[test]
    fn defs_of_incr() {
        let stmt = Statement::Incr {
            span: Span::new(0, 10),
            name: "i".into(),
            name_braced: false,
            amount: None,
            amount_braced: false,
            safe_on_uninit: false,
        };
        assert_eq!(defs_of(&stmt), vec!["i"]);
    }

    #[test]
    fn defs_of_call_with_defs() {
        let stmt = Statement::Call {
            span: Span::new(0, 20),
            command: "lappend".into(),
            canonical_command: None,
            args: vec!["list".into(), "item".into()],
            defs: vec!["list".into()],
            reads: vec![],
            reads_own_defs: true,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        assert_eq!(defs_of(&stmt), vec!["list"]);
    }

    #[test]
    fn defs_of_call_no_defs() {
        let stmt = Statement::Call {
            span: Span::new(0, 10),
            command: "puts".into(),
            canonical_command: None,
            args: vec!["hello".into()],
            defs: vec![],
            reads: vec![],
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: None,
            foreach_groups: None,
        };
        assert!(defs_of(&stmt).is_empty());
    }

    #[test]
    fn defs_of_return() {
        let stmt = Statement::Return {
            span: Span::new(0, 10),
            value: Some("1".into()),
            value_word: None,
            expr: None,
            command_binding: None,
            braced: false,
        };
        assert!(defs_of(&stmt).is_empty());
    }

    #[test]
    fn defs_of_barrier_trace() {
        let stmt = Statement::Barrier {
            span: Span::new(0, 30),
            reason: "trace".into(),
            command: "trace".into(),
            canonical_command: None,
            args: vec!["add".into(), "variable".into(), "$x".into()],
            tokens: None,
        };
        assert_eq!(defs_of(&stmt), vec!["x"]);
    }

    #[test]
    fn defs_of_barrier_dict_for() {
        let stmt = Statement::Barrier {
            span: Span::new(0, 30),
            reason: "dict for".into(),
            command: "dict::for".into(),
            canonical_command: None,
            args: vec!["k v".into(), "$d".into()],
            tokens: None,
        };
        assert_eq!(defs_of(&stmt), vec!["k", "v"]);
    }

    /// Loop-header barriers resolve via the registry's `loop_list_header`
    /// flag — the ensemble-rewritten spellings work, and a user proc that
    /// merely ENDS in `::for` does not have its first argument misread as
    /// loop variables (the old suffix match did exactly that).
    #[test]
    fn defs_of_barrier_loop_header_via_registry() {
        let reg = CommandRegistry::build_default();
        let barrier = |command: &str| Statement::Barrier {
            span: Span::new(0, 30),
            reason: "loop".into(),
            command: command.into(),
            canonical_command: None,
            args: vec!["k v".into(), "$d".into()],
            tokens: None,
        };
        for cmd in ["::tcl::dict::for", "dict::for", "::tcl::dict::map"] {
            assert_eq!(
                defs_of_with_registry(&barrier(cmd), Some(&reg)),
                vec!["k", "v"],
                "{cmd} is a registry loop-list-header subcommand"
            );
        }
        assert_eq!(
            defs_of_with_registry(&barrier("::tcl::array::for"), Some(&reg)),
            vec!["k", "v"],
            "array for shares the loop-list-header shape"
        );
        assert!(
            !defs_of_with_registry(&barrier("my::for"), Some(&reg))
                .iter()
                .any(|d| d == "k" || d == "v"),
            "a user proc ending in ::for must not be misread as a loop header"
        );
    }

    #[test]
    fn defs_of_barrier_loop_header_uses_tcl_list_grammar() {
        let reg = CommandRegistry::build_default();
        let barrier = |var_list: &str| Statement::Barrier {
            span: Span::new(0, 30),
            reason: "loop".into(),
            command: "::tcl::dict::for".into(),
            canonical_command: None,
            args: vec![var_list.into(), "$d".into()],
            tokens: None,
        };

        assert_eq!(
            defs_of_with_registry(
                &barrier(r#"{one name} "two name" three\ name plain"#),
                Some(&reg),
            ),
            vec!["one name", "two name", "three name", "plain"],
        );
        assert!(
            defs_of_with_registry(&barrier("{unterminated"), Some(&reg)).is_empty(),
            "a malformed var-list fails before defining loop variables"
        );
    }

    /// `tcltest::test` body indices come from the spec's arg-role resolver
    /// (option-keyed `-setup`/`-body`/`-cleanup` values plus the legacy
    /// positional body) via the generic `ArgRole::Body` walk, not a
    /// `command == "test"` special case.
    #[test]
    fn structural_body_indices_tcltest_via_registry() {
        use tcl_registry::ArgRole;
        let reg = CommandRegistry::build_default();
        // Option form: -setup and -body values are Body roles; -result's is
        // not. Both the qualified and the exported bare spelling resolve.
        let option_form = [
            "n",
            "d",
            "-setup",
            "{set x 1}",
            "-body",
            "{incr x}",
            "-result",
            "2",
        ];
        let got = reg.arg_indices_for_role("tcltest::test", &option_form, ArgRole::Body);
        assert_eq!(got, vec![3, 5], "option-form bodies via the option model");
        // The bare `test` spelling is NOT a registry key: it resolves only
        // through the lowering's namespace-import canonicalisation (which
        // stamps `canonical_command` — threaded into the SSA lookups). A
        // user proc that merely happens to be called `test` must not pick
        // up tcltest body semantics, which the old string match caused.
        assert!(
            reg.arg_indices_for_role("test", &option_form, ArgRole::Body)
                .is_empty()
        );
        // Legacy positional form: body is the penultimate argument.
        let legacy = ["n", "d", "{incr x}", "1"];
        let got = reg.arg_indices_for_role("tcltest::test", &legacy, ArgRole::Body);
        assert_eq!(got, vec![2], "legacy positional body");
        // Option form with NO body options marks nothing (and must not fall
        // back to the positional branch: `-result` is not a body).
        let no_body = ["n", "d", "-result", "2"];
        let got = reg.arg_indices_for_role("tcltest::test", &no_body, ArgRole::Body);
        assert!(got.is_empty(), "no body options → no body roles: {got:?}");
        // The generic structural walk consumes the same roles (braced-token
        // filtering applies on real token streams; `None` tokens filter all,
        // so only the empty expectation is assertable here).
        let no_body_args: Vec<String> = no_body.iter().map(|s| (*s).to_string()).collect();
        assert!(structural_body_indices("tcltest::test", &no_body_args, None, &reg).is_empty());
    }

    /// `trace add variable` defs route through the registry's
    /// `ArgRole::VarWrite` query rather than a string match.
    #[test]
    fn defs_of_barrier_trace_via_registry() {
        let reg = CommandRegistry::build_default();
        let stmt = Statement::Barrier {
            span: Span::new(0, 30),
            reason: "trace".into(),
            command: "trace".into(),
            canonical_command: None,
            args: vec!["add".into(), "variable".into(), "$x".into()],
            tokens: None,
        };
        assert_eq!(defs_of_with_registry(&stmt, Some(&reg)), vec!["x"]);
    }

    /// `trace add execution` does NOT define a variable — the
    /// command name being traced is not a `VarWrite` target.
    #[test]
    fn defs_of_barrier_trace_add_execution_no_def() {
        let reg = CommandRegistry::build_default();
        let stmt = Statement::Barrier {
            span: Span::new(0, 30),
            reason: "trace".into(),
            command: "trace".into(),
            canonical_command: None,
            args: vec!["add".into(), "execution".into(), "foo".into()],
            tokens: None,
        };
        assert!(defs_of_with_registry(&stmt, Some(&reg)).is_empty());
    }

    /// `global x y z` produces NO defs from the registry path
    /// (`var_scoping` handles the per-arg list).  Without the
    /// `CREATES_DYNAMIC_BARRIER` skip, the role-driven walk would
    /// only mark `x` (partial defs) and miss `y` / `z`.
    #[test]
    fn defs_of_barrier_global_vararg_no_partial_defs() {
        let reg = CommandRegistry::build_default();
        let stmt = Statement::Barrier {
            span: Span::new(0, 30),
            reason: "global".into(),
            command: "global".into(),
            canonical_command: None,
            args: vec!["x".into(), "y".into(), "z".into()],
            tokens: None,
        };
        assert!(defs_of_with_registry(&stmt, Some(&reg)).is_empty());
    }

    /// `variable a b c` — same vararg-list shape as
    /// `global`, same skip.
    #[test]
    fn defs_of_barrier_variable_vararg_no_partial_defs() {
        let reg = CommandRegistry::build_default();
        let stmt = Statement::Barrier {
            span: Span::new(0, 30),
            reason: "variable".into(),
            command: "variable".into(),
            canonical_command: None,
            args: vec!["a".into(), "b".into(), "c".into()],
            tokens: None,
        };
        assert!(defs_of_with_registry(&stmt, Some(&reg)).is_empty());
    }

    // Dominator tests

    #[test]
    fn dominators_linear() {
        // entry → b1 → b2 → return
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        let b1 = block(&mut func, "b1");
        let b2 = block(&mut func, "b2");
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(b1));
        func.blocks.get_mut(&b1).unwrap().terminator = Some(make_goto(b2));
        func.blocks.get_mut(&b2).unwrap().terminator = Some(make_return());

        let dom = compute_dominators(&func);
        assert_eq!(dom[&entry], HashSet::from([entry]));
        assert_eq!(dom[&b1], HashSet::from([entry, b1]));
        assert_eq!(dom[&b2], HashSet::from([entry, b1, b2]));
    }

    #[test]
    fn dominators_diamond() {
        let func = diamond_cfg();
        let entry = func.entry;
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );
        let dom = compute_dominators(&func);

        // entry dominates everything
        for id in func.blocks.keys() {
            assert!(dom[id].contains(&entry));
        }
        // then and else are not dominated by each other
        assert!(!dom[&then].contains(&els));
        assert!(!dom[&els].contains(&then));
        // end is dominated by entry but not by then or else
        assert!(dom[&end].contains(&entry));
        assert!(!dom[&end].contains(&then));
        assert!(!dom[&end].contains(&els));
    }

    #[test]
    fn idom_diamond() {
        let func = diamond_cfg();
        let entry = func.entry;
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );
        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);

        assert_eq!(idom[&entry], None);
        assert_eq!(idom[&then], Some(entry));
        assert_eq!(idom[&els], Some(entry));
        assert_eq!(idom[&end], Some(entry));
    }

    #[test]
    fn idom_loop() {
        let func = loop_cfg();
        let entry = func.entry;
        let (header, body, end) = (
            id_of(&func, "header"),
            id_of(&func, "body"),
            id_of(&func, "end"),
        );
        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);

        assert_eq!(idom[&entry], None);
        assert_eq!(idom[&header], Some(entry));
        assert_eq!(idom[&body], Some(header));
        assert_eq!(idom[&end], Some(header));
    }

    #[test]
    fn compute_idom_fast_matches_reference() {
        // The production CHK path (`compute_idom_fast`) must produce
        // exactly the same immediate dominators as the set-based
        // reference (`compute_idom` over `compute_dominators`) across
        // linear / diamond / loop shapes.
        let mut linear = Function::new("::test", "entry");
        let entry = linear.entry;
        let b1 = block(&mut linear, "b1");
        let b2 = block(&mut linear, "b2");
        linear.blocks.get_mut(&entry).unwrap().terminator = Some(make_goto(b1));
        linear.blocks.get_mut(&b1).unwrap().terminator = Some(make_goto(b2));
        linear.blocks.get_mut(&b2).unwrap().terminator = Some(make_return());

        for func in [linear, diamond_cfg(), loop_cfg()] {
            let reference = compute_idom(&func, &compute_dominators(&func));
            let fast = compute_idom_fast(&func);
            assert_eq!(fast, reference, "CHK idom diverged for {:?}", func.entry);
        }
    }

    #[test]
    fn compute_idom_fast_handles_long_chain_without_blowup() {
        // A long chain of `if`-style diamonds (the shape a big
        // generated dispatch proc lowers to) must compute quickly via
        // CHK — this is the regression for the analyser stalling /
        // OOMing on machine-generated files.
        let mut func = Function::new("::big", "b0");
        let n = 4000;
        for i in 0..n {
            let cur = func.intern_block(format!("b{i}"));
            func.blocks
                .entry(cur)
                .or_insert_with(|| Block::new(format!("b{i}")));
            let then = block(&mut func, &format!("t{i}"));
            let next = block(&mut func, &format!("b{}", i + 1));
            func.blocks.get_mut(&then).unwrap().terminator = Some(make_return());
            func.blocks.get_mut(&cur).unwrap().terminator = Some(make_branch("c", then, next));
        }
        let bn = id_of(&func, &format!("b{n}"));
        func.blocks.get_mut(&bn).unwrap().terminator = Some(make_return());
        let idom = compute_idom_fast(&func);
        // Each chain block's idom is the previous chain block.
        assert_eq!(idom[&id_of(&func, "b1")], Some(id_of(&func, "b0")));
        assert_eq!(idom[&bn], Some(id_of(&func, &format!("b{}", n - 1))));
        assert_eq!(idom[&id_of(&func, "b0")], None);
    }

    #[test]
    fn dominance_frontier_diamond() {
        let func = diamond_cfg();
        let entry = func.entry;
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );
        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let df = compute_dominance_frontier(&func, &idom);

        // then and else have "end" in their dominance frontier
        assert!(df[&then].contains(&end));
        assert!(df[&els].contains(&end));
        // entry has no dominance frontier
        assert!(df[&entry].is_empty());
    }

    #[test]
    fn dominance_frontier_loop() {
        let func = loop_cfg();
        let entry = func.entry;
        let (header, body) = (id_of(&func, "header"), id_of(&func, "body"));
        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let df = compute_dominance_frontier(&func, &idom);

        // body has "header" in its dominance frontier (back edge)
        assert!(df[&body].contains(&header));
        // entry strictly dominates header, so header is NOT in entry's DF
        assert!(
            df[&entry].is_empty(),
            "entry's DF should be empty; got {:?}",
            df[&entry]
        );
    }

    #[test]
    fn dom_tree_diamond() {
        let func = diamond_cfg();
        let entry = func.entry;
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );
        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let tree = build_dom_tree(&idom);

        // entry's children include then, else, end (all directly dominated)
        let entry_children = &tree[&entry];
        assert!(entry_children.contains(&els));
        assert!(entry_children.contains(&end));
        assert!(entry_children.contains(&then));
    }

    // Phi placement tests

    #[test]
    fn phi_vars_diamond_with_defs() {
        // x defined in both then and else → phi needed at end
        let mut func = diamond_cfg();
        let entry = func.entry;
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );
        func.blocks
            .get_mut(&then)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(10, 20),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            });
        func.blocks
            .get_mut(&els)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(30, 40),
                name: "x".into(),
                name_braced: false,
                value: "2".into(),
                value_span: None,
            });

        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let df = compute_dominance_frontier(&func, &idom);
        let phi = compute_phi_vars(
            &func,
            &df,
            &CommandRegistry::build_default(),
            &ArrayElems::default(),
        );

        assert!(phi[&end].contains("x"), "x should need a phi at 'end'");
        assert!(
            !phi[&entry].contains("x"),
            "x should not need a phi at entry"
        );
    }

    #[test]
    fn phi_vars_single_def_no_phi() {
        // x defined only in entry → no phi needed anywhere
        let mut func = diamond_cfg();
        let entry = func.entry;
        func.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(0, 10),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            });

        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let df = compute_dominance_frontier(&func, &idom);
        let phi = compute_phi_vars(
            &func,
            &df,
            &CommandRegistry::build_default(),
            &ArrayElems::default(),
        );

        for vars in phi.values() {
            assert!(!vars.contains("x"), "x should not need a phi anywhere");
        }
    }

    #[test]
    fn phi_vars_loop_def() {
        // i defined in entry and body → phi at header
        let mut func = loop_cfg();
        let entry = func.entry;
        let (header, body) = (id_of(&func, "header"), id_of(&func, "body"));
        func.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(0, 10),
                name: "i".into(),
                name_braced: false,
                value: "0".into(),
                value_span: None,
            });
        func.blocks
            .get_mut(&body)
            .unwrap()
            .statements
            .push(Statement::Incr {
                span: Span::new(30, 40),
                name: "i".into(),
                name_braced: false,
                amount: None,
                amount_braced: false,
                safe_on_uninit: false,
            });

        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let df = compute_dominance_frontier(&func, &idom);
        let phi = compute_phi_vars(
            &func,
            &df,
            &CommandRegistry::build_default(),
            &ArrayElems::default(),
        );

        assert!(
            phi[&header].contains("i"),
            "i should need a phi at 'header'"
        );
    }

    #[test]
    fn phi_vars_no_defs_no_phis() {
        let func = diamond_cfg();
        let dom = compute_dominators(&func);
        let idom = compute_idom(&func, &dom);
        let df = compute_dominance_frontier(&func, &idom);
        let phi = compute_phi_vars(
            &func,
            &df,
            &CommandRegistry::build_default(),
            &ArrayElems::default(),
        );

        for vars in phi.values() {
            assert!(vars.is_empty(), "no defs → no phis");
        }
    }

    // uses_of tests

    fn default_registry() -> CommandRegistry {
        CommandRegistry::build_default()
    }

    #[test]
    fn uses_of_assign_const() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let stmt = Statement::AssignConst {
            span: Span::new(0, 10),
            name: "x".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        };
        let uses = uses_of(&stmt, &mut scanner, &reg);
        assert!(uses.is_empty(), "constant assignment reads nothing");
    }

    #[test]
    fn uses_of_assign_value_with_var() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions {
            include_var_read_roles: true,
            recurse_cmd_substitutions: true,
            include_reads_before_write: false,
            element_qualified: false,
        });
        let stmt = Statement::AssignValue {
            span: Span::new(0, 15),
            name: "y".into(),
            name_braced: false,
            value: "$x".into(),
            value_needs_backsubst: false,
            tokens: None,
        };
        let uses = uses_of(&stmt, &mut scanner, &reg);
        assert!(uses.contains(&"x".to_string()), "should read $x");
        assert!(
            !uses.contains(&"y".to_string()),
            "should not read $y (it's defined)"
        );
    }

    #[test]
    fn uses_of_incr() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let stmt = Statement::Incr {
            span: Span::new(0, 10),
            name: "i".into(),
            name_braced: false,
            amount: None,
            amount_braced: false,
            safe_on_uninit: false,
        };
        let uses = uses_of(&stmt, &mut scanner, &reg);
        // incr reads and writes — reads_own_def
        assert!(uses.contains(&"i".to_string()), "incr reads the variable");
    }

    #[test]
    fn uses_of_return_with_value() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let stmt = Statement::Return {
            span: Span::new(0, 15),
            value: Some("$result".into()),
            value_word: None,
            expr: None,
            command_binding: None,
            braced: false,
        };
        let uses = uses_of(&stmt, &mut scanner, &reg);
        assert!(uses.contains(&"result".to_string()));
    }

    #[test]
    fn uses_of_expr_eval() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let stmt = Statement::ExprEval {
            span: Span::new(0, 20),
            command_binding: tcl_runtime_api::CommandBindingIdentity::new("expr", "expr"),
            expr: ExprNode::Binary {
                op: crate::expr_ast::BinOp::Add,
                left: Box::new(ExprNode::Var {
                    text: "$a".into(),
                    name: "a".into(),
                    start: 0,
                    end: 2,
                }),
                right: Box::new(ExprNode::Var {
                    text: "$b".into(),
                    name: "b".into(),
                    start: 5,
                    end: 7,
                }),
            },
            expr_base: None,
        };
        let uses = uses_of(&stmt, &mut scanner, &reg);
        assert!(uses.contains(&"a".to_string()));
        assert!(uses.contains(&"b".to_string()));
    }

    // UseClass classification

    /// A `Call` whose argument words are `args`, with per-word token kinds
    /// derived from the word text: `{…}` lexes to `Str` (brace-quoted, the one
    /// form Tcl leaves wholly unsubstituted), everything else to `Esc`.
    fn call_with_words(command: &str, args: &[&str]) -> Statement {
        let words: Vec<String> = std::iter::once(command.to_owned())
            .chain(args.iter().map(|a| (*a).to_owned()))
            .collect();
        let kinds: Vec<tcl_lexer::TokenType> = words
            .iter()
            .map(|w| {
                if w.starts_with('{') && w.ends_with('}') {
                    tcl_lexer::TokenType::Str
                } else {
                    tcl_lexer::TokenType::Esc
                }
            })
            .collect();
        let contents: Vec<String> = args
            .iter()
            .map(|a| {
                a.strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}'))
                    .unwrap_or(a)
                    .to_owned()
            })
            .collect();
        Statement::Call {
            span: Span::new(0, 1),
            command: command.to_owned(),
            canonical_command: None,
            args: contents,
            defs: Vec::new(),
            reads: Vec::new(),
            reads_own_defs: false,
            safe_on_uninit: false,
            tokens: Some(crate::ir::CommandTokens::from_lossy_parts(
                vec![Span::new(0, 1); words.len()],
                words.clone(),
                kinds,
                vec![true; words.len()],
                Vec::new(),
                None,
            )),
            foreach_groups: None,
        }
    }

    fn classify(stmt: &Statement, reg: &CommandRegistry, name: &str) -> Option<UseClass> {
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        uses_of_classified(stmt, &mut scanner, reg)
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, class)| class)
    }

    /// A braced word at a role the callee does **not** evaluate in this frame
    /// is a `Quoted` use: still recorded (liveness must assume it may be
    /// evaluated later) but not a read here.
    /// tclsh-proof: tclsh8.6.14 — `puts {$y}` prints `$y` with `y` undefined.
    #[test]
    fn uses_of_classified_braced_data_word_is_quoted() {
        let reg = default_registry();
        let stmt = call_with_words("puts", &["{$y}"]);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Quoted));
    }

    /// The same name in an unbraced word is a definite read.
    #[test]
    fn uses_of_classified_unbraced_word_is_substituted() {
        let reg = default_registry();
        let stmt = call_with_words("puts", &["$y"]);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Substituted));
    }

    /// A braced `Expr`-role word really does substitute — `expr` evaluates it
    /// against the caller's variables — so it stays `Substituted`.
    #[test]
    fn uses_of_classified_braced_expr_word_is_substituted() {
        let reg = default_registry();
        let stmt = call_with_words("expr", &["{$a + $b}"]);
        assert_eq!(classify(&stmt, &reg, "a"), Some(UseClass::Substituted));
        assert_eq!(classify(&stmt, &reg, "b"), Some(UseClass::Substituted));
    }

    /// A command the registry does not describe carries no role information,
    /// so its braced word is *unclassified*: it may be a script that runs in
    /// this frame. A name the word sets itself is that script's own local —
    /// the un-hooked definer shape — so it is `Quoted`.
    #[test]
    fn uses_of_classified_unknown_definer_body_local_is_quoted() {
        let reg = default_registry();
        let stmt = call_with_words(
            "mydefiner",
            &["::foo::bar", "{optlist}", "{set y 1; return $y}"],
        );
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Quoted));
    }

    /// TN control — a name the unclassified word does **not** set stays a
    /// read: a wrapper handing the word to an `uplevel`-ing worker really does
    /// evaluate it in this frame, and tclsh errors on the unset name.
    #[test]
    fn uses_of_classified_unknown_command_free_read_stays_substituted() {
        let reg = default_registry();
        let stmt = call_with_words("wrapper", &["myf", "{puts $myf}"]);
        assert_eq!(classify(&stmt, &reg, "myf"), Some(UseClass::Substituted));
    }

    /// A name reached both ways in one statement is a definite read.
    #[test]
    fn uses_of_classified_substituted_wins_over_quoted() {
        let reg = default_registry();
        let stmt = call_with_words("puts", &["{$y}", "$y"]);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Substituted));
    }

    /// A braced `return` value is literal.
    /// tclsh-proof: tclsh8.6.14 — `proc f {} { return {$y} }; puts [f]` prints
    /// `$y` with `y` undefined.
    #[test]
    fn uses_of_classified_braced_return_value_is_quoted() {
        let reg = default_registry();
        let stmt = Statement::Return {
            span: Span::new(0, 15),
            value: Some("$y".into()),
            value_word: None,
            expr: None,
            command_binding: None,
            braced: true,
        };
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Quoted));
    }

    /// Build a one-arm opaque `switch` around `body`, with `pattern` as the
    /// arm's pattern and the canonical braced arm block.
    fn opaque_switch(subject: &str, pattern: &str, body: crate::ir::Script) -> Statement {
        Statement::Switch {
            subject_braced: false,
            raw_arg_braced: Vec::new(),
            raw_arg_quoted: Vec::new(),
            command: "switch".into(),
            span: Span::new(0, 40),
            subject: subject.into(),
            subject_span: Span::new(0, 1),
            arms: vec![crate::ir::SwitchArm {
                pattern: pattern.into(),
                pattern_braced: true,
                pattern_span: Span::new(0, 1),
                body: Some(body),
                body_span: Some(Span::new(0, 1)),
                fallthrough: false,
            }],
            default_body: None,
            default_span: None,
            mode: crate::ir::SwitchMode::Glob,
            nocase: false,
            raw_args: Vec::new(),
            patterns_braced: true,
        }
    }

    /// An arm body is the one script that reaches SSA
    /// un-lowered, and its reads must arrive classified exactly as the same
    /// word would be outside the arm. A braced data word is `Quoted`.
    /// tclsh-proof: tclsh 9.0.4 — `proc f {z} { switch -glob $z { a* { puts
    /// {$b} } } }; f abc` prints `$b` with `b` undefined.
    #[test]
    fn uses_of_classified_opaque_switch_arm_braced_data_word_is_quoted() {
        let reg = default_registry();
        let mut body = crate::ir::Script::new();
        body.statements.push(call_with_words("puts", &["{$y}"]));
        let stmt = opaque_switch("$z", "a*", body);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Quoted));
        // The subject is a genuine read of this frame.
        assert_eq!(classify(&stmt, &reg, "z"), Some(UseClass::Substituted));
    }

    /// TP control — the substituting spelling of the same arm word stays a
    /// definite read, so the classification is threaded, not dropped.
    #[test]
    fn uses_of_classified_opaque_switch_arm_unbraced_word_is_substituted() {
        let reg = default_registry();
        let mut body = crate::ir::Script::new();
        body.statements.push(call_with_words("puts", &["$y"]));
        let stmt = opaque_switch("$z", "a*", body);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Substituted));
    }

    /// A `Statement::Foreach` inside an opaque arm is walked by
    /// `reads_in_stmt` rather than lowered, so `ForeachIterator::list_braced`
    /// is the extra fact that walk needs: a braced value word is
    /// literal list text, recorded `Quoted` so liveness still honours it.
    #[test]
    fn uses_of_classified_opaque_switch_arm_braced_foreach_list_is_quoted() {
        let reg = default_registry();
        let mut body = crate::ir::Script::new();
        body.statements.push(Statement::Foreach {
            span: Span::new(0, 20),
            iterators: vec![crate::ir::ForeachIterator {
                vars: vec!["n".into()],
                vars_word: None,
                list_arg: "a $y c".into(),
                list_braced: true,
            }],
            body: crate::ir::Script::new(),
            body_span: Span::new(0, 1),
            is_lmap: false,
            raw_args: Vec::new(),
            is_dict_iteration: false,
            is_array_iteration: false,
            is_file_iteration: false,
            raw_tokens: None,
        });
        let stmt = opaque_switch("$z", "a*", body);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Quoted));
    }

    /// TP control for the loop value word — the substituting spelling is a
    /// definite read even inside an opaque arm.
    #[test]
    fn uses_of_classified_opaque_switch_arm_substituted_foreach_list_is_substituted() {
        let reg = default_registry();
        let mut body = crate::ir::Script::new();
        body.statements.push(Statement::Foreach {
            span: Span::new(0, 20),
            iterators: vec![crate::ir::ForeachIterator {
                vars: vec!["n".into()],
                vars_word: None,
                list_arg: "a $y c".into(),
                list_braced: false,
            }],
            body: crate::ir::Script::new(),
            body_span: Span::new(0, 1),
            is_lmap: false,
            raw_args: Vec::new(),
            is_dict_iteration: false,
            is_array_iteration: false,
            is_file_iteration: false,
            raw_tokens: None,
        });
        let stmt = opaque_switch("$z", "a*", body);
        assert_eq!(classify(&stmt, &reg, "y"), Some(UseClass::Substituted));
    }

    /// A pattern from the canonical braced arm block is a
    /// literal list element; supplied as separate words it substitutes.
    #[test]
    fn uses_of_classified_switch_pattern_class_follows_patterns_braced() {
        let reg = default_registry();
        let braced = opaque_switch("$z", "$p*", crate::ir::Script::new());
        assert_eq!(classify(&braced, &reg, "p"), Some(UseClass::Quoted));
        let mut worded = opaque_switch("$z", "$p*", crate::ir::Script::new());
        if let Statement::Switch {
            patterns_braced, ..
        } = &mut worded
        {
            *patterns_braced = false;
        }
        assert_eq!(classify(&worded, &reg, "p"), Some(UseClass::Substituted));
    }

    // build_ssa tests

    #[test]
    fn build_ssa_linear() {
        let reg = default_registry();
        // entry: set x 1; set y $x; return
        let mut func = Function::new("::test", "entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().statements = vec![
            Statement::AssignConst {
                span: Span::new(0, 7),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            },
            Statement::AssignValue {
                span: Span::new(8, 16),
                name: "y".into(),
                name_braced: false,
                value: "$x".into(),
                value_needs_backsubst: false,
                tokens: None,
            },
        ];
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        assert_eq!(ssa.name, "::test");
        assert_eq!(ssa.entry, entry);

        let sx = ssa.var_symbol("x").expect("x interned");
        let sy = ssa.var_symbol("y").expect("y interned");
        let entry_blk = &ssa.blocks[&entry];
        // First statement (set x 1): defs x=1
        assert_eq!(entry_blk.statements[0].defs.get(&sx), Some(&1));
        // Second statement (set y $x): uses x=1, defs y=1
        assert_eq!(entry_blk.statements[1].uses.get(&sx), Some(&1));
        assert_eq!(entry_blk.statements[1].defs.get(&sy), Some(&1));
    }

    #[test]
    fn build_ssa_top_level_global_widget_option_defs_both_spellings() {
        let reg = default_registry();
        let mut func = Function::new_top_level("entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().statements.push(call(
            Span::new(0, 34),
            "entry",
            &[".e", "-textvariable", "value"],
            &["::value"],
        ));
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        let absolute = ssa.var_symbol("::value").expect("global spelling interned");
        let bare = ssa.var_symbol("value").expect("top-level alias interned");
        let statement = &ssa.blocks[&entry].statements[0];
        assert_eq!(statement.defs.get(&absolute), Some(&1));
        assert_eq!(statement.defs.get(&bare), Some(&1));

        // A procedure named `::top` is a procedure frame: the global is not
        // its local `value` (#2417).
        func.name = "::top".to_owned();
        func.top_level = false;
        let ssa = build_ssa(&func, &reg);
        let statement = &ssa.blocks[&entry].statements[0];
        assert!(ssa.var_symbol("::value").is_some());
        assert!(
            ssa.var_symbol("value")
                .is_none_or(|bare| !statement.defs.contains_key(&bare)),
            "a procedure frame has no top-level alias"
        );
    }

    #[test]
    fn build_ssa_top_level_instance_option_defs_both_spellings() {
        let reg = default_registry();
        let mut func = Function::new_top_level("entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().statements = vec![
            call(Span::new(0, 8), "entry", &[".e"], &[]),
            call(
                Span::new(9, 48),
                ".e",
                &["configure", "-textvariable", "value"],
                &[],
            ),
        ];
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        let absolute = ssa.var_symbol("::value").expect("global spelling interned");
        let bare = ssa.var_symbol("value").expect("top-level alias interned");
        let configure = &ssa.blocks[&entry].statements[1];
        assert_eq!(configure.defs.get(&absolute), Some(&1));
        assert_eq!(configure.defs.get(&bare), Some(&1));
    }

    #[test]
    fn build_ssa_top_level_ordinary_global_set_has_no_bare_alias() {
        let reg = default_registry();
        let mut func = Function::new("::top", "entry");
        let entry = func.entry;
        func.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(0, 13),
                name: "::value".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            });
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        let absolute = ssa.var_symbol("::value").expect("global spelling interned");
        assert_eq!(
            ssa.blocks[&entry].statements[0].defs.get(&absolute),
            Some(&1)
        );
        assert_eq!(ssa.var_symbol("value"), None);
    }

    #[test]
    fn build_ssa_top_level_namespaced_global_option_has_no_bare_alias() {
        let reg = default_registry();
        let mut func = Function::new("::top", "entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().statements.push(call(
            Span::new(0, 40),
            "entry",
            &[".e", "-textvariable", "::ns::value"],
            &["::ns::value"],
        ));
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        let absolute = ssa
            .var_symbol("::ns::value")
            .expect("qualified global spelling interned");
        assert_eq!(
            ssa.blocks[&entry].statements[0].defs.get(&absolute),
            Some(&1)
        );
        assert_eq!(ssa.var_symbol("ns::value"), None);
        assert_eq!(ssa.var_symbol("value"), None);
    }

    #[test]
    fn build_ssa_global_option_without_absolute_def_has_no_bare_alias() {
        let reg = default_registry();
        let mut func = Function::new("::top", "entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().statements.push(call(
            Span::new(0, 34),
            "entry",
            &[".e", "-textvariable", "value"],
            &[],
        ));
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        assert_eq!(ssa.var_symbol("::value"), None);
        assert_eq!(ssa.var_symbol("value"), None);
    }

    #[test]
    fn build_ssa_procedure_global_widget_option_keeps_scope_distinct() {
        let reg = default_registry();
        let mut func = Function::new("::make_entry", "entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().statements = vec![
            call(
                Span::new(0, 34),
                "entry",
                &[".e", "-textvariable", "value"],
                &["::value"],
            ),
            call(
                Span::new(35, 74),
                ".e",
                &["configure", "-textvariable", "value"],
                &[],
            ),
        ];
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        let absolute = ssa.var_symbol("::value").expect("global spelling interned");
        assert_eq!(
            ssa.blocks[&entry].statements[0].defs.get(&absolute),
            Some(&1)
        );
        assert_eq!(
            ssa.blocks[&entry].statements[1].defs.get(&absolute),
            Some(&2)
        );
        assert_eq!(ssa.var_symbol("value"), None);
    }

    #[test]
    fn build_ssa_diamond_phi() {
        let reg = default_registry();
        // entry → branch on $x → then: set x 1 → end
        //                       → else: set x 2 → end
        let mut func = diamond_cfg();
        let entry = func.entry;
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );

        // Define x in entry first so it's used in the condition.
        func.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(0, 7),
                name: "x".into(),
                name_braced: false,
                value: "0".into(),
                value_span: None,
            });

        func.blocks
            .get_mut(&then)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(10, 18),
                name: "x".into(),
                name_braced: false,
                value: "1".into(),
                value_span: None,
            });
        func.blocks
            .get_mut(&els)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(20, 28),
                name: "x".into(),
                name_braced: false,
                value: "2".into(),
                value_span: None,
            });
        // Read `x` after the join so it is upward-exposed at `end` — under
        // semi-pruned SSA a phi is placed only for a name with a downstream
        // reader (a dead phi for an unread merge is correctly dropped).
        func.blocks
            .get_mut(&end)
            .unwrap()
            .statements
            .push(Statement::Call {
                span: Span::new(30, 38),
                command: "puts".into(),
                canonical_command: None,
                args: vec!["$x".into()],
                defs: vec![],
                reads: vec![],
                reads_own_defs: false,
                safe_on_uninit: false,
                tokens: None,
                foreach_groups: None,
            });

        let ssa = build_ssa(&func, &reg);

        // x is defined in both then and else and read at end, so the end block
        // should have a phi for x.
        let sx = ssa.var_symbol("x").expect("x interned");
        let end_block = &ssa.blocks[&end];
        assert!(
            end_block.phis.iter().any(|phi| phi.name == sx),
            "end block should have a phi for x"
        );

        // The phi should have incoming edges from then and else.
        if let Some(phi) = end_block.phis.iter().find(|p| p.name == sx) {
            assert!(
                phi.incoming.contains_key(&then),
                "phi should have incoming from then"
            );
            assert!(
                phi.incoming.contains_key(&els),
                "phi should have incoming from else"
            );
        }
    }

    #[test]
    fn exact_jim_config_places_and_versions_phi_for_expr_sugar_return() {
        let reg = default_registry();
        let mut func = diamond_cfg();
        let (then, els, end) = (
            id_of(&func, "then"),
            id_of(&func, "else"),
            id_of(&func, "end"),
        );
        for (block, value) in [(then, "1"), (els, "2")] {
            let statements = &mut func.blocks.get_mut(&block).unwrap().statements;
            for name in ["a", "b"] {
                statements.push(Statement::AssignConst {
                    span: Span::new(10, 20),
                    name: name.into(),
                    name_braced: false,
                    value: value.into(),
                    value_span: None,
                });
            }
        }
        func.blocks.get_mut(&end).unwrap().terminator = Some(Terminator::Return {
            value: Some("$($a eq {$b})".into()),
            value_word: None,
            span: None,
            expr: None,
            braced: false,
        });

        // Jim is an environment grammar without a catalogue profile. Its
        // `$()` expression sugar must therefore come from the exact config,
        // not the default registry's profile. Deliberately include file/offset
        // state: SSA re-scans detached words in local nested coordinates.
        let jim = tcl_lexer::LexerConfig {
            base_offset: 91,
            base_line: 7,
            base_col: 13,
            leading_bom: tcl_lexer::LeadingBom::Skip,
            ..tcl_lexer::LexerConfig::for_dialect("jim")
        };
        let ssa = build_ssa_with_config(&func, &reg, jim);
        let a = ssa.var_symbol("a").expect("Jim return read interns a");
        let phi = ssa.blocks[&end]
            .phis
            .iter()
            .find(|phi| phi.name == a)
            .expect("Jim-only return read keeps the merge phi live");
        assert!(phi.incoming.contains_key(&then));
        assert!(phi.incoming.contains_key(&els));

        let def_use = crate::def_use::build_def_use_chains(&ssa, Some((&func, &reg)), jim);
        let chain = def_use
            .chain_for("a", phi.version)
            .expect("the phi definition has a chain");
        assert!(
            chain
                .uses
                .iter()
                .any(|use_site| use_site.kind == crate::def_use::UseKind::Terminator),
            "the Jim return must read the merged SSA version: {chain:?}"
        );

        assert!(
            ssa.var_symbol("b").is_none_or(|symbol| {
                !ssa.blocks[&end].phis.iter().any(|phi| phi.name == symbol)
            })
        );
        // Tcl 8.6 substitutes both names in the empty-named array's index.
        let tcl = build_ssa_with_config(&func, &reg, tcl_lexer::LexerConfig::for_dialect("tcl8.6"));
        assert!(
            ["a", "b"].into_iter().all(|name| {
                tcl.var_symbol(name).is_some_and(|symbol| {
                    tcl.blocks[&end].phis.iter().any(|phi| phi.name == symbol)
                })
            }),
            "Tcl array index substitution reads both versions"
        );
    }

    #[test]
    fn build_ssa_loop() {
        let reg = default_registry();
        // entry: set i 0 → header: branch $i<10 → body: incr i → header
        //                                        → end: return
        let mut func = loop_cfg();
        let entry = func.entry;
        let (header, body) = (id_of(&func, "header"), id_of(&func, "body"));

        func.blocks
            .get_mut(&entry)
            .unwrap()
            .statements
            .push(Statement::AssignConst {
                span: Span::new(0, 8),
                name: "i".into(),
                name_braced: false,
                value: "0".into(),
                value_span: None,
            });
        func.blocks
            .get_mut(&body)
            .unwrap()
            .statements
            .push(Statement::Incr {
                span: Span::new(20, 28),
                name: "i".into(),
                name_braced: false,
                amount: None,
                amount_braced: false,
                safe_on_uninit: false,
            });

        let ssa = build_ssa(&func, &reg);

        // header should have a phi for i (from entry and body).
        let si = ssa.var_symbol("i").expect("i interned");
        let header_blk = &ssa.blocks[&header];
        assert!(
            header_blk.phis.iter().any(|p| p.name == si),
            "header should have a phi for i"
        );
    }

    #[test]
    fn aliased_set_preserves_aliased_nested_expr_read_in_call_ir_for_ssa() {
        let reg = default_registry();
        let module = crate::lowering::lower_to_ir(
            "interp alias {} myset {} set\ninterp alias {} e {} expr\nmyset y [e {$x+1}]\n",
            &reg,
        );
        let call = module
            .top_level
            .statements
            .last()
            .expect("aliased set call");
        let Statement::Call {
            canonical_command,
            defs,
            reads,
            ..
        } = call
        else {
            panic!("expected generic aliased set Call, got {call:?}");
        };
        assert_eq!(canonical_command.as_deref(), Some("set"));
        assert_eq!(defs, &["y"]);
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        assert!(
            reads.contains(&"x".to_owned()),
            "lowering must retain the nested aliased expr read in Call IR: {reads:?}"
        );
        assert!(
            uses_of(call, &mut scanner, &reg).contains(&"x".to_owned()),
            "SSA must consume the generic Call read fact"
        );
    }

    #[test]
    fn set_value_reads_preserves_scanner_element_qualification() {
        let reg = default_registry();
        let mut scanner = VarReferenceScanner::new(VarScanOptions {
            element_qualified: true,
            ..VarScanOptions::default()
        });
        assert!(
            set_value_reads("[::expr {$array(key) + 1}]", &mut scanner, &reg)
                .contains("array(key)")
        );
    }

    #[test]
    fn build_ssa_empty_function() {
        let reg = default_registry();
        let mut func = Function::new("::empty", "entry");
        let entry = func.entry;
        func.blocks.get_mut(&entry).unwrap().terminator = Some(make_return());

        let ssa = build_ssa(&func, &reg);
        assert_eq!(ssa.blocks.len(), 1);
        assert!(ssa.blocks[&entry].phis.is_empty());
        assert!(ssa.blocks[&entry].statements.is_empty());
    }

    #[test]
    fn complexity_guard_skips_oversized_ssa() {
        let reg = default_registry();
        // A small function is below the ceiling and analysed normally.
        let small = Function::new("::small", "entry");
        assert!(!is_complexity_guarded(&small));

        // A function above the block ceiling is guarded: `build_ssa` returns a
        // trivial SSA without running the O(blocks·vars) dominator + phi walk
        // that would cost seconds on a pathological generated body.
        let mut big = Function::new("::big", "b0");
        let b0 = big.entry;
        for i in 0..=COMPLEXITY_GUARD_BLOCKS {
            let id = big.intern_block(format!("b{i}"));
            big.blocks.insert(id, Block::new(format!("b{i}")));
        }
        assert!(big.blocks.len() > COMPLEXITY_GUARD_BLOCKS);
        assert!(is_complexity_guarded(&big));

        let ssa = build_ssa(&big, &reg);
        assert!(ssa.blocks.is_empty(), "guarded SSA must be trivial");
        assert_eq!(ssa.name, "::big");
        assert_eq!(ssa.entry, b0);
    }

    /// `collapsed_extra_defs` recurses once per nested
    /// `If`/`While`/`For`/`Foreach`/`Catch`/`Try`/`Switch` body, with no
    /// depth cap of its own. Transitively
    /// bounded to `MAX_LOWER_NEST_DEPTH` (256) by the lowering pass,
    /// so this is defence-in-depth / consistency with every other
    /// full-tree walker in this crate, not a currently-reproducible crash.
    /// 2000 levels is comfortably past this new cap; the assertion is that
    /// the call returns at all, not what it returns.
    #[test]
    fn deeply_nested_if_survives_collapsed_extra_defs() {
        use crate::ir::{IfClause, Script};

        const DEPTH: usize = 2000;
        let leaf = Statement::AssignConst {
            span: Span::new(0, 0),
            name: "leaf".into(),
            name_braced: false,
            value: "1".into(),
            value_span: None,
        };
        let mut script = Script::from_statements(vec![leaf]);
        for _ in 0..DEPTH {
            script = Script::from_statements(vec![Statement::If {
                span: Span::new(0, 0),
                clauses: vec![IfClause {
                    condition: ExprNode::Raw { text: "1".into() },
                    condition_span: Span::new(0, 0),
                    body: script,
                    body_span: Span::new(0, 0),
                    condition_base: None,
                }],
                else_body: None,
                else_span: None,
            }]);
        }

        let reg = CommandRegistry::build_default();
        let extra = collapsed_extra_defs(&script, &reg, 0);
        // Nothing but the leaf `AssignConst` here is a def source visible to
        // this helper (it only recovers `for`/condition-command-sub defs) —
        // the assertion is that this returns at all without overflowing the
        // stack, not what it returns.
        let _ = extra;
    }

    /// The classified uses of every `Call` in a one-statement proc, lowered
    /// from source so the statement carries the real word snapshot.
    fn classified_call_uses(body: &str) -> Vec<(String, UseClass)> {
        let reg = CommandRegistry::build_default();
        let src = format!("proc f {{tainted}} {{\n {body}\n}}");
        let cu = crate::compilation_unit::CompilationUnit::build_for(&src, &reg, false);
        let fu = cu.function("::f").expect("proc lowered");
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let mut out = Vec::new();
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                if matches!(stmt, Statement::Call { .. }) {
                    out.extend(uses_of_classified(stmt, &mut scanner, &reg));
                }
            }
        }
        out
    }

    /// A braced word of a *nested* command is read exactly as the same word of
    /// a direct call is, when the registry says the callee evaluates it in
    /// this frame. Only a pair of braces separated `[expr $tainted]` (whose
    /// read the enclosing word's own scan already saw) from
    /// `[expr {$tainted}]`, which would otherwise be invisible to every
    /// consumer of the use map.
    #[test]
    fn braced_word_of_a_nested_substitution_is_read_in_an_evaluated_role() {
        let uses = classified_call_uses("puts [expr {$tainted}]");
        assert!(
            uses.contains(&("tainted".to_owned(), UseClass::Substituted)),
            "an `Expr` role's braced word substitutes in this frame: {uses:?}"
        );
    }

    /// …and a braced word in a role the callee does *not* evaluate stays the
    /// literal it is. `list` builds a value; `{$tainted}` is one of its
    /// elements, not a script.
    #[test]
    fn braced_word_of_a_nested_substitution_stays_literal_in_a_data_role() {
        let uses = classified_call_uses("puts [list {$tainted}]");
        assert!(
            !uses.contains(&("tainted".to_owned(), UseClass::Substituted)),
            "`list` does not evaluate its arguments in the calling frame: {uses:?}"
        );
    }

    /// A nested command's **body** is not substituted by the frame, although a
    /// body written on a *statement* is. The difference is the lowering: a
    /// statement's body becomes its own CFG block, so `lmap`'s loop variable
    /// is defined where the body's reads are seen, while a nested
    /// substitution gets no block at all. The loop may store its variable or,
    /// over an empty list, leave it, so the effect call reads it by name
    /// beside that write.
    #[test]
    fn body_word_of_a_nested_substitution_is_not_a_frame_read() {
        let uses = classified_call_uses("puts [join [lmap x $tainted {string toupper $x}] ,]");
        let x: Vec<_> = uses.iter().filter(|(name, _)| name == "x").collect();
        assert_eq!(x, [&("x".to_owned(), UseClass::Name)], "{uses:?}");
    }

    /// A script a substitution runs in this frame — `catch`'s — shares the
    /// frame's names, so `inner` is the frame's: its write is the effect
    /// call's. The walk cannot order the script's read of it after the
    /// script's own write, so the effect call reads it by name beside that
    /// write, and nothing the host substitutes names it.
    #[test]
    fn a_protected_scripts_local_is_read_by_name_beside_its_write() {
        let uses = classified_call_uses("puts [catch {set inner 1; expr {$inner + 1}}]");
        let inner: Vec<_> = uses.iter().filter(|(name, _)| name == "inner").collect();
        assert_eq!(inner, [&("inner".to_owned(), UseClass::Name)], "{uses:?}");
    }

    /// The classified uses of every `AssignValue` in a one-statement proc —
    /// the assignment twin of [`classified_call_uses`].
    fn classified_assign_uses(body: &str) -> Vec<(String, UseClass)> {
        let reg = CommandRegistry::build_default();
        let src = format!("proc f {{tainted}} {{\n {body}\n}}");
        let cu = crate::compilation_unit::CompilationUnit::build_for(&src, &reg, false);
        let fu = cu.function("::f").expect("proc lowered");
        let mut scanner = VarReferenceScanner::new(VarScanOptions::default());
        let mut out = Vec::new();
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                if matches!(stmt, Statement::AssignValue { .. }) {
                    out.extend(uses_of_classified(stmt, &mut scanner, &reg));
                }
            }
        }
        out
    }

    /// An assignment's value word substitutes by exactly the rules a call's
    /// word does, so the braced body of a nested `[expr …]`
    /// is a read there too. Without it the expression's operands are absent
    /// from `uses` and every consumer of that map — the expr shimmer detector
    /// included — is blind to `set r [list [expr {$tainted + 1}]]`.
    #[test]
    fn braced_word_of_a_nested_substitution_is_read_in_an_assignment_value() {
        let uses = classified_assign_uses("set r [list [expr {$tainted + 1}]]");
        assert!(
            uses.contains(&("tainted".to_owned(), UseClass::Substituted)),
            "an `Expr` role's braced word substitutes in this frame: {uses:?}"
        );
    }

    /// …and the body exclusion holds on the assignment path too — this is the
    /// spelling the repository's own corpus actually contains.
    #[test]
    fn body_word_of_a_nested_substitution_in_an_assignment_is_not_a_frame_read() {
        let uses = classified_assign_uses("set r [join [lmap x $tainted {string toupper $x}] ,]");
        assert!(
            !uses.iter().any(|(name, _)| name == "x"),
            "`lmap` binds its own loop variable; the frame never reads it: {uses:?}"
        );
    }

    /// The SSA of `source`'s function `name`, built as a unit builds it.
    fn ssa_of_function(source: &str, name: &str) -> SsaFunction {
        let reg = CommandRegistry::build_default();
        let cu = crate::compilation_unit::CompilationUnit::build_for(source, &reg, false);
        cu.unit_labelled(name)
            .expect("function analysed")
            .ssa
            .clone()
    }

    /// The SSA statements of `ssa` whose statement satisfies `wanted`.
    fn statements_where(
        ssa: &SsaFunction,
        wanted: impl Fn(&Statement) -> bool,
    ) -> Vec<&SsaStatement> {
        ssa.blocks
            .values()
            .flat_map(|block| &block.statements)
            .filter(|statement| wanted(&statement.statement))
            .collect()
    }

    /// Whether a call the module cannot see observes the store `set name value`.
    fn store_is_observed(ssa: &SsaFunction, name: &str, value: &str) -> bool {
        let stores = statements_where(
            ssa,
            |stmt| matches!(stmt, Statement::AssignConst { value: stored, .. } if stored == value),
        );
        let [store] = stores.as_slice() else {
            panic!("one store of {value}: {stores:?}");
        };
        let name = ssa.var_symbol(name).expect("the name");
        ssa.is_observed_by_unseen_call(name, store.defs[&name])
    }

    /// The definition point the CFG builder puts ahead of a statement for
    /// what the statement's `[…]` substitutions write.
    fn is_effect_call(stmt: &Statement) -> bool {
        stmt.word_effects_host().is_some()
    }

    /// A statement's word effects are paired with the statement whose words
    /// they are by construction: the statement right after the definition
    /// point, whatever its span, and no other statement has a host. A control
    /// statement's words have no statement of their own, so their definition
    /// point has none.
    #[test]
    fn word_effects_stand_ahead_of_the_statement_whose_words_they_are() {
        let effect_block = |source: &str, name: &str| {
            let ssa = ssa_of_function(source, name);
            let block = ssa
                .blocks
                .values()
                .find(|block| {
                    block
                        .statements
                        .iter()
                        .any(|info| is_effect_call(&info.statement))
                })
                .expect("a block with an effect call");
            let call = block
                .statements
                .iter()
                .position(|info| is_effect_call(&info.statement))
                .expect("the effect call");
            (block.statements.clone(), call)
        };
        for (source, name) in [
            (
                "proc p {} {set x 1; set r [expr {$x + [incr x]}]; return $x}\n",
                "::p",
            ),
            ("set x 1\nset r [expr {[incr x] + [foo]}]\n", "::top"),
            ("set x 1\nexpr {$x + [incr x]}\n", "::top"),
        ] {
            let (statements, call) = effect_block(source, name);
            let host = word_effects_host(&statements, call).expect("the call has a host");
            assert_eq!(host, call + 1, "{source}");
            assert!(
                !is_synthetic_statement(&statements[host].statement),
                "{source}"
            );
            assert_eq!(
                statements[host].statement.span(),
                statements[call].statement.span(),
                "{source}"
            );
            for other in (0..statements.len()).filter(|&index| index != call) {
                assert_eq!(word_effects_host(&statements, other), None, "{source}");
            }
        }
        let (mut statements, call) = effect_block(
            "proc p {} {set x 1; set r [expr {$x + [incr x]}]; return $x}\n",
            "::p",
        );
        let host = word_effects_host(&statements, call).expect("the call has a host");
        let Statement::AssignExpr { span, .. } = &mut statements[host].statement else {
            panic!("an assignment of an expression hosts the call");
        };
        *span = tcl_lexer::Span::new(span.start() + 1, span.end());
        assert_eq!(word_effects_host(&statements, call), Some(host));
        let (statements, call) = effect_block(
            "proc p {} {set x 1; return [expr {$x + [incr x]}]}\n",
            "::p",
        );
        assert_eq!(word_effects_host(&statements, call), None);
    }

    /// The words of a statement whose `[…]` substitutions write a place read it
    /// before, between and after the write. The effect call ahead of the
    /// statement reads the version before the write, by name, so the store
    /// feeding the word that runs first stays live, and the statement's own use
    /// names the version after the write by name as well: no word of it is an
    /// operand something may forward.
    #[test]
    fn an_effect_call_reads_the_version_before_the_write_its_statement_reads() {
        for (body, reads_it) in [
            ("set r [expr {$x + [set x 10] + $x}]", true),
            ("expr {$x + [set x 10] + $x}", true),
            ("set r \"$x [set x 10] $x\"", true),
            ("incr r [expr {$x + [set x 10]}]", false),
            ("set r [expr {[string length $x] + [set x 10]}]", false),
            ("set r [expr {[expr {$x + 1}] + [set x 10]}]", false),
        ] {
            let source = format!("proc p {{}} {{\n set x 1\n set r 5\n {body}\n puts $x\n}}\n");
            let ssa = ssa_of_function(&source, "::p");
            let x = ssa.var_symbol("x").expect("x");
            let call = statements_where(&ssa, is_effect_call)[0];
            assert_eq!(call.defs[&x], 2, "{body}");
            assert_eq!(call.uses.get(&x), Some(&1), "{body}");
            assert!(call.name_only_uses.contains(&x), "{body}");
            if reads_it {
                let host = statements_where(&ssa, |stmt| {
                    matches!(
                        stmt,
                        Statement::AssignExpr { .. }
                            | Statement::ExprEval { .. }
                            | Statement::AssignValue { .. }
                    ) && stmt.span() == call.statement.span()
                })[0];
                assert_eq!(host.uses.get(&x), Some(&2), "{body}");
                assert!(host.name_only_uses.contains(&x), "{body}");
            }
        }
    }

    /// A place no word of the statement reads is not read by the call that
    /// carries its write, so the store the write overwrites stays dead: the
    /// call's read is for the words, not for every place it defines.
    #[test]
    fn an_effect_call_leaves_a_place_its_statement_never_reads_alone() {
        for body in [
            "set r [expr {[set x 10] + 1}]",
            "set r \"[set x 10]\"",
            "set r [expr {[gets $fd x] + 1}]",
        ] {
            let source = format!("proc p {{fd}} {{\n set x 1\n {body}\n puts $x\n}}\n");
            let ssa = ssa_of_function(&source, "::p");
            let x = ssa.var_symbol("x").expect("x");
            let call = statements_where(&ssa, is_effect_call)[0];
            assert_eq!(call.defs[&x], 2, "{body}");
            assert_eq!(call.uses.get(&x), None, "{body}");
        }
    }

    /// A call that embeds the write holds it among its own definitions, and its
    /// words read the place before, between and after it. It reads the version
    /// before the write by name, and none of its words is an operand to forward;
    /// a place the call names itself, in the position its command reads or
    /// writes, stays what it was.
    #[test]
    fn a_call_reads_a_place_its_embedded_command_writes_by_name() {
        for (command, body) in [
            ("puts", "puts [expr {$x + [set x 10] + $x}]"),
            ("puts", "puts \"$x [incr x] $x\""),
            ("foo", "foo $x [incr x] $x"),
            ("lappend", "lappend l [incr x] $x"),
        ] {
            let source = format!("proc p {{}} {{\n set x 1\n set l {{}}\n {body}\n puts $x\n}}\n");
            let ssa = ssa_of_function(&source, "::p");
            let x = ssa.var_symbol("x").expect("x");
            let host = statements_where(
                &ssa,
                |stmt| matches!(stmt, Statement::Call { command: name, .. } if name == command),
            )[0];
            assert_eq!(host.uses.get(&x), Some(&1), "{body}");
            assert_eq!(host.defs[&x], 2, "{body}");
            assert!(host.name_only_uses.contains(&x), "{body}");
        }
        let ssa = ssa_of_function(
            "proc p {} {\n set l {}\n lappend l $l\n puts $l\n}\n",
            "::p",
        );
        let l = ssa.var_symbol("l").expect("l");
        let host = statements_where(
            &ssa,
            |stmt| matches!(stmt, Statement::Call { command, .. } if command == "lappend"),
        )[0];
        assert!(
            !host.name_only_uses.contains(&l),
            "the command's own target is read before it writes it: its word is an operand"
        );
    }

    /// A `switch` the flow graph keeps as one statement defines, as may-defs,
    /// every name its arms write or bind — the default arm's, a fall-through
    /// arm's, a nested command's, an `incr`'s, a `lappend`'s and a `global`
    /// binding's — and uses the prior version of each, quoted, so liveness
    /// keeps the store that feeds it and no read-before-set is invented.
    #[test]
    fn an_opaque_switch_defines_every_name_its_arms_write() {
        let ssa = ssa_of_function(
            "proc p {s} {\n set x 1\n set n 0\n\
             switch -glob -- $s {\n  a* - b* { set x 2 }\n  c* { if {[gets stdin line]} { incr n } }\n  default { lappend l 1; global g }\n }\n puts $x\n}\n",
            "::p",
        );
        let statement = ssa
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .find(|statement| matches!(statement.statement, Statement::Switch { .. }))
            .expect("the switch stays one statement");
        let mut written: Vec<&str> = statement
            .may_defs
            .iter()
            .map(|&symbol| ssa.var_name(symbol))
            .collect();
        written.sort_unstable();
        assert_eq!(written, ["g", "l", "line", "n", "x"]);
        for &symbol in &statement.may_defs {
            assert!(statement.defs.contains_key(&symbol));
            assert!(statement.quoted_uses.contains(&symbol));
        }
        // The read after the switch reads the version the switch defines.
        let x = ssa.var_symbol("x").expect("x");
        assert_eq!(statement.defs[&x], 2);
        assert_eq!(statement.uses[&x], 1);
    }

    /// Every pass over an opaque `switch` lowers its arms, and so asks again
    /// about any `switch` nested in them. A chain of nested switches must cost
    /// one analysis each, not one per pass per level.
    #[test]
    fn nested_opaque_switches_are_analysed_once_each() {
        let depth = 24;
        let mut body = "set r $x".to_owned();
        for _ in 0..depth {
            body = format!("switch -glob -- $s {{a* {{{body}}} default {{set r 0}}}}");
        }
        let started = std::time::Instant::now();
        let ssa = ssa_of_function(&format!("proc p {{s x}} {{{body}; puts $r}}\n"), "::p");
        assert!(
            ssa.blocks
                .values()
                .flat_map(|block| &block.statements)
                .any(|statement| matches!(statement.statement, Statement::Switch { .. }))
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "{depth} nested switches took {:?}",
            started.elapsed()
        );
    }

    /// The version each name holds where a call to a command the module cannot
    /// see sits is recorded, in a procedure as at the top level; a version a
    /// later definition makes is not.
    #[test]
    fn an_unseen_call_records_the_versions_live_where_it_sits() {
        let ssa = ssa_of_function("set x 1\nset y 2\nfoo\nset x 3\nputs $x$y\n", "::top");
        let x = ssa.var_symbol("x").expect("x");
        let y = ssa.var_symbol("y").expect("y");
        assert!(ssa.is_observed_by_unseen_call(x, 1));
        assert!(ssa.is_observed_by_unseen_call(y, 1));
        assert!(!ssa.is_observed_by_unseen_call(x, 2));
        assert!(ssa.name_is_observed_by_unseen_call("x", 1));
        assert!(!ssa.name_is_observed_by_unseen_call("nothing", 1));
        let ssa = ssa_of_function("proc p {} {\n set x 1\n foo\n puts $x\n}\n", "::p");
        assert!(ssa.name_is_observed_by_unseen_call("x", 1));
        // A call the module resolves records nothing.
        for (source, name) in [
            ("proc foo {} { puts hi }\nset x 1\nfoo\nputs $x\n", "::top"),
            ("set x 1\nputs $x\n", "::top"),
        ] {
            let ssa = ssa_of_function(source, name);
            assert!(!ssa.name_is_observed_by_unseen_call("x", 1), "{source}");
        }
        // A command a substitution runs, a condition's and an arm's count too.
        for source in [
            "set x 1\nputs [foo]\n",
            "set x 1\nwhile {[foo]} { puts hi }\n",
            "set x 1\nswitch -glob -- $s { q* { foo } }\n",
        ] {
            let ssa = ssa_of_function(source, "::top");
            assert!(ssa.name_is_observed_by_unseen_call("x", 1), "{source}");
        }
    }

    /// Leaving a branch brings the version from before it back, and a call in
    /// the other branch may read that one.
    #[test]
    fn an_unseen_call_records_a_version_the_other_branch_hid() {
        for (first, second) in [("set x 2\n foo", "foo"), ("foo", "set x 2\n foo")] {
            let source = format!(
                "proc p {{c}} {{\n set x 1\n if {{$c}} {{\n {first}\n }} else {{\n {second}\n }}\n}}\n"
            );
            let ssa = ssa_of_function(&source, "::p");
            for value in ["1", "2"] {
                assert!(store_is_observed(&ssa, "x", value), "{value}: {source}");
            }
        }
    }

    /// A store in a branch is observed through the merge the call sees, also
    /// where nothing reads the name afterwards (#3517).
    #[test]
    fn an_unseen_call_observes_the_stores_of_every_branch_3517() {
        for branches in [
            "if {$c} {set k 1} else {set k 2}",
            "set k 1; if {$c} {set k 2}",
            "set k 1; while {$c} {set k 2; incr c -1}",
        ] {
            let ssa = ssa_of_function(
                &format!("proc p {{c}} {{{branches}; foo; return x}}"),
                "::p",
            );
            for version in [1, 2] {
                let k = ssa.var_symbol("k").expect("k");
                assert!(
                    ssa.is_observed_by_unseen_call(k, version),
                    "{branches}: {version}"
                );
            }
        }
    }

    /// Stores on both sides of a call that follows other calls: each call
    /// records only what moved since the last one (#2975), and still sees
    /// through the merges (#3517).
    #[test]
    fn later_unseen_calls_observe_the_stores_of_every_branch() {
        for (body, observed, unseen) in [
            (
                "set k 1; foo; if {$c} {set k 2} else {set k 3}; foo",
                "123",
                "",
            ),
            ("set k 1; foo k; if {$c} {set k 2}; foo k; foo", "12", ""),
            (
                "if {$c} {set k 1} else {set k 2}; foo k; foo; foo k",
                "12",
                "",
            ),
            ("set k 1; set k 2; foo k; if {$c} {set k 3}; foo", "23", "1"),
            (
                "foo; if {$c} {set k 1; set k 2}; foo; set k 3; set k 4",
                "2",
                "134",
            ),
        ] {
            let ssa = ssa_of_function(&format!("proc p {{c}} {{{body}; return x}}"), "::p");
            for (values, expected) in [(observed, true), (unseen, false)] {
                for value in values.chars().map(String::from) {
                    let found = store_is_observed(&ssa, "k", &value);
                    assert_eq!(found, expected, "{body}: {value}");
                }
            }
        }
    }

    /// A sourced file runs in the frame of the call, so it may write or read
    /// any name there: a top-level name, and a procedure's local too.
    #[test]
    fn a_sourced_file_records_the_versions_live_where_it_sits_in_a_procedure_too() {
        for (source, name) in [
            ("set x 1\nsource other.tcl\nputs $x\n", "::top"),
            ("set x 1\nputs [source other.tcl]\n", "::top"),
            (
                "proc p {} {\n set x 1\n source other.tcl\n puts $x\n}\n",
                "::p",
            ),
            (
                "proc p {s} {\n set x 1\n switch -glob -- $s { q* { source other.tcl } }\n puts $x\n}\n",
                "::p",
            ),
        ] {
            let ssa = ssa_of_function(source, name);
            assert!(ssa.name_is_observed_by_unseen_call("x", 1), "{source}");
        }
    }

    /// The statements of `function` in `source`, in block order.
    fn ssa_statements(ssa: &SsaFunction) -> Vec<&SsaStatement> {
        ssa.blocks
            .values()
            .flat_map(|block| &block.statements)
            .collect()
    }

    /// A callee an arm of an opaque `switch` calls writes the caller's name
    /// through `upvar`, as it would at a call the graph lowers: the statement
    /// that follows the `switch` defines the name as a *may*-definition that
    /// uses the version before it, so the value the name held when no arm runs
    /// survives into the join.
    #[test]
    fn an_opaque_switch_arm_that_calls_a_writer_may_define_the_name_it_writes() {
        let ssa = ssa_of_function(
            "proc zero {v} {upvar 1 $v x; set x 0}\nproc p {s} {\n set line 5\n\
             switch -glob -- $s { g* { zero line } }\n puts $line\n}\n",
            "::p",
        );
        let marker = ssa_statements(&ssa)
            .into_iter()
            .find(|statement| is_arm_writes_marker(&statement.statement))
            .expect("the switch is followed by the marker for what its callee writes");
        let line = ssa.var_symbol("line").expect("line");
        assert_eq!(marker.may_defs, HashSet::from([line]));
        assert_eq!(marker.defs[&line], 2);
        assert_eq!(marker.uses[&line], 1);
        assert!(marker.quoted_uses.contains(&line));
        // A callee that writes a global, not this frame's name, adds no
        // may-definition of a local, and an arm that calls nothing adds no
        // marker.
        for source in [
            "proc hit {} {global hits; incr hits}\nproc p {s} {\n set n 5\n\
             switch -glob -- $s { g* { hit } }\n puts $n\n}\n",
            "proc p {s} {\n set n 5\n switch -glob -- $s { g* { set m 1 } }\n puts $n\n}\n",
        ] {
            let ssa = ssa_of_function(source, "::p");
            let n = ssa.var_symbol("n").expect("n");
            assert!(
                ssa_statements(&ssa)
                    .into_iter()
                    .filter(|statement| is_arm_writes_marker(&statement.statement))
                    .all(|statement| !statement.may_defs.contains(&n)),
                "{source}"
            );
        }
    }

    /// The body of an opaque `catch` stays inside the call, so what it writes is
    /// a *may*-definition the marker ahead of the call states: it reads the
    /// version before it, the solver joins the two, and the call itself defines
    /// only its result variable.
    #[test]
    fn an_opaque_catch_may_define_the_names_its_body_writes() {
        let ssa = ssa_of_function(
            "set g 5\ncatch { if {[gets stdin] eq {q}} { set g 0 } } msg\nputs $g$msg\n",
            "::top",
        );
        let statements = ssa_statements(&ssa);
        let marker = statements
            .iter()
            .find(|statement| is_arm_writes_marker(&statement.statement))
            .expect("the catch body's writes are stated ahead of the call");
        let g = ssa.var_symbol("g").expect("g");
        let msg = ssa.var_symbol("msg").expect("msg");
        assert_eq!(marker.may_defs, HashSet::from([g]));
        assert_eq!(marker.defs[&g], 2);
        assert_eq!(marker.uses[&g], 1);
        assert!(marker.quoted_uses.contains(&g));
        let call = statements
            .iter()
            .find(|statement| {
                matches!(&statement.statement, Statement::Call { command, .. } if command == "catch")
            })
            .expect("the catch call");
        assert!(call.defs.contains_key(&msg));
        assert!(
            !call.defs.contains_key(&g),
            "the call defines no name its body writes"
        );
    }

    /// The call reads a name its body writes as the body's own: what the body
    /// consumes of the frame is its reads less its writes, as an opaque
    /// `switch`'s arms are read, so `catch {set i 0; puts $i}` reads nothing
    /// of `i`, while a name the body only reads is still a read of the frame.
    #[test]
    fn an_opaque_catch_reads_its_own_writes_as_its_own() {
        let ssa = ssa_of_function("catch {set i 0; puts $i; puts $j}\n", "::top");
        let statements = ssa_statements(&ssa);
        let call = statements
            .iter()
            .find(|statement| {
                matches!(&statement.statement, Statement::Call { command, .. } if command == "catch")
            })
            .expect("the catch call");
        let i = ssa.var_symbol("i").expect("i");
        let j = ssa.var_symbol("j").expect("j");
        assert!(!call.uses.contains_key(&i), "{:?}", call.uses);
        assert_eq!(call.uses.get(&j), Some(&0), "{:?}", call.uses);
    }

    /// A call to a command the module cannot see reads its words before its
    /// head runs, so the version each word reads is the one the call holds,
    /// which is recorded — the code the call reaches may read it — and the code
    /// may rewrite the name, so a read after the call is of the fresh version
    /// the marker leaves, which is not, and whose binding is the version the
    /// call held. A name only a braced word carries, which the code may
    /// evaluate, is recorded as well.
    #[test]
    fn a_call_the_module_cannot_see_holds_the_versions_its_words_read() {
        for (source, names) in [
            ("set cmd puts\n$cmd hi\nputs $cmd\n", vec!["cmd"]),
            ("set a 1\nset b 2\n$cmd $a $b\nputs $a$b\n", vec!["a", "b"]),
            ("set a 1\nset b 2\nget $a $b\nputs $a$b\n", vec!["a", "b"]),
            ("set f x.tcl\nsource $f\nputs $f\n", vec!["f"]),
        ] {
            let ssa = ssa_of_function(source, "::top");
            for name in names {
                let symbol = ssa.var_symbol(name).expect("the name is an SSA symbol");
                assert!(
                    ssa.name_is_observed_by_unseen_call(name, 1),
                    "{source}: {name}#1"
                );
                assert!(
                    !ssa.name_is_observed_by_unseen_call(name, 2),
                    "{source}: {name}#2"
                );
                assert_eq!(ssa.binding_version(symbol, 2), 1, "{source}: {name}#2");
            }
        }
        for source in [
            "set cmd puts\nset x 1\n$cmd hi\nputs $x\n",
            "set x 1\nget {$x}\nputs $x\n",
            "set x 1\nputs [get $x]\nputs $x\n",
        ] {
            let ssa = ssa_of_function(source, "::top");
            assert!(ssa.name_is_observed_by_unseen_call("x", 1), "{source}");
        }
    }

    /// The marker beside such a call defines no name: each name live past it
    /// takes a fresh version where it stands
    /// ([`SsaFunction::value_clobbers`]), whose binding is the version before
    /// it, and a loop that holds the call places the φ the fresh version
    /// needs. A name no read after the marker reaches takes none.
    #[test]
    fn the_marker_beside_a_call_the_module_cannot_see_gives_live_names_fresh_versions() {
        let fresh = |ssa: &SsaFunction, symbol: Symbol| -> Vec<(Version, Version)> {
            ssa.value_clobbers
                .values()
                .flat_map(HashMap::values)
                .filter_map(|versions| versions.get(&symbol).copied())
                .collect()
        };
        let ssa = ssa_of_function("set a 1\nget $a\nputs $a\n", "::top");
        let marker = ssa_statements(&ssa)
            .into_iter()
            .find(|statement| is_unseen_call_marker(&statement.statement))
            .expect("the call is followed by its marker");
        assert!(marker.defs.is_empty() && marker.may_defs.is_empty());
        let a = ssa.var_symbol("a").expect("a");
        assert_eq!(fresh(&ssa, a), [(1, 2)]);
        assert_eq!(ssa.binding_version(a, 2), 1);

        let ssa = ssa_of_function(
            "set a 1\nwhile {[gets stdin line] >= 0} { get $a }\nputs $a\n",
            "::top",
        );
        assert!(
            ssa.blocks
                .values()
                .any(|block| block.phis.iter().any(|phi| ssa.var_name(phi.name) == "a")),
            "the loop joins the fresh version `a` takes where the call sits"
        );

        let ssa = ssa_of_function("set a 1\nget $a\nset a 2\nputs $a\n", "::top");
        let a = ssa.var_symbol("a").expect("a");
        assert!(fresh(&ssa, a).is_empty());
    }

    #[test]
    fn binding_versions_follow_clobber_chains_until_a_real_write() {
        let ssa = ssa_of_function(
            "set a 1\nget $a\nget $a\nputs $a\nset a 2\nget $a\nputs $a\n",
            "::top",
        );
        let a = ssa.var_symbol("a").expect("a");
        let bindings: Vec<_> = (0..=5)
            .map(|version| ssa.binding_version(a, version))
            .collect();
        assert_eq!(bindings, [0, 1, 1, 1, 4, 4]);
    }

    #[test]
    fn clobbering_a_version_zero_requires_a_known_entry_binding() {
        let ssa = ssa_of_function(
            "proc p {a} {get $a; puts $a; puts $b; set b 1; get $b; puts $b}",
            "::p",
        );
        let a = ssa.var_symbol("a").expect("parameter");
        let b = ssa.var_symbol("b").expect("local");
        assert_eq!(ssa.binding_version(a, 1), 0);
        assert_eq!(ssa.binding_version(b, 1), 1);
        assert_eq!(ssa.binding_version(b, 2), 1);
    }

    /// A call to a command the module cannot see inside a `catch` body, or with
    /// a computed head, records the versions live where it sits, as a call the
    /// graph lowers does, in a procedure as at the top level; a call the module
    /// resolves records nothing.
    #[test]
    fn a_catch_body_and_a_computed_head_record_the_versions_live_where_they_sit() {
        for source in [
            "set x 1\ncatch {foo}\nputs $x\n",
            "set x 1\ncatch {foo} msg\nputs $x\n",
            "set x 1\ncatch { if {1} { foo } }\nputs $x\n",
            "set x 1\ncatch { puts [foo] }\nputs $x\n",
            "set x 1\ncatch { source other.tcl }\nputs $x\n",
            "set x 1\n$cmd\nputs $x\n",
            "set x 1\n$cmd arg\nputs $x\n",
            "set x 1\nputs [$cmd]\n",
            "set x 1\nif {[$cmd]} { puts hi }\n",
            "set x 1\nif {[catch {foo}]} { puts hi }\n",
            "set x 1\nset rc [catch {foo}]\nputs $x\n",
            "set x 1\nputs [catch { puts [foo] }]\n",
            "set x 1\nif {[catch $script]} { puts hi }\n",
        ] {
            let ssa = ssa_of_function(source, "::top");
            assert!(ssa.name_is_observed_by_unseen_call("x", 1), "{source}");
        }
        for (source, name, observed) in [
            (
                "proc p {} {\n set x 1\n catch { if {1} { foo } }\n puts $x\n}\n",
                "::p",
                true,
            ),
            ("proc p {} {\n set x 1\n $cmd\n puts $x\n}\n", "::p", true),
            ("proc p {} {\n set x 1\n puts [$cmd]\n}\n", "::p", true),
            (
                "proc p {} {\n set x 1\n catch { if {1} { source other.tcl } }\n puts $x\n}\n",
                "::p",
                true,
            ),
            (
                "proc foo {} { puts hi }\nset x 1\ncatch { if {1} { foo } }\nputs $x\n",
                "::top",
                false,
            ),
        ] {
            let ssa = ssa_of_function(source, name);
            assert_eq!(
                ssa.name_is_observed_by_unseen_call("x", 1),
                observed,
                "{source}"
            );
        }
    }

    /// A command an arm runs that may write any name — `namespace eval`,
    /// `dict with`, `eval $script`, an `uplevel` — is followed by the barrier
    /// the graph puts after such a command it lowers; an arm that holds none
    /// has no barrier after it.
    #[test]
    fn an_opaque_switch_arm_that_may_write_any_name_is_followed_by_a_barrier() {
        let barrier_after_switch = |source: &str, name: &str| {
            let ssa = ssa_of_function(source, name);
            let statements = ssa_statements(&ssa);
            statements.iter().any(|statement| {
                matches!(
                    &statement.statement,
                    Statement::Barrier { tokens: Some(tokens), .. }
                        if matches!(
                            tokens.synthetic,
                            Some(
                                crate::ir::SyntheticMarker::CallerFrameOpaque
                                    | crate::ir::SyntheticMarker::GlobalFrameOpaque
                            )
                        )
                )
            })
        };
        for (source, name) in [
            (
                "set go 1\nswitch -glob -- [gets stdin] { q* { namespace eval :: {set go 0} } }\n",
                "::top",
            ),
            (
                "proc p {s} {\n set go 1\n switch -glob -- $s { q* { dict with d { set go 0 } } }\n}\n",
                "::p",
            ),
            (
                "proc p {s} {\n set go 1\n switch -glob -- $s { q* { eval $s } }\n}\n",
                "::p",
            ),
        ] {
            assert!(barrier_after_switch(source, name), "{source}");
        }
        assert!(!barrier_after_switch(
            "proc p {s} {\n set go 1\n switch -glob -- $s { q* { set go 0 } }\n}\n",
            "::p"
        ));
    }
}
