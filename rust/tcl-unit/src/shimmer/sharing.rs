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

//! Shared-value copy-on-write detection (S103).
//!
//! C Tcl never mutates a value another holder can still see: every
//! variable-mutating list/dict command duplicates a shared value before
//! writing — `Tcl_IsShared(...) → Tcl_DuplicateObj(...)` in
//! `Tcl_LappendObjCmd` (`tclVar.c`, the `else if (Tcl_IsShared(varValuePtr))`
//! copy), `TclLsetFlat` (`tclListObj.c`, `subListPtr = Tcl_IsShared(listPtr)
//! ? Tcl_DuplicateObj(listPtr) : listPtr`), and each `dict`
//! variable-mutating subcommand (`tclDictObj.c`, the `if
//! (Tcl_IsShared(dictPtr)) { dictPtr = Tcl_DuplicateObj(dictPtr); }` blocks;
//! the core mutation APIs `Tcl_ListObjAppendElement` / `Tcl_ListObjReplace`
//! / `Tcl_DictObjPut` all `Tcl_Panic` on a shared object, so callers MUST
//! copy first). So `lappend`/`lset`/`dict set` on a value with refcount ≥ 2
//! is an O(n) whole-value copy on every call — the classic hidden cost when
//! a list is also stored somewhere else.
//!
//! Verified against tclsh 8.6.14 (`tcl::unsupported::representation`,
//! pointer identity is the evidence — the printed refcount also counts
//! transient stack references):
//!
//! ```text
//! set a [lrepeat 1000 x]; set b $a
//!   b before:            object pointer at 0x...eff0   (same as a — shared)
//!   lappend b y
//!   b after:             object pointer at 0x...fa10   (fresh duplicate)
//!   a after:             object pointer at 0x...eff0   (original, untouched)
//! set d $c; lset d 0 z        → d gets a fresh pointer
//! set f $e; dict set f k3 v3  → f gets a fresh pointer
//! set h $g; lappend g z       → g gets a fresh pointer (mutating the SOURCE
//!                               while the copy lives duplicates too)
//! set n $m; set m "gone"; lappend n y
//!                             → n keeps its pointer (sole holder — no copy)
//! ```
//!
//! # The tight pattern (deliberate under-approximation)
//!
//! A value is *provably* shared at a mutation site only when this pass can
//! see both holders. It fires exclusively on:
//!
//! 1. a same-block pure-copy assignment `set b $a` (the value word is
//!    exactly one variable reference — tclsh-verified `set b "$a"` shares
//!    the same object, so the quoted form counts too), followed by
//! 2. a mutation of `b` — or of `a`, the symmetric case — through
//!    `lappend` / `lset` / `dict set|unset|append|lappend|incr` whose
//!    consumed SSA version is exactly the version the copy created (any
//!    intervening redefinition breaks the pair), while
//! 3. the *other* member of the pair is still read afterwards (an operand
//!    or terminator use strictly after the mutation in the same block, or
//!    in a block reachable from it) — both holders alive, so the duplicate
//!    is guaranteed and the sharing is evidently wanted.
//!
//! Everything looser stays silent by design:
//!
//! - **Parameters mutated directly** (`proc p {l} { lappend l x }`): the
//!   caller's copy is the normal case — C Tcl procs receive shared argument
//!   objects by design, and idiomatic Tcl accepts the first-write copy.
//!   (The pattern above cannot match one anyway: the mutation must consume
//!   the same-block copy's own def.) A copy *from* a parameter (`set b
//!   $lst; lappend b x` with `$lst` still read) does fire — the in-proc
//!   alias makes the duplicate unconditional, tclsh-verified above.
//! - **Explicit copies** (`set b [lrange $a 0 end]`) are not pure-var-ref
//!   assignments — no pair, silent.
//! - **A dead source** (`a` never read after the mutation): the duplicate
//!   still happens at runtime — the variable slot keeps its reference until
//!   rewritten — but the fix is trivial and flagging it would punish
//!   harmless code, so the pass demands a live partner.
//! - **Aliased / traced / qualified names** (`global`, `variable`,
//!   `upvar`, in-function `trace`, `::`-qualified, `TclOO` instance
//!   variables) and **array elements** (one conflated SSA symbol per
//!   array): another route can reach the slot or the symbol conflates
//!   distinct runtime slots — abstain, matching the sibling passes'
//!   FP-SH-02/13/15 guards.
//! - **Cross-block copies, `eval`-style barriers between copy and
//!   mutation, phi-carried liveness**: abstain.
//!
//! Diagnostic: **S103**, severity Hint — "mutation of a potentially shared
//! value copies it".

use std::collections::{HashMap, HashSet};
use tcl_registry::facts::FactView;

use tcl_core_types::DiagCode;
use tcl_lexer::Span;

use tcl_analysis::sccp::cfg_order;
use tcl_binding::command_binding::cfg::{BlockId, Function as CfgFunction};
use tcl_binding::command_binding::ir::Statement;
use tcl_lowering::def_use::{DefUseFacts, UseKind, UseSite};
use tcl_lowering::ssa::{SsaFunction, Symbol, Version};

use super::SharingWarning;
use super::graph::build_successors;

/// A same-block pure-copy assignment `set dst $src`: the two SSA values
/// that share one runtime object from this statement on.
struct CopyPair {
    src: (Symbol, Version),
    dst: (Symbol, Version),
    /// Span of the `set dst $src` statement, for the related-span note.
    span: Span,
}

/// Resolve the registry-declared shared-container mutation target.
///
/// The effective command, subcommand, form, target position, and arity floor
/// are all registry data. Unknown or dynamic shapes abstain.
///
fn mutation_target(stmt: &Statement, context: super::ShimmerContext<'_>) -> Option<String> {
    let invocation = context.statement(stmt)?;
    let offset = invocation.argument_offset();
    let effective_count = invocation.argument_count().checked_sub(offset)?;
    let index = invocation
        .representation_effect()
        .mutation_target_index(effective_count, offset)?;
    invocation.argument_literal(index)
}

/// Function-wide inputs and memos threaded through the walk.
struct SharingCtx<'a> {
    registry: FactView<'a>,
    context: super::ShimmerContext<'a>,
    cfg: &'a CfgFunction,
    ssa: &'a SsaFunction,
    def_use: &'a DefUseFacts,
    executable_blocks: &'a HashSet<BlockId>,
    /// Name-keyed CFG successor map ([`build_successors`]).
    succs: HashMap<String, Vec<String>>,
    /// Forward-reachability memo, per mutation block (BFS over successor
    /// names; a block reaches itself only via a cycle).
    reachable_memo: HashMap<String, HashSet<String>>,
    /// Names another route can reach: `global`/`variable`/`upvar` aliases
    /// and in-function `trace` targets (the per-function view the type/SCCP
    /// passes also consume), plus the caller's implicit instance-variable
    /// set.
    excluded_names: HashSet<String>,
    /// Array bases conflate every element onto one SSA symbol (FP-SH-13) —
    /// a pair or mutation involving one may mix distinct runtime slots.
    array_syms: HashSet<Symbol>,
}

impl SharingCtx<'_> {
    /// Whether the variable is outside the pass's certainty envelope —
    /// aliased/traced/instance names, `::`-qualified names, array bases.
    fn excluded(&self, name: &str, sym: Symbol) -> bool {
        tcl_syntax::naming::is_absolute(name)
            || self.excluded_names.contains(name)
            || self.array_syms.contains(&sym)
    }
}

/// Shared-value warnings for one function under the caller's value facts.
#[must_use]
pub(super) fn find_sharing_warnings_with_context<S: std::hash::BuildHasher>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    def_use: &DefUseFacts,
    executable_blocks: &HashSet<BlockId>,
    context: super::ShimmerContext<'_>,
    extra_scope_aliases: Option<&HashSet<String, S>>,
) -> Vec<SharingWarning> {
    let registry = context.registry();
    let mut excluded_names =
        tcl_lowering::var_observability::analyse_var_observability_with_metadata_context(
            cfg,
            registry,
            context.metadata(),
        )
        .escaping_var_names();
    if let Some(extra) = extra_scope_aliases {
        excluded_names.extend(extra.iter().cloned());
    }
    let mut ctx = SharingCtx {
        registry,
        context,
        cfg,
        ssa,
        def_use,
        executable_blocks,
        succs: build_successors(cfg),
        reachable_memo: HashMap::new(),
        excluded_names,
        array_syms: super::thunking::array_element_symbols(cfg, ssa),
    };

    let mut out = Vec::new();
    for block_id in cfg_order(cfg) {
        if !executable_blocks.contains(&block_id) {
            continue;
        }
        let Some(ssa_block) = ssa.blocks.get(&block_id) else {
            continue;
        };
        let block_name = cfg.block_name(block_id).to_owned();

        // Live copy pairs seen so far in this block. A `Barrier`/`UpFrame`
        // can rewrite arbitrary variables without an SSA version bump, so
        // it clears the tracked pairs (abstain across it).
        let mut pairs: Vec<CopyPair> = Vec::new();
        for (idx, ss) in ssa_block.statements.iter().enumerate() {
            match &ss.statement {
                Statement::Barrier { .. } | Statement::UpFrame { .. } => pairs.clear(),
                Statement::AssignValue { span, .. } => {
                    if let Some(pair) = copy_pair(
                        &ctx,
                        tcl_lowering::ssa::SsaSourceView::at_statement(ssa, block_id, idx),
                        ss,
                        *span,
                    ) {
                        pairs.push(pair);
                    }
                }
                stmt => {
                    if let Some(w) = mutation_warning(&mut ctx, &block_name, idx, ss, stmt, &pairs)
                    {
                        out.push(w);
                    }
                }
            }
        }
    }
    out
}

/// Scalar destination data from the shared structural name projection.
/// Array members remain excluded because their root symbol can conflate cells.
fn copy_destination_name(statement: &Statement) -> Option<String> {
    let projection = tcl_binding::ir_helpers::structural_variable_write_projection(statement);
    if projection.opaque_variable_frame {
        return None;
    }
    let [name] = projection.literal_names.as_slice() else {
        return None;
    };
    tcl_syntax::naming::split_element_ref(name)
        .is_none()
        .then(|| name.clone())
}

/// Recognise a pure-copy assignment `set dst $src` and build its
/// [`CopyPair`]. `None` for anything else — a computed value, an excluded
/// name, a self-copy, or an assignment whose SSA versions are unavailable.
fn copy_pair(
    ctx: &SharingCtx<'_>,
    source: tcl_lowering::ssa::SsaSourceView<'_>,
    ss: &tcl_lowering::ssa::SsaStatement,
    span: Span,
) -> Option<CopyPair> {
    let dst_name = copy_destination_name(&ss.statement)?;
    let dst_sym = source.symbol(&dst_name)?;
    let invocation = ctx.context.statement(&ss.statement)?;
    (invocation
        .argument_literal(invocation.argument_offset())?
        .as_str()
        == dst_name)
        .then_some(())?;
    let word = invocation.effective_words().words.get(2)?;
    let place = source.read_word_place(word, ctx.registry)?;
    if matches!(
        place.kind,
        tcl_names::place::PlaceKind::ArrayElem | tcl_names::place::PlaceKind::ArrayWhole
    ) {
        return None;
    }
    let read = source.read_word(word)?;
    let src_sym = read.symbol;
    let (spelling, _) = word.sole_variable_substitution()?;
    let root = tcl_syntax::naming::variable_reference_root_bytes(
        spelling.as_bytes(),
        ctx.context.config(),
    )
    .ok()??;
    let src_name = core::str::from_utf8(root).ok()?;
    if dst_sym == src_sym || ctx.excluded(&dst_name, dst_sym) || ctx.excluded(src_name, src_sym) {
        return None;
    }
    let src_ver = read.version?;
    let dst_ver = *ss.defs.get(&dst_sym)?;
    // A version-0 source is a parameter/live-in — still a genuine share
    // (tclsh-verified in the module docs), so it is kept.
    Some(CopyPair {
        src: (src_sym, src_ver),
        dst: (dst_sym, dst_ver),
        span,
    })
}

/// Check one candidate mutation statement against the block's live copy
/// pairs and build the S103 warning when the tight pattern completes:
/// `stmt` mutates one member of a pair at exactly the shared version and
/// the other member is still read afterwards.
fn mutation_warning(
    ctx: &mut SharingCtx<'_>,
    block_name: &str,
    stmt_idx: usize,
    ss: &tcl_lowering::ssa::SsaStatement,
    stmt: &Statement,
    pairs: &[CopyPair],
) -> Option<SharingWarning> {
    let target = mutation_target(stmt, ctx.context)?;
    if tcl_syntax::naming::split_element_ref(&target).is_some() {
        return None;
    }
    let target_name = target.as_str();
    let target_sym = ctx
        .ssa
        .var_symbol_at(ctx.cfg.block_id(block_name)?, stmt_idx, target_name)?;
    if ctx.excluded(target_name, target_sym) {
        return None;
    }
    // The mutation must consume a version and write a new one —
    // `{*}`-expanded or dynamic-name spellings record no def and are
    // skipped.
    let used_ver = *ss.uses.get(&target_sym)?;
    ss.defs.get(&target_sym)?;
    let mutated = (target_sym, used_ver);
    // First matching pair wins (deterministic: pairs are in statement
    // order); one warning per mutation statement.
    let (partner_key, copy_span) = pairs.iter().find_map(|p| {
        if p.dst == mutated {
            Some((p.src, p.span))
        } else if p.src == mutated {
            Some((p.dst, p.span))
        } else {
            None
        }
    })?;
    let live_read = partner_read_after(ctx, block_name, stmt_idx, partner_key)?;
    let command = stmt.canonical_command_or_source().to_owned();
    let variable = target_name.to_owned();
    let shared_with = ctx.ssa.var_name(partner_key.0).to_owned();
    let mut related = vec![(
        copy_span,
        format!("'{variable}' and '{shared_with}' share one value from here"),
    )];
    if let Some(sp) = live_read.span {
        related.push((sp, format!("'{shared_with}' is still read here")));
    }
    Some(SharingWarning {
        span: stmt.span(),
        message: format!(
            "mutation of a potentially shared value copies it — '{command}' \
             duplicates '{variable}' (still shared with '{shared_with}') \
             before writing",
        ),
        variable,
        shared_with,
        command,
        code: DiagCode::S103,
        related,
    })
}

/// Evidence that the partner is still read after the mutation.
struct LiveRead {
    /// Best-effort span of one qualifying read, when resolvable.
    span: Option<Span>,
}

/// Is the partner SSA value read strictly *after* the mutation? Returns the
/// [`LiveRead`] evidence when it is, `None` when the partner is dead past
/// the mutation.
///
/// "After" means: an operand use later in the same block, a terminator use
/// of the same block (the terminator executes after every statement), or
/// any use in a different executable block forward-reachable from the
/// mutation's block. Phi-incoming uses do not count — value flow through a
/// merge is not the direct read the tight pattern demands. Same-block uses
/// at earlier indices are first-iteration reads even under a loop (the
/// re-entry value arrives through a phi as a different version), so they
/// never count.
fn partner_read_after(
    ctx: &mut SharingCtx<'_>,
    block_name: &str,
    stmt_idx: usize,
    partner: (Symbol, Version),
) -> Option<LiveRead> {
    let partner_symbol = ctx.def_use.symbol(ctx.ssa, partner.0)?;
    let uses: &[UseSite] = ctx.def_use.uses_of(partner_symbol, partner.1);
    let mut verdict: Option<LiveRead> = None;
    for u in uses {
        if u.class == tcl_lowering::ssa::UseClass::Quoted {
            continue;
        }
        let qualifies = match u.kind {
            UseKind::PhiIncoming => false,
            UseKind::Terminator => {
                u.block == block_name
                    || reachable(ctx, block_name, &u.block) && executable(ctx, &u.block)
            }
            // A name position (`llength $x` vs `lappend x y`) is as much a
            // later read of the partner as an operand is.
            UseKind::Operand | UseKind::VariableName => {
                if u.block == block_name {
                    usize::try_from(u.statement_index).is_ok_and(|i| i > stmt_idx)
                } else {
                    reachable(ctx, block_name, &u.block) && executable(ctx, &u.block)
                }
            }
        };
        if !qualifies {
            continue;
        }
        let span = use_span(ctx, u);
        // Prefer a use with a resolvable span for the related note.
        if span.is_some() {
            return Some(LiveRead { span });
        }
        verdict = Some(LiveRead { span: None });
    }
    verdict
}

/// Whether `block` (by name) is forward-reachable from `from` via CFG
/// successor edges, memoised per source block. The source block itself is
/// only reachable through a cycle.
fn reachable(ctx: &mut SharingCtx<'_>, from: &str, block: &str) -> bool {
    if !ctx.reachable_memo.contains_key(from) {
        let mut seen: HashSet<String> = HashSet::new();
        let mut frontier: Vec<String> = ctx.succs.get(from).cloned().unwrap_or_default();
        while let Some(bn) = frontier.pop() {
            if !seen.insert(bn.clone()) {
                continue;
            }
            if let Some(next) = ctx.succs.get(&bn) {
                frontier.extend(next.iter().cloned());
            }
        }
        ctx.reachable_memo.insert(from.to_owned(), seen);
    }
    ctx.reachable_memo[from].contains(block)
}

/// Whether the named block survived SCCP (a use in a proven-dead block is
/// no evidence of liveness).
fn executable(ctx: &SharingCtx<'_>, block: &str) -> bool {
    ctx.cfg
        .block_id(block)
        .is_some_and(|id| ctx.executable_blocks.contains(&id))
}

/// Best-effort source span for a qualifying use site.
fn use_span(ctx: &SharingCtx<'_>, u: &UseSite) -> Option<Span> {
    let id = ctx.cfg.block_id(&u.block)?;
    match u.kind {
        UseKind::Operand | UseKind::VariableName => {
            let idx = usize::try_from(u.statement_index).ok()?;
            ctx.ssa
                .blocks
                .get(&id)
                .and_then(|b| b.statements.get(idx))
                .map(|ss| ss.statement.span())
        }
        UseKind::Terminator => ctx
            .cfg
            .blocks
            .get(&id)
            .and_then(|b| b.terminator.as_ref())
            .and_then(tcl_binding::command_binding::cfg::Terminator::span),
        UseKind::PhiIncoming => None,
    }
}
