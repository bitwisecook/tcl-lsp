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

//! Shared helpers for the analyser diagnostics families.
//!
//! Free functions and small types used by more than one diagnostic family
//! (or by both the per-function dispatcher in the module root and a family):
//! source-slice extraction, dotted-quad scanning shared between the
//! subnet-mask and invalid-IP checks, the substitution / braced-word
//! predicates shared by the usage and security checks, the
//! defined-variable / existence-guard / globals-written collectors consumed
//! by the read-before-set machinery, and the [`UndefSuppression`] context
//! plus its phi-undef index that the dataflow read-before-set emitters
//! consult.

use std::collections::HashSet;
use tcl_dialect::model::SurfaceQuery;

use rustc_hash::{FxHashMap, FxHashSet};

use super::dataflow::failed_catch::{FailedCatches, mark_failed_catches};
use super::dataflow::write_traces::mark_writes_a_trace_undoes;
use crate::cfg::BlockId;
use crate::unseen_effects::{Policy, UnseenView};

/// Find a case-insensitive match for `variable` in `defined_vars`.
///
/// The source text covered by `span`, or `None` when the span is out
/// of bounds / not on char boundaries.
pub(super) fn source_slice(source: &str, span: tcl_lexer::Span) -> Option<String> {
    let start = span.start() as usize;
    let end = span.end() as usize;
    if start <= end && end <= source.len() {
        source.get(start..end).map(str::to_owned)
    } else {
        None
    }
}

/// A `\w` byte: ASCII alphanumeric or underscore (word boundary basis).
pub(super) fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// One dotted-quad match found in a value: the four octet substrings and
/// the byte offset where it begins (for context checks like a preceding
/// `/`).
pub(super) struct DottedQuad<'a> {
    pub(super) octets: [&'a str; 4],
    pub(super) start: usize,
    /// Byte offset just past the final octet (the regex `m.end()`).
    pub(super) end: usize,
}

/// Find every `\b\d{1,N}.\d{1,N}.\d{1,N}.\d{1,N}\b` dotted quad in
/// `text` (non-overlapping, left-to-right), replacing the regex scan.
/// `max_digits` caps each octet's digit count (`3` for the subnet-mask
/// check, `4` for the invalid-IP one).  Each octet starts at a word
/// boundary, so a longer digit run (a 4th/5th digit) simply fails to
/// align with the following `.` and is skipped — matching the regex.
pub(super) fn find_dotted_quads(text: &str, max_digits: usize) -> Vec<DottedQuad<'_>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let boundary_before = i == 0 || !is_word_byte(bytes[i - 1]);
        if boundary_before && let Some((octets, end)) = match_dotted_quad(text, i, max_digits) {
            out.push(DottedQuad {
                octets,
                start: i,
                end,
            });
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// Match a dotted quad starting at byte `start` (a word boundary), each
/// octet `1..=max_digits` digits separated by `.`, requiring a trailing
/// word boundary.  Returns the octet substrings and the end offset.
fn match_dotted_quad(text: &str, start: usize, max_digits: usize) -> Option<([&str; 4], usize)> {
    let bytes = text.as_bytes();
    let mut pos = start;
    let mut octets: [&str; 4] = [""; 4];
    for (k, slot) in octets.iter_mut().enumerate() {
        let run_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        let len = pos - run_start;
        if len == 0 || len > max_digits {
            return None;
        }
        *slot = &text[run_start..pos];
        if k < 3 {
            if bytes.get(pos) != Some(&b'.') {
                return None;
            }
            pos += 1; // consume the dot
        }
    }
    // Trailing `\b`: end of string or a non-word byte.
    if pos < bytes.len() && is_word_byte(bytes[pos]) {
        return None;
    }
    Some((octets, pos))
}

/// True when `tok` is a brace-quoted word (`{…}`, a `Str` token).
pub(super) fn is_braced_word(tok: &tcl_lexer::Token) -> bool {
    tok.kind == tcl_lexer::TokenType::Str
}

/// True when `text` carries a substitution (`$` / `[`) or `tok` is a
/// `Var` / `Cmd` token.
pub(in crate::analyser) fn has_substitution(text: &str, tok: &tcl_lexer::Token) -> bool {
    has_substitution_of_kind(text, tok.kind)
}

/// [`has_substitution`] for a consumer that holds the word's token *kind*
/// without the token itself — the IR's `CommandTokens` records `argv_kinds`
/// alongside `argv_texts`, with no `Token` to hand.  The one predicate both
/// spellings share, so a change to what counts as a substitution reaches
/// every static-word check at once.
pub(in crate::analyser) fn has_substitution_of_kind(
    text: &str,
    kind: tcl_lexer::TokenType,
) -> bool {
    text.contains('$')
        || text.contains('[')
        || matches!(kind, tcl_lexer::TokenType::Var | tcl_lexer::TokenType::Cmd)
}

/// The safety class of a "wrap this word in braces" quick-fix (W100's
/// unbraced expression, W105's unbraced code block).
///
/// Bracing is the recommended form because it stops Tcl substituting the
/// word *before* the command sees it.  That is exactly why it cannot be
/// classified once for the whole diagnostic code: where the
/// written word carries no substitution, brace-quoting reaches the command
/// with byte-identical text and nothing observable changes; where it does,
/// the fix deliberately removes a round of substitution and a program that
/// depended on it changes behaviour.  C Tcl 9.0.3:
///
/// ```tcl
/// set a {$x}; set x 3; set b 2
/// puts [expr $a + $b]      ;# 5  — `$a` substitutes to `$x`, then expr
/// puts [expr {$a + $b}]    ;# error: `$a` is the string `$x`
/// ```
///
/// Equivalence therefore requires the written word to be substitution-free
/// on *every* mechanism the outer parse applies:
///
/// * no `$` / `[` and no whole-word `Var` / `Cmd` token — the caller passes
///   this as *`has_substitution`*, since W100 and W105 each already compute
///   it (W100 over a joined argument run, W105 over one body word);
/// * no backslash — the outer parse decodes `\n`, `\t`, `\x41`, and a
///   line continuation, so the braced text is not the text that reached
///   the command before;
/// * no `"` — a quoted word is stripped of its quotes by the outer parse,
///   so brace-quoting it either keeps them as literal characters or (where
///   the emitter strips them) depends on the word being exactly one quoted
///   run, which a `"a" eq "b"` argument list is not.
pub(in crate::analyser) fn brace_wrap_fix_safety(
    text: &str,
    has_substitution: bool,
) -> crate::analyser::types::FixSafety {
    use crate::analyser::types::FixSafety;
    if has_substitution || text.contains('\\') || text.contains('"') {
        FixSafety::BehaviourHardening
    } else {
        FixSafety::SemanticsEquivalent
    }
}

/// Whether one word of a [`tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS`]
/// tail contributes *statically-known script text* to the `Tcl_ConcatObj`
/// join — the one predicate every eval-family static-tail check shares
/// (`utils::concat_script_window`, `concat_barrier_words`), so what counts
/// as static moves everywhere at once.
///
/// A braced (`Str`) word always does: the braces blocked every outer
/// substitution, so its contents reach the join byte-for-byte — a `$` or
/// `[` inside is script *text* that the eval-family command itself
/// resolves when the joined script runs, not a value consumed before it
/// (tclsh8.6.14 / tclsh9.0.4: `set value 5; eval {set l2} {$value};
/// puts $l2` → `5`).
///
/// Any other word is static only when nothing runs before the join: no
/// `$`/`[` substitution ([`has_substitution_of_kind`], which also rejects
/// whole-word `Var`/`Cmd` tokens), no backslash (the outer parse decodes
/// it, so the joined text is not the written text), and no quote byte
/// (quoting is consumed by the outer parse, never carried into the join).
/// A `{*}` expansion prefix restructures the words entirely and is never
/// static.
pub(in crate::analyser) fn word_is_static_script_text(
    text: &str,
    kind: tcl_lexer::TokenType,
) -> bool {
    match kind {
        tcl_lexer::TokenType::Str => true,
        tcl_lexer::TokenType::Expand => false,
        _ => !has_substitution_of_kind(text, kind) && !text.contains(['\\', '"']),
    }
}

/// An identifier-continuation byte: ASCII alphanumeric, `_`, or `:` (the
/// namespace-separator byte).
pub(super) fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b':'
}

/// Names whose whole binding is removed by an `unset` call.  Conservative:
/// only a **literal** bare name kills
/// (a dynamic `unset $name` targets the variable *named by* `$name`, not
/// `name` itself — yet the IR records `name` in the call's defs, so a
/// `$`-stripping harvest would wrongly mark it killed).  Per-element
/// `unset x(k)` drops one array element, not the binding, so it is
/// skipped too.
fn whole_unset_names(args: &[String]) -> FxHashSet<String> {
    let mut out = FxHashSet::default();
    let mut i = 0;
    while i < args.len() && args[i].starts_with('-') {
        let is_dashdash = args[i] == "--";
        i += 1;
        if is_dashdash {
            break;
        }
    }
    for raw in &args[i..] {
        // Literal bare names only — skip dynamic (`$`/`${…}`/`[…]`) and
        // element-subscripted (`x(k)`) targets.
        if raw.contains('$') || raw.contains('[') || raw.contains('(') {
            continue;
        }
        let base = crate::naming::normalise_var_name(raw);
        if !base.is_empty() {
            out.insert(base.to_string());
        }
    }
    out
}

/// Read-only context threaded unchanged through [`phi_can_undef`]'s recursion:
/// the phi indices, the `unset`-killed set, the executable block / edge sets,
/// the dominating existence guards, the registry-owned startup binding, and
/// the SSA function itself.
pub(super) struct PhiUndefCtx<'a> {
    /// The registry whose special-variable faces answer the startup facts,
    /// pack rows included.
    pub registry: &'a tcl_registry::CommandRegistry,
    pub phi_def: &'a PhiDefMap,
    pub phi_block: &'a PhiBlockMap,
    pub killed: &'a FxHashSet<(String, crate::ssa::Version)>,
    pub may_defs: &'a MayDefMap,
    pub considered: &'a HashSet<BlockId>,
    pub executable_edges: &'a HashSet<(BlockId, BlockId)>,
    /// The edges only a loop jump not written as one takes, which reach no
    /// undef origin ([`crate::cfg::Function::possible_jumps`]).
    pub possible_jumps: &'a FxHashSet<(BlockId, BlockId)>,
    /// The function's solver result, whose existence guards
    /// ([`crate::sccp::SccpResult::guarded`]) prove a place bound in the
    /// region a guard's edge enters: an incoming whose predecessor, or a
    /// may-definition whose block, lies there reaches no undef origin.
    pub sccp: &'a crate::sccp::SccpResult,
    /// Startup bindings exist only in the document's initial global frame.
    pub initial_global: bool,
    /// Locals that registry metadata says alias the interpreter's global
    /// namespace in this function (`global name`).
    pub global_aliases: &'a HashSet<String>,
    pub dialect: Option<SurfaceQuery<'a>>,
    pub ssa: &'a crate::ssa::SsaFunction,
    /// [`crate::cfg::Function::finally_exits`].
    pub finally_exits: &'a [crate::cfg::FinallyExit],
    /// The definitions a route's outcome preserved, each with the version
    /// it read ([`crate::sccp::SccpResult::preserved`]).
    pub preserved: &'a std::collections::HashMap<crate::ssa::ValueKey, crate::ssa::Version>,
    /// Where code the module cannot see runs that may set any name
    /// ([`w210_unseen`]).
    pub unseen: UnseenView<'a>,
}

/// Marks a phi of the block a `finally` clause starts from as the code after
/// the `try` sees it: merged over the completing ways into the clause only.
const COMPLETED: crate::ssa::Version = 1 << 31;

impl PhiUndefCtx<'_> {
    /// [`completed_version`] of the binding `version` reads in `block`.
    fn reaching(
        &self,
        symbol: crate::ssa::Symbol,
        version: crate::ssa::Version,
        block: BlockId,
    ) -> crate::ssa::Version {
        let origin = binding_origin(self.ssa, self.preserved, symbol, version);
        completed_version(self.ssa, self.finally_exits, (symbol, origin), block)
    }
}

/// What `block` sees of `version`: the version itself, or, where it is a
/// merge of the ways into a `finally` clause and `block` runs only after the
/// `try` completed, that merge without the ways that go elsewhere (#3535).
fn completed_version(
    ssa: &crate::ssa::SsaFunction,
    finally_exits: &[crate::cfg::FinallyExit],
    (symbol, version): VersionKey,
    block: BlockId,
) -> crate::ssa::Version {
    let completed = finally_exits.iter().any(|exit| {
        ssa.blocks.get(&exit.entry).is_some_and(|entry| {
            entry
                .phis
                .iter()
                .any(|phi| (phi.name, phi.version) == (symbol, version))
        }) && crate::loops::dominates(ssa, exit.after, block)
    });
    if completed {
        version | COMPLETED
    } else {
        version
    }
}

/// The version of `name` a read of `version` in `block` reaches.
pub(super) fn version_read_in(
    fu: &crate::compilation_unit::FunctionUnit,
    name: &str,
    version: crate::ssa::Version,
    block: BlockId,
) -> crate::ssa::Version {
    if fu.cfg.finally_exits.is_empty() {
        return version;
    }
    let Some(symbol) = fu.ssa.var_symbol(name) else {
        return version;
    };
    let origin = binding_origin(&fu.ssa, &fu.sccp.preserved, symbol, version);
    let reached = completed_version(&fu.ssa, &fu.cfg.finally_exits, (symbol, origin), block);
    if reached == origin { version } else { reached }
}

/// The version whose binding a read of `version` reads: through the
/// definitions a route preserved ([`through_preserved`]) and the fresh
/// versions a call to code the module cannot see gave the names live after
/// it ([`crate::ssa::SsaFunction::binding_version`]), followed until neither
/// moves it. Each step reads an earlier version, so the walk ends.
fn binding_origin(
    ssa: &crate::ssa::SsaFunction,
    preserved: &std::collections::HashMap<crate::ssa::ValueKey, crate::ssa::Version>,
    symbol: crate::ssa::Symbol,
    mut version: crate::ssa::Version,
) -> crate::ssa::Version {
    loop {
        let origin = ssa.binding_version(symbol, through_preserved(preserved, symbol, version));
        if origin == version {
            return version;
        }
        version = origin;
    }
}

/// The version a read of `version` reads through the definitions a route
/// preserved: a preserved definition is its prior version's value and
/// existence, followed until a version no outcome preserved.
fn through_preserved(
    preserved: &std::collections::HashMap<crate::ssa::ValueKey, crate::ssa::Version>,
    symbol: crate::ssa::Symbol,
    mut version: crate::ssa::Version,
) -> crate::ssa::Version {
    // A preserved definition reads an earlier version, so the chain ends;
    // the bound keeps a malformed map from looping.
    for _ in 0..=preserved.len() {
        match preserved.get(&(symbol, version)) {
            Some(&prior) if prior != version => version = prior,
            _ => break,
        }
    }
    version
}

/// Return the registry spelling for a potential startup variable, removing
/// only Tcl's global marker.  A named namespace (`::pkg::name`) deliberately
/// remains qualified and cannot accidentally inherit a global startup fact.
pub(super) fn startup_var_name(name: &str) -> &str {
    let normalised = crate::naming::normalise_var_name(name);
    normalised.strip_prefix("::").unwrap_or(normalised)
}

/// Whether `name` resolves to the interpreter's global binding in this
/// analysis frame.  The `global`-alias set comes from a registry trait, so a
/// new dialect spelling can opt in without a command-name branch here.
pub(super) fn has_global_startup_binding(
    name: &str,
    initial_global: bool,
    global_aliases: &HashSet<String>,
) -> bool {
    if initial_global || crate::naming::normalise_var_name(name).starts_with("::") {
        return true;
    }
    let startup_name = startup_var_name(name);
    global_aliases.iter().any(|alias| {
        let alias_normalised = crate::naming::normalise_var_name(alias);
        alias_normalised
            .strip_prefix("::")
            .unwrap_or(alias_normalised)
            == startup_name
    })
}

/// Startup facts for one variable name, as [`phi_can_undef`] needs them.
///
/// They depend only on `name` (and the registry-owned dialect data), so they
/// are computed once per name instead of once per phi operand examined.
#[derive(Clone, Copy)]
struct StartupFacts {
    /// The default Tcl host binds this name before user code runs.
    readable_at_startup: bool,
    /// A read after `unset` materialises the value again — registry data
    /// confines this to `tcl_precision` on Tcl 8.x.
    rematerialises_after_unset: bool,
}

impl StartupFacts {
    fn for_name(name: &str, ctx: &PhiUndefCtx<'_>) -> Self {
        let startup_name = startup_var_name(name);
        let global_binding =
            has_global_startup_binding(name, ctx.initial_global, ctx.global_aliases);
        Self {
            readable_at_startup: global_binding
                && ctx
                    .registry
                    .is_readable_at_startup(startup_name, ctx.dialect),
            rematerialises_after_unset: global_binding
                && ctx.registry.is_lazily_readable(startup_name, ctx.dialect),
        }
    }
}

/// A phi version, as the undef trace keys them: the variable's interned SSA
/// [`Symbol`](crate::ssa::Symbol) rather than its name, so the index and its
/// worklist hash and copy a pair of `u32`s.
type VersionKey = (crate::ssa::Symbol, crate::ssa::Version);

/// Answers for [`phi_can_undef`], built once per [`PhiUndefCtx`] and shared by
/// every query run against it.
///
/// The trace used to be a DFS per query whose `seen` set was a *path* (grey)
/// set with no result reuse, so it enumerated every simple path through the
/// phi graph: N sibling conditional writes to one variable followed by a read
/// cost ~2^N visits, and real Quartus sources reach N ≈ 105 (issue #2021).
/// [`PhiUndefIndex::build`] answers every version at once instead, in one pass
/// over the phi operands plus a worklist.
#[derive(Default)]
pub(super) struct PhiUndefMemo {
    index: Option<PhiUndefIndex>,
}

impl PhiUndefMemo {
    /// The index, built on first use. `ctx` must be the same context on every
    /// call — a memo is per-context state, not a cache across contexts.
    fn index(&mut self, ctx: &PhiUndefCtx<'_>) -> &PhiUndefIndex {
        self.index.get_or_insert_with(|| PhiUndefIndex::build(ctx))
    }
}

/// Every version that can be undefined, plus the per-name facts the leaf
/// answers need.
struct PhiUndefIndex {
    /// Phi versions reaching an undef origin on some executable path.
    undef: FxHashSet<VersionKey>,
    /// `unset`-killed versions and the answer each gives.
    killed: FxHashMap<VersionKey, bool>,
    /// Startup facts per variable, for the version-0 answer.
    facts: FxHashMap<crate::ssa::Symbol, StartupFacts>,
}

impl PhiUndefIndex {
    /// Mark every phi version that can be undefined.
    ///
    /// A phi is undef when any of its reachable, non-existence-guarded
    /// incomings is undef, an incoming being undef when it is the version-0
    /// origin (and the host does not bind the name at startup), an
    /// `unset`-killed version (that a read does not materialise again), or
    /// itself an undef phi. Nothing else in that rule depends on how a version
    /// was reached, so it is plain reachability over the phi-operand graph:
    /// this walks the *reverse* graph from the undef origins, which answers
    /// every version in one pass — the same answers a per-query forward DFS
    /// gives, without re-deriving them once per path.
    ///
    /// Cycles need no special case here, and that keeps the old walk's
    /// "a back-edge is not undef" rule exactly. That walk's cut only stopped
    /// it re-entering a version already open on the *current* path, never
    /// stopping it reaching one by another route, and a query started with an
    /// empty path — so it still explored every version reachable from the
    /// query, and answered `true` for exactly the queries that reach an undef
    /// origin. A loop-header phi is undef only when an origin genuinely
    /// reaches it: going round the loop offers nothing the entry edge did not,
    /// so a phi whose only route to an origin is through itself stays
    /// unmarked, just as the cut answered "not undef" on the back-edge.
    fn build(ctx: &PhiUndefCtx<'_>) -> Self {
        let mut facts: FxHashMap<crate::ssa::Symbol, StartupFacts> = FxHashMap::default();
        let mut killed: FxHashMap<VersionKey, bool> = FxHashMap::default();
        for (name, version) in ctx.killed {
            let Some(symbol) = ctx.ssa.var_symbol(name) else {
                continue;
            };
            let name_facts = *facts
                .entry(symbol)
                .or_insert_with(|| StartupFacts::for_name(name, ctx));
            // A Tcl read trace is not an eager startup fact: `unset` removes
            // the current value, but a later read materialises it again.
            // Eager bindings such as argv remain genuine W210 reads after
            // `unset`.
            killed.insert((symbol, *version), !name_facts.rematerialises_after_unset);
        }

        let mut walk = UndefWalk::default();
        for (key, phi) in ctx.phi_def {
            let (name, version) = (&key.0, key.1);
            let symbol = phi.name;
            let node = (symbol, version);
            let name_facts = *facts
                .entry(symbol)
                .or_insert_with(|| StartupFacts::for_name(name, ctx));
            if killed.contains_key(&node) {
                // Killed wins over the phi: the version is decided by the kill,
                // and its incomings never come into it.
                continue;
            }
            // The block this phi lives in — the destination of each incoming
            // edge.
            let this_block = ctx.phi_block.get(key).copied();
            for (&pred, &incoming) in &phi.incoming {
                if !ctx.considered.contains(&pred) || ctx.sccp.needs_an_unseen_unset(ctx.ssa, pred)
                {
                    continue;
                }
                // A phi has one operand per predecessor *edge*; an operand
                // arriving on a non-executable edge (SCCP proved the edge dead
                // — e.g. the `cond → exit` edge of `while 1`, which a `break`
                // makes the loop's only real exit) can never actually be read,
                // so its version-0 origin must not count as a possible undef.
                // This filter is only applied when SCCP edge info is available
                // (a non-empty set).
                if let Some(block) = this_block
                    && (ctx.possible_jumps.contains(&(pred, block))
                        || (!ctx.executable_edges.is_empty()
                            && !ctx.executable_edges.contains(&(pred, block))))
                {
                    continue;
                }
                // An existence guard whose region holds the predecessor proves
                // the variable defined there, unless the rung holds it unbound
                // at the predecessor's exit after a test that found it possibly
                // bound: the guard proves the version it tested, not the one an
                // `unset` in its region leaves (#2371).
                let unbound = Some(tcl_registry::value_transfer::Existence::Unbound);
                if ctx.sccp.guarded(ctx.ssa, name, pred)
                    && (ctx.sccp.existence_at_exit(pred, symbol) != unbound
                        || ctx
                            .sccp
                            .guard_tests(ctx.ssa, name, pred)
                            .into_iter()
                            .all(|test| ctx.sccp.existence_at_exit(test, symbol) == unbound))
                {
                    continue;
                }
                // A definition a route preserved, and the fresh version a call
                // to code the module cannot see leaves, read the binding of an
                // earlier version.
                let incoming = ctx.reaching(symbol, incoming, pred);
                // An entry binding that reaches the edge only after code the
                // module cannot see may be one that code set, as a version-0
                // read after it is.
                if incoming == 0 && ctx.unseen.ran_before_must(ctx.ssa, pred, -1) {
                    continue;
                }
                walk.take(
                    node,
                    (symbol, incoming),
                    &killed,
                    name_facts.readable_at_startup,
                );
            }
        }
        // A name an opaque `switch`'s arm may write is a phi with one
        // operand: the version the statement read, which it holds when no arm
        // runs. An existence guard whose region holds the `switch` proves that
        // version defined, unless the rung holds it unbound where the
        // `switch` reads it after a test that found it possibly bound, as for
        // the phis above: `if {[info exists x]} {unset x; switch ...}` leaves
        // `x` unset when no arm writes it (#2371). The block's exit is no
        // point for this, since it follows the arms' may-writes; the prior
        // version's fact at the block is the one the `switch` reads.
        for (key, &(block, prior)) in ctx.may_defs {
            let Some(symbol) = ctx.ssa.var_symbol(&key.0) else {
                continue;
            };
            let node = (symbol, key.1);
            let unbound = Some(tcl_registry::value_transfer::Existence::Unbound);
            if killed.contains_key(&node)
                || (ctx.sccp.guarded(ctx.ssa, &key.0, block)
                    && (ctx.sccp.existence_at(block, (symbol, prior)) != unbound
                        || ctx
                            .sccp
                            .guard_tests(ctx.ssa, &key.0, block)
                            .into_iter()
                            .all(|test| ctx.sccp.existence_at_exit(test, symbol) == unbound)))
            {
                continue;
            }
            let name_facts = *facts
                .entry(symbol)
                .or_insert_with(|| StartupFacts::for_name(&key.0, ctx));
            let prior = through_preserved(ctx.preserved, symbol, prior);
            let prior = completed_version(ctx.ssa, ctx.finally_exits, (symbol, prior), block);
            walk.take(
                node,
                (symbol, prior),
                &killed,
                name_facts.readable_at_startup,
            );
        }
        let undef = walk.finish();
        Self {
            undef,
            killed,
            facts,
        }
    }
}

/// The reachability walk behind [`PhiUndefIndex::build`]: which versions can
/// reach an undef origin, over the operand edges of the phis and of the
/// opaque `switch` may-definitions.
#[derive(Default)]
struct UndefWalk {
    undef: FxHashSet<VersionKey>,
    worklist: Vec<VersionKey>,
    /// Reverse operand edges: an undef version makes every version that takes
    /// it as an operand undef too.
    users: FxHashMap<VersionKey, Vec<crate::ssa::Version>>,
}

impl UndefWalk {
    /// `node` takes `operand`: undef when the operand is an undef origin or
    /// already known undef, and recorded as a user of it otherwise.
    fn take(
        &mut self,
        node: VersionKey,
        operand: VersionKey,
        killed: &FxHashMap<VersionKey, bool>,
        readable_at_startup: bool,
    ) {
        let origin = if let Some(&answer) = killed.get(&operand) {
            answer
        } else if operand.1 == 0 {
            // A version-zero incoming normally is the undef origin. The
            // default Tcl host, however, binds a registry-declared subset
            // before user code, and a conditional write would otherwise make
            // a merge with the startup version look undefined.
            // Procedure-local frames never set `initial_global`.
            !readable_at_startup
        } else if self.undef.contains(&operand) {
            true
        } else {
            // Another phi (or a concrete definition, which is never undef
            // and so never enters `undef`).
            self.users.entry(operand).or_default().push(node.1);
            return;
        };
        if origin && self.undef.insert(node) {
            self.worklist.push(node);
        }
    }

    /// Follow every undef version to the versions that take it.
    fn finish(mut self) -> FxHashSet<VersionKey> {
        while let Some(node) = self.worklist.pop() {
            let Some(users) = self.users.get(&node) else {
                continue;
            };
            for &user in users {
                let up = (node.0, user);
                if self.undef.insert(up) {
                    self.worklist.push(up);
                }
            }
        }
        self.undef
    }
}

/// Phi-from-undef trace.  A use's SSA version > 0 normally proves a prior
/// definition reached it, but a phi result whose reachable incomings
/// include an undefined (version-0) or `unset`-killed origin only reaches
/// on a subset of paths — the others read an unset variable.  Returns
/// true when `(name, version)` can be undefined on some reachable path.
///
/// Version 0 is
/// the undef origin; an `unset`-killed version is undef; a non-phi
/// (concrete) definition is never undef; a phi is undef if any of its
/// reachable, non-existence-guarded incomings is undef.  Cycles
/// (loop-header phis) conservatively resolve to *not* undef on the cycle.
///
/// `memo` holds the [`PhiUndefIndex`] that answers this, built on the first
/// query and reused by every later one; it must only be shared between
/// queries whose [`PhiUndefCtx`] is the same.
pub(super) fn phi_can_undef(
    name: &str,
    version: crate::ssa::Version,
    ctx: &PhiUndefCtx<'_>,
    memo: &mut PhiUndefMemo,
) -> bool {
    let Some(symbol) = ctx.ssa.var_symbol(name) else {
        // No SSA symbol means the function never defines the name, so it has
        // neither a phi nor a kill: only the startup answer can apply.
        return version == 0 && !StartupFacts::for_name(name, ctx).readable_at_startup;
    };
    let version = binding_origin(ctx.ssa, ctx.preserved, symbol, version);
    let index = memo.index(ctx);
    if let Some(&answer) = index.killed.get(&(symbol, version)) {
        return answer;
    }
    if version == 0 {
        return !index
            .facts
            .get(&symbol)
            .copied()
            .unwrap_or_else(|| StartupFacts::for_name(name, ctx))
            .readable_at_startup;
    }
    index.undef.contains(&(symbol, version))
}

/// `(name, version) → Phi` index used by [`phi_can_undef`].
pub(super) type PhiDefMap = FxHashMap<(String, crate::ssa::Version), crate::ssa::Phi>;

/// `(name, version) → defining block` index, so [`phi_can_undef`] can test
/// each incoming `(pred, phi_block)` edge against the SCCP-executable edge set.
pub(super) type PhiBlockMap = FxHashMap<(String, crate::ssa::Version), BlockId>;

/// The versions an opaque `switch` may define — a name one of its arms
/// writes — each with the version the statement read and the block it sits
/// in. Such a version holds its prior one when no arm runs, so it is
/// undefined exactly when that one can be: a phi with one operand.
pub(super) type MayDefMap =
    FxHashMap<(String, crate::ssa::Version), (BlockId, crate::ssa::Version)>;

/// The step each definition of a call to a procedure of the module takes
/// from the callee's transfer summary, by `(name, version)`, with the block
/// the call sits in and the version it found
/// ([`crate::value_transfer::summary_steps`]).
pub(super) type CallStepMap = FxHashMap<
    (String, crate::ssa::Version),
    (
        crate::value_transfer::ExistenceStep,
        BlockId,
        crate::ssa::Version,
    ),
>;

/// The [`CallStepMap`] of `fu`'s calls in `considered` blocks: empty where
/// no module's procedures are in hand.
pub(super) fn call_steps(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    module: Option<&crate::interprocedural::ModuleProcedures<'_>>,
    registry: &tcl_registry::CommandRegistry,
) -> CallStepMap {
    let mut steps = CallStepMap::default();
    let Some(module) = module else {
        return steps;
    };
    let config = crate::dynamic_names::lexer_config_for(registry);
    for &bn in considered {
        let Some(block) = fu.ssa.blocks.get(&bn) else {
            continue;
        };
        for (index, statement) in block.statements.iter().enumerate() {
            let view = (&config, registry.profile());
            let summary =
                crate::value_transfer::summary_steps(module, &fu.name, &statement.statement, view);
            if summary.is_empty() {
                continue;
            }
            // A loop of the callee is taken to run, as one of this function is.
            let loops_bind = crate::value_transfer::places_loops_bind(
                module,
                &fu.name,
                &statement.statement,
                view,
            );
            for (place, step) in summary {
                let step = if loops_bind.contains(&place) {
                    crate::value_transfer::ExistenceStep::of(
                        tcl_registry::value_transfer::ExistenceOutcome::Bind(
                            tcl_registry::value_transfer::BindingKind::Either,
                        ),
                    )
                } else {
                    step
                };
                let Some(symbol) = fu.ssa.var_symbol(&place) else {
                    continue;
                };
                if let Some(&version) = statement.defs.get(&symbol) {
                    let prior = crate::sccp::prior_version(block, index, symbol);
                    steps.insert((place, version), (step, bn, prior));
                }
            }
        }
    }
    steps
}

/// The indices [`phi_can_undef`] answers from: phi operands, the block each
/// phi sits in, the `unset`-killed versions, and the may-definitions of the
/// opaque `switch` statements.
pub(super) struct UndefIndexMaps {
    pub phi_def: PhiDefMap,
    pub phi_block: PhiBlockMap,
    pub killed: FxHashSet<(String, crate::ssa::Version)>,
    pub may_defs: MayDefMap,
    pub binding_arms: FxHashSet<(String, crate::ssa::Version)>,
    pub elsewhere: FxHashMap<(String, crate::ssa::Version), crate::ssa::Version>,
}

/// Record as may-definitions the versions of the places a statement's nested
/// commands unbind and nothing else in it writes, each with the version it
/// read: those of its words, or those of the host whose words a word-effects
/// marker states (`set rc [catch {unset x}]`), or, for the marker summarising
/// a branch, those of the branch's condition. Only a statement that reads a
/// name it defines can carry one; a control statement's words stay unknown.
fn add_nested_unbind_may_defs(
    fu: &crate::compilation_unit::FunctionUnit,
    block: BlockId,
    statements: &[crate::ssa::SsaStatement],
    index: usize,
    registry: Option<&tcl_registry::CommandRegistry>,
    may_defs: &mut MayDefMap,
) {
    use crate::ir::Statement;
    let Some(s) = statements.get(index) else {
        return;
    };
    if !s.defs.keys().any(|symbol| s.uses.contains_key(symbol)) {
        return;
    }
    let host = match s.statement.word_effects_host() {
        Some(crate::ir::WordEffectsHost::Statement) => {
            match crate::ssa::word_effects_host(statements, index) {
                Some(host) => &statements[host].statement,
                None => return,
            }
        }
        Some(crate::ir::WordEffectsHost::Dispatch) => return,
        None => &s.statement,
    };
    let registry = registry.unwrap_or_else(|| tcl_registry::default_registry());
    let embedded = if host.synthetic_marker() == Some(crate::ir::SyntheticMarker::Condition) {
        let Some(crate::cfg::Terminator::Branch { condition, .. }) = fu
            .cfg
            .blocks
            .get(&block)
            .and_then(|b| b.terminator.as_ref())
        else {
            return;
        };
        crate::ir_helpers::expression_command_substitutions(condition, registry, None)
    } else {
        crate::ir_helpers::evaluated_command_substitutions(host, registry)
    };
    let mut names = crate::ir_helpers::unbind_only_variables(embedded.all_commands(), registry);
    match host {
        Statement::AssignConst { name, .. }
        | Statement::AssignExpr { name, .. }
        | Statement::AssignValue { name, .. }
        | Statement::Incr { name, .. } => names.retain(|n| n != name),
        Statement::Call { .. } => {
            let targets = named_targets(host, registry);
            names.retain(|n| !targets.contains(&n.as_str()));
        }
        _ => {}
    }
    for name in names {
        let Some(symbol) = fu.ssa.var_symbol(&name) else {
            continue;
        };
        if let (Some(&version), Some(&prior)) = (s.defs.get(&symbol), s.uses.get(&symbol)) {
            may_defs.entry((name, version)).or_insert((block, prior));
        }
    }
}

/// Record as may-definitions the places the scripts in a statement's words may
/// write or leave alone, as where an `if` in one has no `else`
/// (`puts [if {$c} {set x 1}]`).
fn add_nested_skipped_writes(
    fu: &crate::compilation_unit::FunctionUnit,
    block: BlockId,
    sblock: &crate::ssa::SsaBlock,
    index: usize,
    caught: &CaughtWrites<'_>,
    may_defs: &mut MayDefMap,
) {
    use crate::certain_writes::Skipped;
    use crate::ir::{Statement, SyntheticMarker, WordEffectsHost};
    use crate::ir_helpers::WordStep;

    let registry = caught.registry;
    let s = &sblock.statements[index];
    if s.defs.is_empty() {
        return;
    }
    let callees = crate::certain_writes::Callees {
        module: caught.module,
        caller: &fu.cfg,
    };
    let recorded = || {
        let span = s.statement.span();
        let in_body = fu.cfg.body_script_words.contains(&span);
        in_body.then(|| fu.cfg.script_words.get(&span).cloned())?
    };
    let steps = match s.statement.synthetic_marker() {
        Some(SyntheticMarker::WordEffects(WordEffectsHost::Statement)) => {
            crate::ssa::word_effects_host(&sblock.statements, index).and_then(|host| {
                nested_writer_steps(&sblock.statements[host].statement, callees, registry)
            })
        }
        Some(
            SyntheticMarker::WordEffects(WordEffectsHost::Dispatch) | SyntheticMarker::Condition,
        ) => recorded(),
        None if matches!(s.statement, Statement::Call { .. }) => {
            nested_writer_steps(&s.statement, callees, registry)
        }
        _ => None,
    };
    let Some(steps) = steps else {
        return;
    };
    let rebound = &fu.cfg.rebound_builtins;
    let own = named_targets(&s.statement, registry);
    let skipped = crate::certain_writes::skipped_writes(&steps, rebound, callees, registry);
    // What a condition's own commands may do is known to its branches, unless
    // one is replaced.
    let mut known = Vec::new();
    if s.statement.synthetic_marker() == Some(SyntheticMarker::Condition) {
        let scripts = || steps.iter().filter_map(WordStep::script);
        if !scripts().any(|text| rebound.may_be_named_in(text)) {
            known.extend(
                scripts()
                    .flat_map(|text| crate::ir_helpers::condition_script_out_vars(text, registry)),
            );
        }
    }
    for (&symbol, &version) in &s.defs {
        let name = fu.ssa.var_name(symbol);
        let skips = match skipped.get(name) {
            Some(Skipped::Possibly) => !known.iter().any(|known| known == name),
            Some(Skipped::Certainly) => true,
            None => false,
        };
        if skips && !own.contains(&name) {
            let prior = crate::sccp::prior_version(sblock, index, symbol);
            may_defs
                .entry((name.to_owned(), version))
                .or_insert((block, prior));
        }
    }
}

/// Record as may-definitions the places a statement defines only because code
/// in another frame may touch them. Where that code surely sets one, the
/// ordered walk of the scripts says so.
fn add_elsewhere_writes(
    fu: &crate::compilation_unit::FunctionUnit,
    block: BlockId,
    sblock: &crate::ssa::SsaBlock,
    index: usize,
    may_defs: &mut MayDefMap,
    elsewhere: &mut FxHashMap<(String, crate::ssa::Version), crate::ssa::Version>,
) {
    let s = &sblock.statements[index];
    let Some(names) = fu.cfg.elsewhere_writes.get(&s.statement.span()) else {
        return;
    };
    // An assignment's own definition is not its words'.
    if !matches!(s.statement, crate::ir::Statement::Call { .. }) {
        return;
    }
    for (&symbol, &version) in &s.defs {
        let name = fu.ssa.var_name(symbol);
        if names.contains(name) {
            let prior = crate::sccp::prior_version(sblock, index, symbol);
            let key = (name.to_owned(), version);
            elsewhere.insert(key.clone(), prior);
            may_defs.entry(key).or_insert((block, prior));
        }
    }
}

/// The scripts and reads of `host`'s words, where a body among them writes.
fn nested_writer_steps(
    host: &crate::ir::Statement,
    callees: crate::certain_writes::Callees<'_>,
    registry: &tcl_registry::CommandRegistry,
) -> Option<Vec<crate::ir_helpers::WordStep>> {
    let embedded = crate::ir_helpers::evaluated_command_substitutions(host, registry);
    let called = || {
        let mut commands = embedded.all_commands().enumerate();
        commands.any(|(at, words)| embedded.is_in_body(at) && !callees.places(words).is_empty())
    };
    (embedded.writes_in_body(registry) || called())
        .then(|| crate::ir_helpers::statement_word_steps(host, registry))
}

/// The arguments by which a call names the variables that it writes itself.
fn named_targets<'a>(
    statement: &'a crate::ir::Statement,
    registry: &tcl_registry::CommandRegistry,
) -> Vec<&'a str> {
    let crate::ir::Statement::Call { command, args, .. } = statement else {
        return Vec::new();
    };
    let texts: Vec<&str> = args.iter().map(String::as_str).collect();
    registry
        .arg_indices_for_role(command, &texts, tcl_registry::ArgRole::VarWrite)
        .into_iter()
        .filter_map(|index| texts.get(index).copied())
        .collect()
}

/// Whether a call whose summary takes `step` certainly leaves a name that was
/// `prior` set, or says nothing of it.
fn certainly_binds(
    step: crate::value_transfer::ExistenceStep,
    prior: tcl_registry::value_transfer::Existence,
) -> bool {
    use tcl_registry::value_transfer::Existence;
    matches!(step.apply(prior), Existence::Bound(_) | Existence::Pending)
}

/// The names a `catch` or `try` kept opaque leaves written by a procedure its
/// scripts reach, unless they stopped first (#3084).
struct CaughtWrites<'a> {
    module: Option<&'a crate::interprocedural::ModuleProcedures<'a>>,
    function: &'a str,
    registry: &'a tcl_registry::CommandRegistry,
}

impl CaughtWrites<'_> {
    /// Fold `steps` into `held`, and say whether the script gets past them.
    fn follow(&self, steps: &[crate::cfg::CaughtStep], held: &mut HashSet<String>) -> bool {
        use crate::cfg::CaughtStep;
        for step in steps {
            match step {
                CaughtStep::Leave => return false,
                CaughtStep::Destroy(names) => held.retain(|name| !names.contains(name)),
                CaughtStep::Call(call, writes) => self.call(call, writes, held),
                CaughtStep::Arms { arms, exhaustive } => {
                    let mut past: Option<HashSet<String>> = (!exhaustive).then(|| held.clone());
                    let mut stopped = None;
                    for arm in arms {
                        let mut after = held.clone();
                        let end = if self.follow(arm, &mut after) {
                            &mut past
                        } else {
                            &mut stopped
                        };
                        *end = Some(match end.take() {
                            Some(held) => held.intersection(&after).cloned().collect(),
                            None => after,
                        });
                    }
                    let gets_past = past.is_some();
                    if let Some(left) = past.or(stopped) {
                        *held = left;
                    }
                    if !gets_past {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn call(
        &self,
        call: &crate::ir::Statement,
        writes: &std::collections::BTreeSet<String>,
        held: &mut HashSet<String>,
    ) {
        use tcl_registry::value_transfer::{BindingKind, Existence};
        let config = crate::dynamic_names::lexer_config_for(self.registry);
        let steps = self.module.map_or_else(Vec::new, |module| {
            let view = (&config, self.registry.profile());
            crate::value_transfer::summary_steps(module, self.function, call, view)
        });
        for name in writes {
            let step = steps.iter().find(|(place, _)| place == name);
            if step.is_none_or(|(_, step)| certainly_binds(*step, Existence::Unbound)) {
                held.insert(name.clone());
            } else if step.is_some_and(|(_, step)| {
                !certainly_binds(*step, Existence::Bound(BindingKind::Either))
            }) {
                held.remove(name);
            }
        }
    }
}

/// The exception edges into the end of a flattened `catch` or `try` body, by
/// handler block and name, that no longer count as leaving the name unset: a
/// procedure the body reaches writes the name through `upvar`. Whether the
/// body failed before that write is not known, so the name is not proven unset
/// where the region ends (#3084). A write the body may undo is no such write.
fn caught_callee_writes(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    steps: &CallStepMap,
    registry: &tcl_registry::CommandRegistry,
) -> FxHashMap<(BlockId, crate::ssa::Symbol), FxHashSet<BlockId>> {
    let mut caught: FxHashMap<_, FxHashSet<BlockId>> = FxHashMap::default();
    if fu.cfg.callee_writes.is_empty() {
        return caught;
    }
    let successors = |block: &BlockId| {
        fu.cfg
            .blocks
            .get(block)
            .map_or_default(crate::cfg::Block::successors)
    };
    for entry in &fu.cfg.region_entries {
        let handler = entry.handler;
        let failures: FxHashSet<BlockId> = fu
            .cfg
            .exception_edges
            .iter()
            .filter(|(from, to)| *to == handler && !successors(from).contains(&handler))
            .map(|&(from, _)| from)
            .collect();
        let reach = |from: Vec<BlockId>| {
            let mut reached = FxHashSet::default();
            let mut pending = from;
            while let Some(block) = pending.pop() {
                if block != handler
                    && considered.contains(&block)
                    && crate::loops::dominates(&fu.ssa, entry.first, block)
                    && reached.insert(block)
                {
                    pending.extend(successors(&block));
                }
            }
            reached
        };
        let body = reach(vec![entry.first]);
        let statements: Vec<(BlockId, usize, &crate::ssa::SsaStatement)> = body
            .iter()
            .filter_map(|&block| Some((block, fu.ssa.blocks.get(&block)?)))
            .flat_map(|(block, sblock)| {
                let statements = sblock.statements.iter().enumerate();
                statements.map(move |(index, statement)| (block, index, statement))
            })
            .collect();
        let writers: Vec<_> = statements
            .iter()
            .filter_map(|&(block, index, statement)| {
                let names = fu.cfg.callee_writes.get(&statement.statement.span())?;
                Some((block, index, statement, names))
            })
            .collect();
        if writers.is_empty() {
            continue;
        }
        let destroyed: Vec<_> = statements
            .iter()
            .filter_map(|&(block, index, statement)| {
                let names = crate::cfg_builder::destroyed_names(&statement.statement, registry)?;
                Some((block, index, names))
            })
            .collect();
        for (block, index, statement, names) in writers {
            let after = if destroyed.is_empty() {
                FxHashSet::default()
            } else {
                reach(successors(&block))
            };
            for (&symbol, &version) in &statement.defs {
                let name = fu.ssa.var_name(symbol);
                let binds = steps
                    .get(&(name.to_owned(), version))
                    .is_none_or(|(step, ..)| {
                        certainly_binds(*step, tcl_registry::value_transfer::Existence::Unbound)
                    });
                let undone = destroyed.iter().any(|(at, later, destroyed)| {
                    (after.contains(at) || (*at == block && *later > index))
                        && destroyed.iter().any(|destroyed| destroyed == name)
                });
                if names.contains(name) && binds && !undone {
                    caught
                        .entry((handler, symbol))
                        .or_default()
                        .extend(&failures);
                }
            }
        }
    }
    caught
}

/// `phi` without the operands of the blocks in `failures`.
fn drop_failures(phi: &crate::ssa::Phi, failures: Option<&FxHashSet<BlockId>>) -> crate::ssa::Phi {
    let mut phi = phi.clone();
    if let Some(failures) = failures {
        phi.incoming.retain(|pred, _| !failures.contains(pred));
    }
    phi
}

/// Record the may-definitions of `s`, which states what the arms or scripts
/// of another statement may write.
fn add_arm_may_defs(
    fu: &crate::compilation_unit::FunctionUnit,
    block: BlockId,
    s: &crate::ssa::SsaStatement,
    caught: &CaughtWrites<'_>,
    (may_defs, binding_arms): (
        &mut MayDefMap,
        &mut FxHashSet<(String, crate::ssa::Version)>,
    ),
) {
    if crate::ssa::is_passed_names_marker(&s.statement) {
        return;
    }
    let unbinds = fu.cfg.arm_unbinds.get(&s.statement.span());
    // A base the statement refreshes only for an element it may write reads
    // its prior version for liveness alone: it stays the definition it is here.
    let refreshed = crate::ssa::refreshed_bases(&s.statement, caught.registry);
    let mut held = HashSet::default();
    if crate::ssa::is_effect_marker(&s.statement)
        && let Some(steps) = fu.cfg.caught_steps.get(&s.statement.span())
    {
        caught.follow(steps, &mut held);
    }
    for symbol in &s.may_defs {
        let name = fu.ssa.var_name(*symbol);
        if refreshed.iter().any(|base| base == name) || held.contains(name) {
            continue;
        }
        if let (Some(&version), Some(&prior)) = (s.defs.get(symbol), s.uses.get(symbol)) {
            may_defs.insert((name.to_owned(), version), (block, prior));
            if !unbinds.is_some_and(|names| names.contains(name)) {
                binding_arms.insert((name.to_owned(), version));
            }
        }
    }
}

/// Record the phis of block `bn`, each without the values a caught failure
/// rules out, and beside it the one a completed `try` … `finally` leaves.
fn index_phis(
    fu: &crate::compilation_unit::FunctionUnit,
    (bn, sblock): (BlockId, &crate::ssa::SsaBlock),
    caught_failures: &FxHashMap<(BlockId, crate::ssa::Symbol), FxHashSet<BlockId>>,
    phi_def: &mut PhiDefMap,
    phi_block: &mut PhiBlockMap,
) {
    for phi in &sblock.phis {
        let phi_name = fu.ssa.var_name(phi.name).to_owned();
        let phi = drop_failures(phi, caught_failures.get(&(bn, phi.name)));
        phi_block.insert((phi_name.clone(), phi.version), bn);
        for exit in &fu.cfg.finally_exits {
            if exit.entry == bn {
                let mut completed = phi.clone();
                completed.version |= COMPLETED;
                completed
                    .incoming
                    .retain(|pred, _| exit.completing.contains(pred));
                let key = (phi_name.clone(), completed.version);
                phi_block.insert(key.clone(), bn);
                phi_def.insert(key, completed);
            }
        }
        phi_def.insert((phi_name, phi.version), phi);
    }
}

fn destroys_variable(commands: &tcl_registry::CommandRegistry, name: &str) -> bool {
    commands.get(name).is_some_and(|spec| {
        spec.traits
            .contains(tcl_registry::Traits::DESTROYS_VARIABLE)
    })
}

/// Build the `(name, version) → Phi` index, the `(name, version) → block`
/// index, and the set of `unset`-killed versions for [`phi_can_undef`],
/// restricted to `considered` (executable) blocks.
pub(super) fn build_phi_undef_index(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    registry: Option<&tcl_registry::CommandRegistry>,
    steps: &CallStepMap,
    module: Option<&crate::interprocedural::ModuleProcedures<'_>>,
) -> UndefIndexMaps {
    use crate::compilation_unit::ExistencePoint;
    use crate::ir::Statement;
    use tcl_registry::value_transfer::{BindingKind, DomainFact, Existence, FactView};
    let ssa = &fu.ssa;
    let mut phi_def: PhiDefMap = FxHashMap::default();
    let mut phi_block: PhiBlockMap = FxHashMap::default();
    let mut killed: FxHashSet<(String, crate::ssa::Version)> = FxHashSet::default();
    let mut may_defs: MayDefMap = FxHashMap::default();
    let mut binding_arms = FxHashSet::default();
    let mut elsewhere = FxHashMap::default();
    let commands = registry.unwrap_or_else(|| tcl_registry::default_registry());
    let caught_failures = caught_callee_writes(fu, considered, steps, commands);
    let caught_writes = CaughtWrites {
        module,
        function: &fu.name,
        registry: commands,
    };
    for &bn in considered {
        let Some(sblock) = ssa.blocks.get(&bn) else {
            continue;
        };
        index_phis(
            fu,
            (bn, sblock),
            &caught_failures,
            &mut phi_def,
            &mut phi_block,
        );
        for (index, s) in sblock.statements.iter().enumerate() {
            // A definition the existence rung holds unbound where it is
            // established — the variable of a `foreach` or `lmap` over a list
            // it proved empty — binds nothing: it kills like an `unset`
            // (#2441).
            for (&symbol, &version) in &s.defs {
                if fu.existence(symbol, ExistencePoint::Version(version))
                    == FactView::Domain(DomainFact::Existence(Existence::Unbound))
                {
                    killed.insert((ssa.var_name(symbol).to_owned(), version));
                }
            }
            if crate::ssa::has_arm_may_defs(&s.statement) {
                let found = (&mut may_defs, &mut binding_arms);
                add_arm_may_defs(fu, bn, s, &caught_writes, found);
            }
            // A version a nested `[unset x]` makes holds its prior one where
            // the unbind never runs, so it is undefined exactly when that one
            // is (#2263).
            add_nested_unbind_may_defs(fu, bn, &sblock.statements, index, registry, &mut may_defs);
            add_nested_skipped_writes(fu, bn, sblock, index, &caught_writes, &mut may_defs);
            add_elsewhere_writes(fu, bn, sblock, index, &mut may_defs, &mut elsewhere);
            let Statement::Call {
                command,
                canonical_command,
                args,
                ..
            } = &s.statement
            else {
                continue;
            };
            // A killing call is one the registry declares
            // `DESTROYS_VARIABLE`, under its canonical or its source spelling.
            let destroys = |name: &str| destroys_variable(commands, name);
            if !(canonical_command.as_deref().is_some_and(destroys) || destroys(command)) {
                continue;
            }
            let whole = whole_unset_names(args);
            for (&def_sym, def_ver) in &s.defs {
                let def_name = ssa.var_name(def_sym);
                if whole.contains(def_name) {
                    killed.insert((def_name.to_owned(), *def_ver));
                }
            }
        }
    }
    // A call to a procedure of the module is the assignment its summary
    // states for each place it names: a step that leaves the place unset
    // whatever it held kills it, one that sets it is a definition, and any
    // other — a may-bind, a preserve, or a may-unset, which a summary also
    // states out of its own caution — leaves the place unset where it was
    // before the call, so it reads the version before the call.
    for (key, &(step, block, prior)) in steps {
        let after_bound = step.apply(Existence::Bound(BindingKind::Either));
        let after_unbound = step.apply(Existence::Unbound);
        if after_bound == Existence::Unbound && after_unbound == Existence::Unbound {
            killed.insert(key.clone());
        } else if matches!(after_unbound, Existence::Unbound | Existence::MayBound) {
            may_defs.insert(key.clone(), (block, prior));
        }
    }
    for (block, markers) in &ssa.value_clobbers {
        if !considered.contains(block) {
            continue;
        }
        for versions in markers.values() {
            for (&symbol, &(_, fresh)) in versions {
                let origin = ssa.binding_version(symbol, fresh);
                let name = ssa.var_name(symbol).to_owned();
                if killed.contains(&(name.clone(), origin)) {
                    killed.insert((name, fresh));
                }
            }
        }
    }
    UndefIndexMaps {
        phi_def,
        phi_block,
        killed,
        may_defs,
        binding_arms,
        elsewhere,
    }
}

/// Name-level suppression facts and undef-origin indices the W210 read
/// verdict reads, harvested from `dict with` / `dict update`, qualified
/// `variable` declarations, `unset`s and the phi graph.
#[derive(Default)]
pub(super) struct UndefSuppression {
    /// A `dict with` / `dict update` is present (enables the key-aware gate).
    has_dict_with: bool,
    /// At least one dict-with target's value shape is statically unknown.
    dict_with_any_unknown: bool,
    /// Keys provably unpacked by some known-literal dict-with target.
    dict_with_known_keys: FxHashMap<String, Vec<(BlockId, usize)>>,
    /// Where `dict with` unpacks a dictionary whose keys are not known, and so
    /// may set any variable.
    dict_with_unknown_keys: Vec<(BlockId, usize)>,
    /// The dict-with target variable names themselves.
    dict_vars: HashSet<String>,
    /// Names with a concrete (version > 0) statement/phi definition.
    explicitly_defined: HashSet<String>,
    /// Local-alias tails declared by a qualified `variable ns::tail`.
    alias_tails: FxHashSet<String>,
    /// Where a command substitution buried inside an `expr` argument writes
    /// a name (`set e [expr {[catch {…} tmp] || $tmp}]` writes `tmp` during
    /// expr evaluation): per name, each `(block, statement)` that writes it.
    /// The `[…]` is opaque to SSA def tracking, so a `$tmp` read in the same
    /// expression or after it looks read-before-set; a read before it is
    /// still one. Suppress-only.
    cmd_sub_writes: FxHashMap<String, Vec<(BlockId, usize)>>,
    /// Names written by a `Traits::SCRIPT_CONCATENATES_ARGS` call whose
    /// script the lowering left as an opaque barrier — `eval set l2 hello`
    /// really does set `l2` in the caller's own frame, but its words reach
    /// the IR as barrier arguments with no def attached, so a later
    /// `puts $l2` would look read-before-set.  Name-level, suppress-only.
    script_concat_writes: FxHashSet<String>,
    /// Root-frame names also written through their other spelling
    /// ([`crate::optimiser::store_observers::root_frame_peers`]): `set ::g 5` binds the
    /// `g` a later `$g` reads, under an SSA name the read does not carry.
    /// Name-level, suppress-only.
    root_frame_peers: HashSet<String>,
    /// Root-frame names another name is linked to. A write through the link
    /// binds them, so a read asks whether there may be one.
    linked_peers: HashSet<String>,
    /// `(name, version)` pairs killed by an `unset` — undef at their reads,
    /// so a direct read of one is read-before-set just like a version-0
    /// origin.
    pub(super) killed: FxHashSet<(String, crate::ssa::Version)>,
    /// The phi operands, the block of each phi, and the opaque `switch`
    /// may-definitions [`phi_can_undef`] answers from, kept so the read
    /// verdict queries the same index this suppression was built over.
    pub(super) phi_def: PhiDefMap,
    pub(super) phi_block: PhiBlockMap,
    pub(super) may_defs: MayDefMap,
    /// The may-definitions of an opaque statement whose scripts write the
    /// name and never unset it: bound wherever the version before is.
    pub(super) binding_arms: FxHashSet<(String, crate::ssa::Version)>,
    /// The versions only code in another frame makes, each with the one
    /// before it ([`crate::cfg::Function::elsewhere_writes`]).
    elsewhere: FxHashMap<(String, crate::ssa::Version), crate::ssa::Version>,
    /// Phi versions that can be undefined on some executable path
    /// (a one-branch `set y 1` merge, or a try-handler merge). A statement
    /// read of one is read-before-set; the def-use pass can't express this
    /// because the read targets the *phi* version, not a version-0 origin.
    pub(super) can_undef: FxHashSet<(String, crate::ssa::Version)>,
    /// The branches taken where a `catch` in their condition caught an error.
    pub(super) failed_catches: FailedCatches,
    /// The definitions of [`Self::can_undef`] whose statement left their
    /// place untouched ([`crate::sccp::SccpResult::preserved`]): the solver
    /// proved no substitution wrote them, so the name-level
    /// [`Self::cmd_sub_writes`] does not suppress a read of one
    /// ([`Self::suppresses_read`]).
    pub(super) preserved_undef: FxHashSet<(String, crate::ssa::Version)>,
    /// Loop-header phi versions whose *only* undef source is the loop's entry
    /// (zero-trip) edge — the loop body assigns the variable on every back
    /// edge, so the value is defined whenever the loop ran ≥1 time. Maps each
    /// such `(name, version)` to the loop's body-block name set.
    ///
    /// A read of the version reached *after* the loop (a block outside the
    /// set) is not read-before-set: matching C Tcl — which errors only when
    /// the iterator list / condition is actually empty at runtime, not merely
    /// when it *could* be — we assume a loop that may run does run. A read
    /// *inside* the loop body (a block in the set) still fires, because a
    /// first-iteration read before the body's assignment is a genuine error.
    /// A *provably* empty loop (`foreach x {}`, or a constant-false
    /// `while`/`for` SCCP already prunes) is excluded, so it keeps firing.
    pub(super) loop_entry_only_undef: FxHashMap<(String, crate::ssa::Version), FxHashSet<String>>,
}

impl UndefSuppression {
    /// Whether only code in another frame makes `version` of `name`.
    pub(super) fn is_made_elsewhere(&self, name: &str, version: crate::ssa::Version) -> bool {
        !self.elsewhere.is_empty() && self.elsewhere.contains_key(&(name.to_owned(), version))
    }

    /// The last version up to `version` that something in this frame made.
    pub(super) fn made_here(
        &self,
        ssa: &crate::ssa::SsaFunction,
        name: &str,
        version: crate::ssa::Version,
    ) -> crate::ssa::Version {
        let Some(symbol) = ssa.var_symbol(name) else {
            return version;
        };
        let mut version = ssa.binding_version(symbol, version);
        if self.elsewhere.is_empty() {
            return version;
        }
        let mut key = (name.to_owned(), version);
        while let Some(&prior) = self.elsewhere.get(&key) {
            version = ssa.binding_version(symbol, prior);
            key.1 = version;
        }
        version
    }

    /// True when a read of `name` is suppressed by an alias declaration or a
    /// `dict with` / `dict update` unpack.  Blanket variant: an unknown-shape
    /// dict suppresses every non-concrete name (the conservative
    /// "might-have-the-key" stance, used where no truth source can confirm
    /// the dict is empty — e.g. a `return` after a `dict with` on a param).
    pub(super) fn suppresses(&self, name: &str) -> bool {
        self.suppresses_strict(name) || self.dict_with_blanket(name)
    }

    /// [`Self::suppresses`] for a read of the version `key`, but for a link to
    /// the name ([`Self::links_to`]).
    pub(super) fn suppresses_read(&self, key: &(String, crate::ssa::Version)) -> bool {
        let (name, version) = key;
        // A dictionary that nothing set, and that no other holds as a key.
        let unset = *version == 0 && self.dict_vars.len() == 1 && self.dict_vars.contains(name);
        self.may_be_set_unseen(name)
            || (!unset && (self.dict_supplies(name) || self.dict_with_blanket(name)))
    }

    /// Whether another name of the root frame is linked to `name`.
    pub(super) fn links_to(&self, name: &str) -> bool {
        self.linked_peers
            .contains(crate::naming::normalise_var_name(name))
    }

    /// The unknown-shape `dict with` blanket of [`Self::suppresses`].
    fn dict_with_blanket(&self, name: &str) -> bool {
        self.has_dict_with && self.dict_with_any_unknown && !self.explicitly_defined.contains(name)
    }

    /// True when reading `key` at `block` is a safe *after-loop* read of a
    /// variable the loop body defines on every iteration (see
    /// [`Self::loop_entry_only_undef`]): the version is loop-entry-only-undef
    /// and `block` is outside the loop body. A read inside the loop body still
    /// fires (first-iteration undef is real).
    pub(super) fn after_loop_defined(
        &self,
        key: &(String, crate::ssa::Version),
        block: &str,
    ) -> bool {
        self.loop_entry_only_undef
            .get(key)
            .is_some_and(|body| !body.contains(block))
    }

    /// Like [`Self::suppresses`] but **without** the unknown-shape blanket —
    /// only alias tails, dict vars, and *provably-unpacked* keys suppress.
    /// Used on statement reads inside a `dict with` body, where an
    /// unknown-shape dict (e.g. an interprocedurally-empty literal
    /// SCCP cannot yet resolve) must still fire so a genuine missing-key read
    /// is not hidden.
    pub(super) fn suppresses_strict(&self, name: &str) -> bool {
        self.suppresses_unsubstituted(name)
    }

    /// Whether an `expr` argument's command substitution writes `name` at
    /// or before the read at `index` of `block` — earlier in the block, or
    /// in a block that dominates it; `index` -1 is the block's terminator.
    pub(super) fn written_by_substitution_before(
        &self,
        name: &str,
        ssa: &crate::ssa::SsaFunction,
        block: BlockId,
        index: i32,
    ) -> bool {
        self.cmd_sub_writes.get(name).is_some_and(|sites| {
            sites.iter().any(|&(site, at)| {
                if site == block {
                    usize::try_from(index).map_or(true, |index| at <= index)
                } else {
                    crate::loops::dominates(ssa, site, block)
                }
            })
        })
    }

    /// Whether a `dict with` or `dict update` that may set `name` runs before
    /// the read at `index` of `block` on every path.
    pub(super) fn written_by_dictionary_before(
        &self,
        name: &str,
        ssa: &crate::ssa::SsaFunction,
        block: BlockId,
        index: i32,
    ) -> bool {
        self.dictionary_sites_before(name, ssa, block, index)
            .next()
            .is_some()
    }

    /// The `dict with` and `dict update` that may set `name` and run before the
    /// read at `index` of `block` on every path.
    fn dictionary_sites_before<'a>(
        &'a self,
        name: &str,
        ssa: &'a crate::ssa::SsaFunction,
        block: BlockId,
        index: i32,
    ) -> impl Iterator<Item = (BlockId, usize)> + 'a {
        self.dict_with_known_keys
            .get(name)
            .into_iter()
            .flatten()
            .chain(&self.dict_with_unknown_keys)
            .copied()
            .filter(move |&site| crate::unseen_effects::site_precedes(ssa, site, (block, index)))
    }

    /// Whether `version` of `name`, read at `read`, can come from an `unset`
    /// that runs after every dictionary command that may have set the name,
    /// also from one in a nested script (`catch {unset a}`).
    pub(super) fn unset_since_dictionary(
        &self,
        fu: &crate::compilation_unit::FunctionUnit,
        read: (BlockId, i32),
        (name, version): (&str, crate::ssa::Version),
    ) -> bool {
        let ssa = &fu.ssa;
        let Some(symbol) = ssa.var_symbol(name) else {
            return false;
        };
        let written: Vec<_> = self
            .dictionary_sites_before(name, ssa, read.0, read.1)
            .collect();
        let mut seen = FxHashSet::default();
        let mut pending = vec![version];
        while let Some(version) = pending.pop() {
            let key = (name.to_owned(), self.made_here(ssa, name, version));
            if !seen.insert(key.1) {
                continue;
            }
            if let Some(phi) = self.phi_def.get(&key) {
                pending.extend(phi.incoming.values());
                continue;
            }
            pending.extend(self.may_defs.get(&key).map(|&(_, prior)| prior));
            let unset = ssa.blocks.iter().any(|(&block, body)| {
                let made = |(_, s): &(usize, &crate::ssa::SsaStatement)| {
                    s.defs.get(&symbol) == Some(&key.1)
                };
                let Some((at, statement)) = body.statements.iter().enumerate().find(made) else {
                    return false;
                };
                let in_arm = || {
                    let unbinds = fu.cfg.arm_unbinds.get(&statement.statement.span());
                    unbinds.is_some_and(|names| names.contains(name))
                };
                let index = i32::try_from(at).unwrap_or(i32::MAX);
                (self.killed.contains(&key) || in_arm())
                    && written.iter().all(|&site| {
                        crate::unseen_effects::site_precedes(ssa, site, (block, index))
                    })
            });
            if unset {
                return true;
            }
        }
        false
    }

    /// The name-level suppressions, none of them a substitution's write.
    fn suppresses_unsubstituted(&self, name: &str) -> bool {
        self.links_to(name) || self.suppresses_unlinked(name)
    }

    fn suppresses_unlinked(&self, name: &str) -> bool {
        self.may_be_set_unseen(name) || self.dict_supplies(name)
    }

    fn may_be_set_unseen(&self, name: &str) -> bool {
        self.alias_tails.contains(name)
            || self.script_concat_writes.contains(name)
            || self
                .root_frame_peers
                .contains(crate::naming::normalise_var_name(name))
    }

    fn dict_supplies(&self, name: &str) -> bool {
        self.dict_vars.contains(name)
            || (self.has_dict_with
                && !self.explicitly_defined.contains(name)
                && self.dict_with_known_keys.contains_key(name))
    }
}

/// Where W210 takes code the module cannot see to have set a name the
/// function reads: the [`Policy::Lenient`] view in the frame `initial_global`
/// names, over the blocks `considered`. At the top level any such code can set
/// a global by name; in a procedure a sourced file runs in the procedure's own
/// frame. A callee the module cannot see sets a procedure's local through
/// `upvar 1` under a name it is handed, which the per-name abstention answers
/// ([`crate::interprocedural::collect_opaque_callee_name_args`]), so its marker
/// is no site here. A name nothing in the function assigns, read after such a
/// site, is no read before it is set.
pub(super) fn w210_unseen<'a>(
    fu: &'a crate::compilation_unit::FunctionUnit,
    considered: &'a HashSet<BlockId>,
    initial_global: bool,
) -> UnseenView<'a> {
    fu.unseen_effects
        .view_in_frame(Policy::Lenient, initial_global)
        .within(considered)
}

/// Where a command substitution buried inside an `expr` argument writes: per
/// name, each `(block, statement)` that writes it. `set e [expr {[catch {…}
/// tmp] || $tmp}]` writes `tmp` during expr evaluation; the `set x [expr
/// {E}]` form lowers to `AssignExpr`, so the condition-out-var extractor
/// over its expr recovers those writes, under the analyser's own registry.
/// A branch condition's writes need no entry: the `<cond>` statement the
/// lowering places before the branch defines them in SSA. Suppress-only.
fn collect_expr_cmd_sub_writes(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    registry: &tcl_registry::CommandRegistry,
) -> FxHashMap<String, Vec<(BlockId, usize)>> {
    use crate::ir::Statement;
    let mut out: FxHashMap<String, Vec<(BlockId, usize)>> = FxHashMap::default();
    for &bn in considered {
        let Some(block) = fu.cfg.blocks.get(&bn) else {
            continue;
        };
        for (index, stmt) in block.statements.iter().enumerate() {
            if let Statement::AssignExpr { expr, .. } = stmt {
                for name in crate::ir_helpers::condition_command_out_vars(expr, registry) {
                    out.entry(name).or_default().push((bn, index));
                }
            }
        }
    }
    out
}

/// Names written by a [`tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS`]
/// command whose trailing words are all static literals.
///
/// The lowering only inlines the single-word `eval {script}` shape; a
/// multi-word `eval set l2 hello` stays a `Statement::Barrier`, so SSA sees
/// no definition of `l2` and a later `puts $l2` reads a version-0 origin.
/// Reconstructing the `Tcl_ConcatObj` join here recovers the write without
/// claiming anything the barrier does not already guarantee — name-level and
/// suppress-only, exactly like [`collect_expr_cmd_sub_writes`].
///
/// Gated on [`tcl_registry::BodyKind::Plain`], which is the registry's own
/// record of *whose frame the body runs in*.  `eval` is `Plain` — its script
/// runs in the caller's own frame, so its writes are this function's writes.
/// `uplevel`, `namespace eval`, `namespace inscope`, and `interp eval` are
/// all `Structural`: their scripts write somewhere else entirely, and
/// tclsh8.6.14/9.0.4 confirm the difference —
/// `proc p {} {uplevel 1 set x 5; puts $x}` errors `can't read "x"` because
/// the `set` landed in the *caller's* frame. Suppressing on those would hide
/// a real read-before-set.
fn collect_script_concat_writes(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    registry: &tcl_registry::CommandRegistry,
) -> FxHashSet<String> {
    use crate::ir::Statement;
    let mut out = FxHashSet::default();
    for &bn in considered {
        let Some(block) = fu.cfg.blocks.get(&bn) else {
            continue;
        };
        for stmt in &block.statements {
            let Statement::Barrier {
                command,
                args,
                tokens: Some(tokens),
                ..
            } = stmt
            else {
                continue;
            };
            let Some(spec) = registry.get(command) else {
                continue;
            };
            if !spec
                .traits
                .contains(tcl_registry::Traits::SCRIPT_CONCATENATES_ARGS)
            {
                continue;
            }
            // The script runs in this frame when the body is `Plain`
            // (`eval`), or when the frame grammar's level names the current
            // frame (`uplevel 0 set l2 hello`, #2684).
            let current_frame = spec
                .frame_effect
                .and_then(|frame| frame.current_frame_script_start(args, registry));
            let arg_strs: Vec<&str> = args.iter().map(String::as_str).collect();
            let Some(first) = current_frame.or_else(|| {
                (spec.body_kind == tcl_registry::BodyKind::Plain)
                    .then(|| {
                        registry
                            .arg_indices_for_role(command, &arg_strs, tcl_registry::ArgRole::Body)
                            .first()
                            .copied()
                    })
                    .flatten()
            }) else {
                continue;
            };
            // `argv_texts` / `argv_kinds` include the command word at index 0;
            // `args` does not, so the body index shifts by one.
            //
            // A dynamic tail declines the join, not the braced first word:
            // `eval {set l2 5} $extra` still runs `set l2 5` as written
            // (concatenation only appends after it), so its writes are
            // recovered from that word alone — mirroring the analyser's
            // `dispatch_concatenated_script` fallback.
            let script = if let Some(script) = concat_barrier_words(tokens, first + 1) {
                script
            } else {
                let (Some(text), Some(&kind)) = (
                    tokens.argv_texts.get(first + 1),
                    tokens.argv_kinds.get(first + 1),
                ) else {
                    continue;
                };
                if kind != tcl_lexer::TokenType::Str {
                    continue;
                }
                text.clone()
            };
            let mut writes = Vec::new();
            crate::ir_helpers::script_text_out_vars(&script, registry, &mut writes);
            out.extend(writes);
        }
    }
    out
}

/// The `Tcl_ConcatObj` join of a barrier call's words from `first` onwards,
/// or `None` when any of them is not statically-known script text (the real
/// script is then unknowable — see [`word_is_static_script_text`], the same
/// predicate `crate::analyser::utils::concat_script_window` applies to the
/// analyser's own token slices). This join is consumed for write-name
/// harvesting only, never for spans, so a plain text join suffices here.
fn concat_barrier_words(tokens: &crate::ir::CommandTokens, first: usize) -> Option<String> {
    let texts = tokens.argv_texts.get(first..)?;
    let kinds = tokens.argv_kinds.get(first..)?;
    if texts.len() < 2 || texts.len() != kinds.len() {
        return None;
    }
    let mut joined = String::new();
    for (text, &kind) in texts.iter().zip(kinds) {
        if !word_is_static_script_text(text, kind) {
            return None;
        }
        let trimmed = text.trim_matches(|c: char| c.is_ascii_whitespace());
        if trimmed.is_empty() {
            continue;
        }
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(trimmed);
    }
    Some(joined)
}

/// Recover a dictionary made from literal key/value pairs when the solver
/// has no constant for the constructor.
fn literal_dictionary_builder(
    value: &str,
    registry: &tcl_registry::CommandRegistry,
) -> Option<String> {
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    let (head, args) = crate::value_shapes::parse_command_substitution_with_config(value, config)?;
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let call = tcl_registry::model::resolve_call_in_context(registry, None, &head, &refs)?;
    let (fact, offset) = if let Some(sub) = call.sub {
        (sub.return_elements, 1)
    } else {
        (call.spec.return_elements, 0)
    };
    let Some(tcl_registry::ReturnElements::DictOfPairs { from }) = fact else {
        return None;
    };
    let values = refs.get(offset + usize::from(from)..)?;
    if !values.len().is_multiple_of(2) {
        return None;
    }
    let values: Vec<_> = values
        .iter()
        .map(|word| {
            if let Some(body) = tcl_syntax::word_rules::whole_braced_word(word) {
                return crate::value_transfer::recorded_word_value(body, true, &config);
            }
            let text = word
                .strip_prefix('"')
                .and_then(|body| body.strip_suffix('"'))
                .unwrap_or(word);
            crate::value_transfer::recorded_word_value(text, false, &config)
        })
        .collect::<Option<_>>()?;
    let refs: Vec<_> = values.iter().map(std::borrow::Cow::as_ref).collect();
    tcl_registry::const_fold::fold_list(&refs)
}

/// The value of the dictionary `name` as it reaches the body statement at
/// `index` of `block`: the lattice's value of the version the statement
/// reads, else that version's same-block literal definition. Nothing when
/// neither is known, since a name-level search would read through the
/// `dict unset` or `dict set` between them (#2246).
fn dictionary_value_at_body(
    fu: &crate::compilation_unit::FunctionUnit,
    (block, index): (BlockId, usize),
    name: &str,
    registry: &tcl_registry::CommandRegistry,
) -> Option<String> {
    use crate::analyses::{ConstValue, LatticeValue};
    use crate::ir::Statement;

    let symbol = fu.ssa.var_symbol(name)?;
    let body = fu.ssa.blocks.get(&block)?;
    let version = body.statements.get(index)?.uses.get(&symbol)?;
    if let Some(LatticeValue::Const(ConstValue::String(value))) =
        fu.sccp.values.get(&(symbol, *version))
    {
        return Some(value.clone());
    }
    let definition = body.statements[..index]
        .iter()
        .rev()
        .find(|stmt| stmt.defs.get(&symbol) == Some(version))?;
    match &definition.statement {
        Statement::AssignConst { value, .. } => Some(value.clone()),
        Statement::AssignValue { value, .. } => literal_dictionary_builder(value, registry),
        _ => None,
    }
}

/// The names that are given to a command that links variables: a write through
/// the link then changes the value.
pub(super) fn linked_names(
    fu: &crate::compilation_unit::FunctionUnit,
    registry: &tcl_registry::CommandRegistry,
) -> rustc_hash::FxHashSet<String> {
    use crate::ir::Statement;

    let mut names = rustc_hash::FxHashSet::default();
    for statement in fu.cfg.blocks.values().flat_map(|block| &block.statements) {
        let (Statement::Call { args, .. } | Statement::Barrier { args, .. }) = statement else {
            continue;
        };
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        let head = statement.canonical_command_or_source();
        let traits = registry.invocation_traits(head, &words, registry.own_surface_query());
        if traits.contains(tcl_registry::Traits::CREATES_SCOPE_ALIAS) {
            let given = args
                .iter()
                .map(|arg| crate::naming::normalise_var_name(arg));
            names.extend(given.map(str::to_owned));
        }
    }
    names
}

/// `dict with` / `dict update` key-aware suppression: record the dict-var
/// names and, when the dict value reaching the body is known
/// ([`dictionary_value_at_body`]), the variables the registry's plan binds
/// from it on entry — each key `dict with` finds, each `dict update`
/// variable whose key the dictionary holds. An unknown value marks the dict
/// shape unknown.
fn harvest_dict_with_suppression(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    s: &mut UndefSuppression,
    registry: &tcl_registry::CommandRegistry,
) {
    use crate::ir::Statement;
    use crate::value_transfer::{DictBinder, dict_body, dict_body_operand};
    let linked = std::cell::LazyCell::new(|| linked_names(fu, registry));
    for &bn in considered {
        let Some(block) = fu.cfg.blocks.get(&bn) else {
            continue;
        };
        for (idx, stmt) in block.statements.iter().enumerate() {
            let (Statement::Barrier { command, args, .. } | Statement::Call { command, args, .. }) =
                stmt
            else {
                continue;
            };
            // Whether the call's declared plan binds a dictionary's keys into
            // its body — asked of the registry, not of the spelling.
            let Some(dict) = dict_body_operand(registry, command, args) else {
                continue;
            };
            s.has_dict_with = true;
            let Some(dict_var) = args.get(dict) else {
                s.dict_with_any_unknown = true;
                continue;
            };
            let dvar = crate::naming::normalise_var_name(dict_var).to_string();
            if dvar.is_empty() {
                s.dict_with_any_unknown = true;
                continue;
            }
            s.dict_vars.insert(dvar.clone());
            let value = dictionary_value_at_body(fu, (bn, idx), &dvar, registry);
            // A write through a link may change the keys.
            let literal = value.as_ref().filter(|_| !linked.contains(&dvar));
            let Some(binders) =
                literal.and_then(|literal| dict_body(registry, command, args, literal))
            else {
                let binders = dict_body(registry, command, args, "").unwrap_or_default();
                // `dict update` names the variables it may set. For a linked
                // dictionary only these are uncertain.
                let mut all_named = value.is_some() && !binders.is_empty();
                for binder in &binders {
                    if let DictBinder::Variable { variable, .. } = binder
                        && let Some(word) = args.get(*variable)
                    {
                        all_named &= !word.contains(['$', '[', '\\', '(']);
                        s.dict_with_known_keys
                            .entry(crate::naming::normalise_var_name(word).to_owned())
                            .or_default()
                            .push((bn, idx));
                    }
                }
                s.dict_with_any_unknown |= !all_named;
                if binders.is_empty() {
                    s.dict_with_unknown_keys.push((bn, idx));
                }
                continue;
            };
            for binder in binders {
                match binder {
                    // `dict with`: the body binds each key the dictionary holds.
                    DictBinder::Key { name, .. } => {
                        s.dict_with_known_keys
                            .entry(name)
                            .or_default()
                            .push((bn, idx));
                    }
                    // `dict update d k1 v1 …`: `vN` is bound only when the
                    // dictionary holds `kN` (tclsh leaves it unset otherwise),
                    // so a read of it is suppressed exactly then.
                    DictBinder::Variable {
                        variable,
                        bound: true,
                        ..
                    } => {
                        let valvar = args
                            .get(variable)
                            .map_or("", |word| crate::naming::normalise_var_name(word));
                        if !valvar.is_empty() {
                            s.dict_with_known_keys
                                .entry(valvar.to_owned())
                                .or_default()
                                .push((bn, idx));
                        }
                    }
                    DictBinder::Variable { .. } => {}
                }
            }
        }
    }
}

/// Release-, dialect-, and registry-shaped inputs used while reconstructing
/// read-before-set suppression from detached expression and list text.
#[derive(Clone, Copy)]
pub(super) struct UndefSuppressionSemantics<'a> {
    pub dialect: Option<SurfaceQuery<'a>>,
    pub registry: Option<&'a tcl_registry::CommandRegistry>,
    pub rules: tcl_syntax::word_rules::WordValueRules,
    /// The module's procedures, whose transfer summaries say what a call to
    /// one does to the places it names.
    pub module: Option<&'a crate::interprocedural::ModuleProcedures<'a>>,
}

/// Names with a concrete (version > 0) statement or phi definition: a
/// `dict with` scope never suppresses these, because they are genuinely set.
fn concretely_defined(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    supp: &UndefSuppression,
) -> HashSet<String> {
    let mut names = HashSet::default();
    for block in considered.iter().filter_map(|bn| fu.ssa.blocks.get(bn)) {
        let defs = block.statements.iter().flat_map(|st| &st.defs);
        for (&name, &version) in defs.filter(|(_, version)| **version > 0) {
            if supp.is_made_elsewhere(fu.ssa.var_name(name), version) {
                continue;
            }
            names.insert(fu.ssa.var_name(name).to_owned());
        }
        for phi in block.phis.iter().filter(|phi| phi.version > 0) {
            names.insert(fu.ssa.var_name(phi.name).to_owned());
        }
    }
    names
}

/// The names that only code in another frame spells: every definition of one is
/// in `elsewhere`, and nothing else spells it.
fn spelled_only_elsewhere(
    fu: &crate::compilation_unit::FunctionUnit,
    elsewhere: &FxHashMap<(String, crate::ssa::Version), crate::ssa::Version>,
) -> HashSet<String> {
    use crate::def_use::{DefKind, UseKind};
    use crate::ssa::UseClass;
    let mut names: HashSet<String> = elsewhere.keys().map(|(name, _)| name.clone()).collect();
    if names.is_empty() {
        return names;
    }
    // An `unset a` reads `::a` too, without a word that says so.
    let spells = |site: &crate::def_use::UseSite, name: &str| {
        use crate::ir::Statement;
        let body = fu.cfg.block_id(&site.block);
        let Some(body) = body.and_then(|id| fu.ssa.blocks.get(&id)) else {
            return true;
        };
        let runs_it = |entry: &crate::ssa::SsaStatement| {
            let written = fu.cfg.elsewhere_writes.get(&entry.statement.span());
            written.is_some_and(|names| names.contains(name))
        };
        let at = usize::try_from(site.statement_index).ok();
        let Some(entry) = at.and_then(|at| body.statements.get(at)) else {
            // A condition runs its code in the statement before it.
            return match site.kind {
                UseKind::PhiIncoming => false,
                _ => site.class != UseClass::Quoted || !body.statements.last().is_some_and(runs_it),
            };
        };
        let words = match &entry.statement {
            Statement::Call { args, .. } | Statement::Barrier { args, .. } => Some(args),
            _ => None,
        };
        !runs_it(entry) && words.is_none_or(|words| words.iter().any(|word| word.contains(name)))
    };
    for (key, chain) in &fu.def_use.chains {
        let made_elsewhere =
            key.1 == 0 || chain.definition.kind == DefKind::Phi || elsewhere.contains_key(key);
        let spelled = chain.uses.iter().any(|site| spells(site, &key.0));
        if !made_elsewhere || spelled {
            names.remove(&key.0);
        }
    }
    names
}

pub(super) fn build_undef_suppression(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    initial_global: bool,
    global_aliases: &HashSet<String>,
    semantics: UndefSuppressionSemantics<'_>,
) -> UndefSuppression {
    let UndefSuppressionSemantics {
        dialect,
        registry,
        rules,
        module,
    } = semantics;
    let commands = registry.unwrap_or_else(|| tcl_registry::default_registry());
    let call_steps = call_steps(fu, considered, module, commands);
    let unseen = w210_unseen(fu, considered, initial_global);
    let mut maps = build_phi_undef_index(fu, considered, registry, &call_steps, module);
    mark_writes_a_trace_undoes(fu, (module, commands), &mut maps);
    let failed_catches = mark_failed_catches(fu, (module, commands), unseen, &mut maps);
    let UndefIndexMaps {
        phi_def,
        phi_block,
        killed,
        may_defs,
        binding_arms,
        elsewhere,
    } = maps;
    // Phi versions that can reach an undef origin on some executable path —
    // a statement read of one is read-before-set. The per-use existence
    // guard + suppression set still apply in the emitter loop.
    let undef_ctx = PhiUndefCtx {
        registry: commands,
        phi_def: &phi_def,
        phi_block: &phi_block,
        killed: &killed,
        may_defs: &may_defs,
        considered,
        executable_edges: &fu.sccp.executable_edges,
        possible_jumps: &fu.cfg.possible_jumps,
        sccp: &fu.sccp,
        initial_global,
        global_aliases,
        dialect,
        ssa: &fu.ssa,
        finally_exits: &fu.cfg.finally_exits,
        preserved: &fu.sccp.preserved,
        unseen,
    };
    let mut can_undef: FxHashSet<(String, crate::ssa::Version)> = FxHashSet::default();
    // One memo for the whole sweep and the loop-entry fixpoint below: both run
    // against `undef_ctx` unchanged, so an answer found for one key stands for
    // every other query (issue #2021 — without it the sweep re-walks every
    // path through the phi graph).
    let mut memo = PhiUndefMemo::default();
    for key in phi_def.keys().chain(may_defs.keys()) {
        if phi_can_undef(&key.0, key.1, &undef_ctx, &mut memo) {
            can_undef.insert(key.clone());
        }
    }
    // A definition its statement left untouched — a `regexp` that did not
    // match, a `scan` whose input ran out, any declared `Preserve` — holds
    // its prior version, so it is undefined exactly when that version can
    // be: a read of it is then a read before set.
    let mut preserved_undef: FxHashSet<(String, crate::ssa::Version)> = FxHashSet::default();
    for &(symbol, version) in fu.sccp.preserved.keys() {
        let name = fu.ssa.var_name(symbol);
        if phi_can_undef(name, version, &undef_ctx, &mut memo) {
            can_undef.insert((name.to_owned(), version));
            preserved_undef.insert((name.to_owned(), version));
        }
    }
    for (block, markers) in &fu.ssa.value_clobbers {
        if !considered.contains(block) {
            continue;
        }
        for versions in markers.values() {
            for (&symbol, &(_, fresh)) in versions {
                let name = fu.ssa.var_name(symbol);
                if phi_can_undef(name, fresh, &undef_ctx, &mut memo) {
                    can_undef.insert((name.to_owned(), fresh));
                }
            }
        }
    }
    let loop_entry_only_undef =
        build_loop_entry_only_undef(fu, &can_undef, &undef_ctx, rules, &mut memo);
    let (root_frame_peers, linked_peers) = crate::optimiser::store_observers::spelled_frame_peers(
        &fu.cfg,
        &fu.ssa,
        commands,
        &spelled_only_elsewhere(fu, &elsewhere),
    );
    let mut s = UndefSuppression {
        cmd_sub_writes: collect_expr_cmd_sub_writes(fu, considered, commands),
        script_concat_writes: collect_script_concat_writes(fu, considered, commands),
        root_frame_peers,
        linked_peers,
        killed,
        phi_def,
        phi_block,
        may_defs,
        binding_arms,
        elsewhere,
        failed_catches,
        can_undef,
        preserved_undef,
        loop_entry_only_undef,
        ..Default::default()
    };
    if let Some(registry) = registry {
        harvest_dict_with_suppression(fu, considered, &mut s, registry);
    }

    if s.has_dict_with {
        s.explicitly_defined = concretely_defined(fu, considered, &s);
    }

    s.alias_tails = collect_qualified_variable_alias_tails(fu, considered, commands);
    s
}

/// Add to `out` each phi that joins such a loop's exit with a
/// [possible jump](crate::cfg::Function::possible_jumps) out of it: apart from
/// that jump it holds what the exit does. So does a later phi of one in
/// `extended`, where the added ones are noted. Whether any was added.
fn extend_over_possible_jumps(
    fu: &crate::compilation_unit::FunctionUnit,
    can_undef: &FxHashSet<(String, crate::ssa::Version)>,
    ctx: &PhiUndefCtx<'_>,
    memo: &mut PhiUndefMemo,
    extended: &mut FxHashSet<(crate::ssa::Symbol, crate::ssa::Version)>,
    out: &mut FxHashMap<(String, crate::ssa::Version), FxHashSet<String>>,
) -> bool {
    if ctx.possible_jumps.is_empty() {
        return false;
    }
    let joins: FxHashSet<BlockId> = ctx.possible_jumps.iter().map(|edge| edge.1).collect();
    let mut changed = false;
    for (&join, block) in &fu.ssa.blocks {
        for phi in &block.phis {
            let carries = |&version: &crate::ssa::Version| {
                extended.contains(&(phi.name, fu.ssa.binding_version(phi.name, version)))
            };
            if !joins.contains(&join) && !phi.incoming.values().any(carries) {
                continue;
            }
            let name = fu.ssa.var_name(phi.name);
            let key = (name.to_owned(), phi.version);
            if out.contains_key(&key) || !can_undef.contains(&key) {
                continue;
            }
            let mut body = FxHashSet::default();
            let all = phi.incoming.iter().all(|(&pred, &version)| {
                if !ctx.considered.contains(&pred) || ctx.possible_jumps.contains(&(pred, join)) {
                    return true;
                }
                let binding = fu.ssa.binding_version(phi.name, version);
                if let Some(blocks) = out.get(&(name.to_owned(), binding)) {
                    body.extend(blocks.iter().cloned());
                    return true;
                }
                !phi_can_undef(name, version, ctx, memo)
            });
            if all && !body.is_empty() && !body.contains(fu.cfg.block_name(join)) {
                extended.insert((phi.name, phi.version));
                out.insert(key, body);
                changed = true;
            }
        }
    }
    changed
}

/// Build the [`UndefSuppression::loop_entry_only_undef`] map: loop-header phi
/// versions whose sole undef origin is the loop's zero-trip entry edge.
///
/// For each natural loop (built over the SCCP-executable subgraph, so a
/// provably-dead loop body never forms a loop) whose header carries a phi in
/// `can_undef`, the phi qualifies when *every* back-edge (in-loop
/// predecessor) operand is itself defined — i.e. the loop body assigns the
/// variable on each iteration and the only way the phi is undef is by skipping
/// the loop entirely. A provably-empty `foreach` (all iterator lists are
/// empty literals) is excluded: its body never runs, so tclsh always errors,
/// and the read must keep firing.
fn build_loop_entry_only_undef(
    fu: &crate::compilation_unit::FunctionUnit,
    can_undef: &FxHashSet<(String, crate::ssa::Version)>,
    ctx: &PhiUndefCtx<'_>,
    rules: tcl_syntax::word_rules::WordValueRules,
    memo: &mut PhiUndefMemo,
) -> FxHashMap<(String, crate::ssa::Version), FxHashSet<String>> {
    let mut out: FxHashMap<(String, crate::ssa::Version), FxHashSet<String>> = FxHashMap::default();
    if can_undef.is_empty() {
        return out;
    }
    let forest = crate::loops::build_loop_forest(&fu.cfg, &fu.ssa, ctx.considered);
    // Fixpoint over the loop forest so *nested* accumulators converge: an inner
    // loop whose body defines the variable is itself loop-entry-only-undef, so
    // for the enclosing loop its exit operand counts as defined (we assume both
    // loops run). Innermost loops are marked first; a pass that marks nothing
    // new terminates. Bounded by the forest size (each pass marks ≥1 phi or
    // stops), so at most `loops.len()` passes.
    let mut extended = FxHashSet::default();
    loop {
        let mut changed = false;
        for natural in &forest.loops {
            let Some(header_id) = fu.cfg.block_id(&natural.header) else {
                continue;
            };
            // A provably-empty `foreach` runs zero times: its body-assigned
            // variables are never set, so tclsh always errors — keep firing.
            if crate::loops::foreach_makes_no_pass(&fu.cfg, header_id, rules) {
                continue;
            }
            let body_blocks: FxHashSet<String> = natural.blocks.iter().cloned().collect();
            let Some(ssa_header) = fu.ssa.blocks.get(&header_id) else {
                continue;
            };
            for phi in &ssa_header.phis {
                let name = fu.ssa.var_name(phi.name).to_owned();
                let key = (name.clone(), phi.version);
                if out.contains_key(&key) || !can_undef.contains(&key) {
                    continue;
                }
                // The phi is "entry-only undef" when no *back-edge* operand can
                // be undef: a body predecessor that still merges an unset value
                // is a conditional-def-in-body case (or a break/continue before
                // the set) that tclsh can still leave unset — those keep firing.
                // An operand already proven loop-entry-only-undef (a nested
                // loop's result) counts as defined here.
                let entry_only = phi.incoming.iter().all(|(&pred, &ver_in)| {
                    // Only in-loop (back-edge) predecessors gate the verdict;
                    // the pre-header entry edge carries the zero-trip undef we
                    // assume away. Non-executable predecessors never read.
                    if !ctx.considered.contains(&pred)
                        || ctx.possible_jumps.contains(&(pred, header_id))
                    {
                        return true;
                    }
                    if !body_blocks.contains(fu.cfg.block_name(pred)) {
                        return true;
                    }
                    let binding = fu.ssa.binding_version(phi.name, ver_in);
                    if out.contains_key(&(name.clone(), binding)) {
                        return true;
                    }
                    !phi_can_undef(&name, ctx.reaching(phi.name, ver_in, pred), ctx, memo)
                });
                if entry_only {
                    out.insert(key, body_blocks.clone());
                    changed = true;
                }
            }
        }
        changed |= extend_over_possible_jumps(fu, can_undef, ctx, memo, &mut extended, &mut out);
        if !changed {
            break;
        }
    }
    // A call to code the module cannot see changes value facts without
    // introducing a new binding.
    // Carry the established after-loop binding proof through their fresh value
    // versions, just as `phi_can_undef` follows that same binding lineage.
    for (block, markers) in &fu.ssa.value_clobbers {
        if !ctx.considered.contains(block) {
            continue;
        }
        for versions in markers.values() {
            for (&symbol, &(_, fresh)) in versions {
                let binding = fu.ssa.binding_version(symbol, fresh);
                let name = fu.ssa.var_name(symbol).to_owned();
                if let Some(body) = out.get(&(name.clone(), binding)).cloned() {
                    out.insert((name, fresh), body);
                }
            }
        }
    }
    out
}

/// Local-alias tail names declared by a *qualified* `variable`
/// (`variable ns::tail` / `variable ${name}::tail`): the bare tail read
/// resolves to the namespace var, not an unset local. A declaration is one
/// whose scope-alias plan links its locals into the current namespace, and
/// its names are the words the registry gives the `VarWrite` role.
fn collect_qualified_variable_alias_tails(
    fu: &crate::compilation_unit::FunctionUnit,
    considered: &HashSet<BlockId>,
    registry: &tcl_registry::CommandRegistry,
) -> FxHashSet<String> {
    use crate::ir::Statement;
    let mut tails = FxHashSet::default();
    for &bn in considered {
        let Some(block) = fu.cfg.blocks.get(&bn) else {
            continue;
        };
        for stmt in &block.statements {
            let (Statement::Barrier { args, .. } | Statement::Call { args, .. }) = stmt else {
                continue;
            };
            let head = stmt.canonical_command_or_source();
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            if registry.alias_frame(head, &words, None)
                != Some(tcl_registry::value_transfer::AliasFrame::Namespace)
            {
                continue;
            }
            for index in
                registry.arg_indices_for_role(head, &words, tcl_registry::ArgRole::VarWrite)
            {
                let Some(text) = args.get(index) else {
                    continue;
                };
                if text.contains("::") {
                    let tail = text.rsplit("::").next().unwrap_or(text);
                    let (base, _) = crate::naming::split_array_name(tail);
                    if !base.is_empty()
                        && !base.contains('$')
                        && !base.contains('[')
                        && !base.contains('{')
                    {
                        tails.insert(crate::naming::normalise_var_name(base).to_string());
                    }
                }
            }
        }
    }
    tails
}

/// Collect every variable name defined anywhere in `cfg`.
///
/// Walks every block and pulls
/// the `defs` field off each [`crate::ir::Statement`] that has
/// one (assignments, ``incr``, ``Call`` statements with explicit
/// defs).  Used for the "did you mean…?" case-mismatch
/// suggestion in W210 / W211 / W220 messages.
pub(super) fn collect_defined_vars(cfg: &crate::cfg::Function) -> HashSet<String> {
    use crate::ir::Statement;
    let mut names: HashSet<String> = HashSet::new();
    for block in cfg.blocks.values() {
        for stmt in &block.statements {
            match stmt {
                Statement::AssignConst { name, .. }
                | Statement::AssignExpr { name, .. }
                | Statement::AssignValue { name, .. }
                | Statement::Incr { name, .. } => {
                    let normalised = crate::naming::normalise_var_name(name);
                    if !normalised.is_empty() {
                        names.insert(normalised.to_string());
                    }
                }
                Statement::Call { defs, .. } => {
                    for def in defs {
                        names.insert(def.clone());
                    }
                }
                _ => {}
            }
        }
    }
    names
}

/// Compute the set of global variable names that any procedure
/// in `cu` writes.
///
/// A global write happens when a proc either:
///
/// 1. assigns to a fully-qualified name (``::var``), or
/// 2. declares ``global var`` and then assigns to ``var`` in the
///    same proc body.
///
/// The result is the union of (1) and the intersection of
/// global aliases × locally-written names (case (2)).  Used at
/// top-level to suppress W210 for globals a helper proc may
/// populate before the top-level read.
pub(super) fn globals_written_by_procs(
    cu: &crate::compilation_unit::CompilationUnit,
    registry: &tcl_registry::CommandRegistry,
) -> HashSet<String> {
    use crate::ir::Statement;
    let mut result: HashSet<String> = HashSet::new();
    for fu in cu.procedures.values() {
        let mut global_aliases: FxHashSet<String> = FxHashSet::default();
        let mut written: FxHashSet<String> = FxHashSet::default();
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                let names: Vec<&String> = match stmt {
                    Statement::Call { args, defs, .. } => {
                        let head = stmt.canonical_command_or_source();
                        let words: Vec<&str> = args.iter().map(String::as_str).collect();
                        // `global` links its locals into the global namespace,
                        // as its scope-alias plan states.
                        if registry.alias_frame(head, &words, None)
                            == Some(tcl_registry::value_transfer::AliasFrame::Global)
                        {
                            global_aliases.extend(defs.iter().cloned());
                            continue;
                        }
                        // `unset` destroys a variable, it never assigns one, so
                        // it must not count as a write that could make a later
                        // top-level read safe. tclsh: a proc whose only touch of
                        // `::x` is `unset ::x` leaves a top-level `$x` genuinely
                        // read-before-set ("can't read \"x\": no such variable").
                        // (A scope alias — `variable`, `upvar` — only *declares*;
                        // `unset` removes.) A proc that also `set`s the global
                        // still contributes via that assignment statement.
                        if registry.invocation_traits(head, &words, None).intersects(
                            tcl_registry::Traits::CREATES_SCOPE_ALIAS
                                | tcl_registry::Traits::DESTROYS_VARIABLE,
                        ) {
                            continue;
                        }
                        defs.iter().collect()
                    }
                    Statement::AssignConst { name, .. }
                    | Statement::AssignExpr { name, .. }
                    | Statement::AssignValue { name, .. }
                    | Statement::Incr { name, .. } => vec![name],
                    _ => continue,
                };
                for name in names {
                    if let Some(bare) = name.strip_prefix("::") {
                        let bare = bare.trim_start_matches(':');
                        if !bare.is_empty() {
                            result.insert(bare.to_string());
                        }
                    } else {
                        written.insert(name.clone());
                    }
                }
            }
        }
        for n in global_aliases.intersection(&written) {
            result.insert(n.clone());
        }
    }
    result
}

/// Compute the set of global variable names that any procedure in `cu`
/// **reads**.
///
/// The read-side mirror of [`globals_written_by_procs`]: a top-level
/// assignment (`set cfg …`, which runs in the global namespace) is not a
/// dead store (W220) or unused variable (W211) when a helper proc consumes
/// it — exactly as a top-level *read* is not read-before-set (W210) when a
/// helper proc populates it.  A proc reads a global when it either:
///
/// 1. reads a fully-qualified name (`$::cfg`, `$::ns::cfg` — bare tail
///    `cfg`), which always resolves outside the proc's own frame, or
/// 2. declares `global cfg` and then reads `cfg` in the same body.
///
/// Name-level and deliberately permissive (the global namespace is shared
/// between the top-level script and every proc, so a same-named read may be
/// the consumer): the alternative is a false unused / dead-store hint on the
/// extremely common "config global set at the top, read inside procs" shape.
/// `variable` / `upvar` aliases are *not* counted — they bind the current
/// namespace / a caller frame, not the global scope, so they cannot consume
/// a global-scope top-level `set`.
pub(super) fn globals_read_by_procs(
    cu: &crate::compilation_unit::CompilationUnit,
    registry: &tcl_registry::CommandRegistry,
) -> HashSet<String> {
    use crate::ir::Statement;
    let mut result: HashSet<String> = HashSet::new();
    for fu in cu.procedures.values() {
        // Names the proc declares as global-scope aliases (`global cfg`).
        let mut global_aliases: FxHashSet<String> = FxHashSet::default();
        for block in fu.cfg.blocks.values() {
            for stmt in &block.statements {
                if let Statement::Call { args, defs, .. } = stmt
                    && registry.alias_frame(
                        stmt.canonical_command_or_source(),
                        &args.iter().map(String::as_str).collect::<Vec<_>>(),
                        None,
                    ) == Some(tcl_registry::value_transfer::AliasFrame::Global)
                {
                    for d in defs {
                        global_aliases.insert(d.clone());
                    }
                }
            }
        }
        // Names the proc reads.  The def-use chains already fold in the
        // `return $x` terminator and branch-condition reads that the raw
        // per-statement `uses` miss, so a chain carrying any use marks its
        // name as read.
        let mut read: FxHashSet<String> = FxHashSet::default();
        for (key, chain) in &fu.def_use.chains {
            if !chain.uses.is_empty() {
                read.insert(key.0.clone());
            }
        }
        // (1) A fully-qualified read always targets the global / a named
        // namespace scope. Strip only the *leading* `::` — mirroring
        // `globals_written_by_procs` above — so a truly-global read (`$::cfg`,
        // one segment once the leading `::` is gone) collapses to the bare
        // name a top-level `set cfg` produces, while a *namespaced* read
        // (`$::n::cfg`) keeps its `n::` qualification intact. Collapsing to
        // just the last segment (the tail) would conflate `::n::cfg` with an
        // unrelated bare `::cfg` of the same tail — a different storage cell —
        // and could mask a genuinely-unused top-level global that happens to
        // share a name with a namespaced variable read elsewhere.
        for name in &read {
            if let Some(bare) = name.strip_prefix("::") {
                let bare = bare.trim_start_matches(':');
                if !bare.is_empty() {
                    result.insert(bare.to_string());
                }
            }
        }
        // (2) A `global cfg` alias the body reads is a read of global `cfg`.
        for n in global_aliases.intersection(&read) {
            result.insert(n.clone());
        }
    }
    result
}
