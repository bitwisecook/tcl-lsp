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

//! Interval-driven dynamic bounds checking.
//!
//! The syntactic bounds checks (`analyser::bounds_checks`) only fire when *both*
//! the container and the index are literals.  This module covers the **dynamic**
//! cases they skip: an index that is a plain `$var` whose [`crate::intervals`]
//! range — narrowed at the use site by the range refinements in force there —
//! *proves* the access is out of range,
//! against a container length we can establish statically (a literal list /
//! `[list …]` element count, propagated per SSA version).
//!
//! It is a *consumer* of the parallel interval analysis: it never perturbs SCCP
//! or any existing diagnostic, and it only emits on the dynamic shapes the
//! syntactic check leaves silent, so the two never double-fire.
//!
//! Soundness rule: an [`Interval`] over-approximates the runtime value, so a
//! finding is reported **only** when the *whole* interval lies outside the valid
//! range — never on "might be out of range".

use std::{borrow::Cow, collections::HashMap};
use tcl_core_types::DiagCode;
use tcl_dialect::{NumberSyntax, StringCharacterModel};

use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_syntax::expr::ast::ExprNode;

use crate::analyses::LatticeValue;
use crate::cfg::{BlockId, Function as CfgFunction, Terminator};
use crate::depth_guard::MAX_EXPR_NODE_DEPTH;
use crate::intervals::{
    Interval, compute_intervals_with, constant, parse_whole_int, refine_interval,
};
use crate::ir::Statement;
use crate::sccp::SccpResult;
use crate::segmenter::segment_commands_with_offset_and_config;
use crate::ssa::{Phi, SsaFunction, Symbol, ValueKey, Version};
use crate::static_loops::{LoopState, Slot, enumerate_calls};
use crate::tcl_expr_eval::FoldPolicy;
use crate::types::TypeLattice;
use crate::value_transfer::{LatticeDriver, const_to_exact};

/// `(name, version) → Phi` index over every block, for length resolution
/// through loop-header phis.
type PhiIndex<'a> = HashMap<ValueKey, &'a Phi>;

/// `(name, version) → defining statement` index, so length resolution can see
/// what produced a version it can't read directly from the length map (a
/// length-preserving `lset` vs a length-changing `lappend`/`concat`/…).
type DefIndex<'a> = HashMap<ValueKey, &'a crate::ssa::SsaStatement>;

/// A resolved list length in the merge lattice.
///
/// The join is over phi incomings; an incoming whose length can't be positively
/// established must *poison* the merge rather than be silently ignored — see
/// [`resolve_len`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Len {
    /// A concrete, proven element count.
    Known(i64),
    /// Contributes no length constraint: a length-*preserving* back-edge whose
    /// own length is pinned on the forward path (the loop-header `lset` case).
    Neutral,
    /// The length could be anything — a length-changing or opaque def, or a
    /// caller-supplied live-in. Poisons the whole merge.
    Unknown,
}

impl Len {
    /// Lattice meet of two incoming lengths.
    fn combine(self, other: Len) -> Len {
        match (self, other) {
            (Len::Unknown, _) | (_, Len::Unknown) => Len::Unknown,
            (Len::Neutral, x) | (x, Len::Neutral) => x,
            (Len::Known(a), Len::Known(b)) => {
                if a == b {
                    Len::Known(a)
                } else {
                    Len::Unknown // genuine disagreement
                }
            }
        }
    }
}

/// If `stmt` is a length-*preserving* `lset name idx value` on `sym`, the input
/// version of `sym` it mutates in place (its length is the output's length).
///
/// Only the element-indexing form preserves length. `lset name {} value` (empty
/// index) replaces the whole list, so its length is that of `value` — not
/// preserving; it returns `None` (→ `Unknown`, sound).
fn length_preserving_lset_input(stmt: &crate::ssa::SsaStatement, sym: Symbol) -> Option<Version> {
    let Statement::Call { command, args, .. } = &stmt.statement else {
        return None;
    };
    if command != LSET || args.len() != 3 {
        return None;
    }
    let idx = args[1].trim();
    if idx.is_empty() || idx == "{}" {
        return None; // whole-list replacement — length changes
    }
    stmt.uses.get(&sym).copied()
}

/// Resolve the list length of `(name, version)` in the merge lattice.
///
/// Reads a literal-assignment length directly, follows loop-header phis, and
/// sees *through* a length-preserving `lset` to its input list. Critically, an
/// incoming that is neither a literal, a resolvable phi, nor a length-preserving
/// `lset` — a `lappend`/`linsert`/`concat`/`split` result, or a caller-supplied
/// live-in — resolves to [`Len::Unknown`] and poisons the merge. The previous
/// code ignored such an incoming on the assumption it was always an `lset`
/// result, so a length-*growing* def in the loop (`lappend l x y; lset l 5 v`)
/// left the pre-loop length trusted and fired a false W231.
fn resolve_len(
    ssa: &SsaFunction,
    name: &str,
    version: Version,
    phi_index: &PhiIndex<'_>,
    defs: &DefIndex<'_>,
    lengths: &HashMap<ValueKey, i64>,
    visited: &mut std::collections::HashSet<ValueKey>,
) -> Len {
    let Some(sym) = ssa.var_symbol(name) else {
        return Len::Unknown;
    };
    let key = (sym, version);
    if let Some(&l) = lengths.get(&key) {
        return Len::Known(l);
    }
    if !visited.insert(key) {
        // Cycle via a loop back-edge. The edge that closed the loop is resolved
        // on its forward path; revisiting it adds no new constraint.
        return Len::Neutral;
    }
    if let Some(phi) = phi_index.get(&key) {
        let mut acc = Len::Neutral;
        for &inc in phi.incoming.values() {
            acc = acc.combine(resolve_len(
                ssa, name, inc, phi_index, defs, lengths, visited,
            ));
            if acc == Len::Unknown {
                return Len::Unknown; // early poison
            }
        }
        return acc;
    }
    // Non-phi, non-literal def: only a length-preserving `lset` can be seen
    // through — resolve to the version it mutated in place. Anything else
    // (including a version-0 live-in with no def) is an unknown length.
    if let Some(stmt) = defs.get(&key)
        && let Some(input) = length_preserving_lset_input(stmt, sym)
    {
        return resolve_len(ssa, name, input, phi_index, defs, lengths, visited);
    }
    Len::Unknown
}

/// The proven list length of `(name, version)`, or `None` when it can't be
/// positively established (unknown / disagreeing).
fn resolve_list_length(
    ssa: &SsaFunction,
    name: &str,
    version: Version,
    phi_index: &PhiIndex<'_>,
    defs: &DefIndex<'_>,
    lengths: &HashMap<ValueKey, i64>,
    visited: &mut std::collections::HashSet<ValueKey>,
) -> Option<i64> {
    match resolve_len(ssa, name, version, phi_index, defs, lengths, visited) {
        Len::Known(l) => Some(l),
        Len::Neutral | Len::Unknown => None,
    }
}

const LINDEX: &str = "lindex";
const LSET: &str = "lset";
const STRING_INDEX: &str = "string index";

/// The release-dependent facts the dynamic bounds proofs read, all derived from
/// the document's dialect.
#[derive(Debug, Clone, Copy)]
pub struct BoundsRelease {
    /// The character-counting rule for `string index` lengths.
    pub characters: Option<StringCharacterModel>,
    /// The numeral grammar an index literal is read under.
    pub numbers: NumberSyntax,
    /// [`tcl_dialect::TclVersion::lset_appends_at_length_for`] for the
    /// dialect's release.
    pub lset_appends_at_length: Option<bool>,
}

impl BoundsRelease {
    pub(crate) fn string_length(self, text: &str) -> Option<i64> {
        let count = StringCharacterModel::count_for(self.characters, text)?;
        // Generic Jim covers UTF-8 builds and older byte-oriented builds.
        if matches!(self.numbers, NumberSyntax::Jim | NumberSyntax::Jim080)
            && self.characters.is_none()
            && count != text.len()
        {
            return None;
        }
        i64::try_from(count).ok()
    }
}

/// A proven out-of-range dynamic index access.
#[derive(Debug, Clone)]
pub struct BoundsFinding {
    /// Source span to anchor the diagnostic on.
    pub span: Span,
    /// `"W230"` (lindex) / `"W231"` (lset) / `"W232"` (string index).
    pub code: DiagCode,
    /// `"lindex"` / `"lset"` / `"string index"` (display).
    pub command: String,
    /// The `$var` index name (display only).
    pub index_var: String,
    /// The proven index interval.
    pub index_interval: Interval,
    /// The container length proven OOR against.
    pub length: i64,
    /// `"negative"` | `"past_end"` | `"past_append"`.
    pub reason: String,
    /// The commands in earlier words of the statement whose writes the proof
    /// reads.
    pub writers: Vec<String>,
}

/// One index access: `(command, list_arg, index_arg, is_lset)`.
#[derive(Debug, Clone)]
struct Candidate {
    command: &'static str,
    list_arg: String,
    list_value: Option<String>,
    index_arg: String,
    is_lset: bool,
}

/// The scalar variable name if `arg` is exactly `$name` / `${name}`.  Returns
/// `None` for `end`, `end-1`, `$arr(i)`, `[expr …]`, composites. The
/// reference is [`tcl_lexer::whole_var_ref`]'s under `config`.
pub(crate) fn plain_var_name(arg: &str, config: tcl_lexer::LexerConfig) -> Option<String> {
    let s = arg.trim();
    let extent = tcl_lexer::whole_var_ref(s, config)?;
    let name = extent.name_in(s);
    let plain = !name.is_empty()
        && !name
            .bytes()
            .any(|b| matches!(b, b'(' | b'[' | b'$' | b' ' | b'\t' | b')' | b']'));
    (extent.index.is_none() && plain).then(|| name.to_owned())
}

/// Element count of a static Tcl list literal, or `None` if not literal.
fn literal_list_length(text: &str, rules: tcl_syntax::word_rules::WordValueRules) -> Option<i64> {
    if text.contains('$') || text.contains('[') {
        return None;
    }
    i64::try_from(crate::tcl_expr_eval::split_tcl_list(text, rules).len()).ok()
}

/// If a value word is exactly `[list a b c]` with no substitution / expansion,
/// its element count, else `None`.
fn list_command_length(value: &str, grammar: tcl_dialect::LexerGrammar) -> Option<i64> {
    let inner = value.trim().strip_prefix('[')?.strip_suffix(']')?;
    // `{*}` argument expansion makes the element count unknown at this layer:
    // the segmenter strips the `{*}` prefix, so `[list {*}{a b}]` looks like a
    // single arg `"a b"` but expands to N elements (tclsh: `llength` == 2, not
    // 1). Bail rather than under-count and fire a false out-of-range warning.
    if inner.contains("{*}") {
        return None;
    }
    let cmds = segment_commands_with_offset_and_config(
        inner,
        0,
        tcl_lexer::LexerConfig::from_grammar(grammar),
    );
    let cmd = cmds.first()?;
    if cmds.len() != 1 || cmd.name() != "list" {
        return None;
    }
    let args = cmd.args();
    if args.iter().any(|a| a.contains('$') || a.contains('[')) {
        return None;
    }
    i64::try_from(args.len()).ok()
}

/// Length of list-valued SSA versions established from literal-list assignments.
fn list_length_map(
    ssa: &SsaFunction,
    grammar: tcl_dialect::LexerGrammar,
) -> HashMap<ValueKey, i64> {
    let rules = tcl_syntax::word_rules::WordValueRules::from_grammar(&grammar);
    let mut lengths = HashMap::new();
    for sb in ssa.blocks.values() {
        for s in &sb.statements {
            let n = match &s.statement {
                Statement::AssignConst { value, .. } => literal_list_length(value, rules),
                Statement::AssignValue { value, .. } => list_command_length(value, grammar),
                _ => None,
            };
            if let Some(n) = n {
                for (&sym, &ver) in &s.defs {
                    lengths.insert((sym, ver), n);
                }
            }
        }
    }
    lengths
}

/// Character length of string-valued SSA versions from literal assignments,
/// counted under the selected dialect's character model.
///
/// Keep only lengths the selected profile can prove, including when a
/// profile can count the same string in different units.
fn string_length_map(ssa: &SsaFunction, release: BoundsRelease) -> HashMap<ValueKey, i64> {
    let mut lengths = HashMap::new();
    for sb in ssa.blocks.values() {
        for s in &sb.statements {
            let (value, needs_backsubst) = match &s.statement {
                Statement::AssignConst { value, .. } => (value, false),
                Statement::AssignValue {
                    value,
                    value_needs_backsubst,
                    ..
                } => (value, *value_needs_backsubst),
                _ => continue,
            };
            if value.contains('$') || value.contains('[') {
                continue;
            }
            let resolved = if needs_backsubst && value.contains('\\') {
                tcl_lexer::backslash_subst(value).into_owned()
            } else {
                value.clone()
            };
            if let Some(len) = release.string_length(&resolved) {
                for (&sym, &ver) in &s.defs {
                    lengths.insert((sym, ver), len);
                }
            }
        }
    }
    lengths
}

/// Versions of each name reaching statement index `upto` within a block.  Used
/// for `lset`, whose target list is a *def* (not a use).
fn reaching_versions(
    entry: &HashMap<Symbol, Version>,
    stmts: &[crate::ssa::SsaStatement],
    upto: usize,
) -> HashMap<Symbol, Version> {
    let mut cur = entry.clone();
    for s in stmts.iter().take(upto) {
        for (&sym, &ver) in &s.defs {
            cur.insert(sym, ver);
        }
    }
    cur
}

/// Reason string if `index` is *wholly* out of range for `length`, else `None`.
/// `lindex` never reaches `length`; `lset` may, as an append, where
/// `lset_appends` says every candidate release takes it (`Some(true)`) or the
/// releases disagree (`None`).
fn classify(
    index: Interval,
    length: i64,
    is_lset: bool,
    lset_appends: Option<bool>,
) -> Option<&'static str> {
    // Provably negative: the whole interval is below 0.
    if let Some(hi) = index.hi
        && hi < 0
    {
        return Some("negative");
    }
    // Provably past the end.
    let appends = is_lset && lset_appends != Some(false);
    if let Some(lo) = index.lo
        && lo >= length + i64::from(appends)
    {
        return Some(if appends { "past_append" } else { "past_end" });
    }
    None
}

fn list_operand_value(
    text: &str,
    kind: tcl_lexer::TokenType,
    config: &tcl_lexer::LexerConfig,
) -> Option<String> {
    crate::value_transfer::recorded_word_value(text, kind == tcl_lexer::TokenType::Str, config)
        .map(Cow::into_owned)
}

/// If `text` is exactly `[lindex …]` / `[string index …]`, its candidate; else
/// `None`.  `lset` is excluded (its first arg is a var *name*).
fn parse_index_sub(text: &str, grammar: tcl_dialect::LexerGrammar) -> Option<Candidate> {
    let s = text.trim();
    let inner = s.strip_prefix('[')?.strip_suffix(']')?;
    let cmds = segment_commands_with_offset_and_config(
        inner,
        0,
        tcl_lexer::LexerConfig::from_grammar(grammar),
    );
    let cmd = cmds.first()?;
    if cmds.len() != 1 || cmd.expand_word.is_some() {
        return None;
    }
    let args = cmd.args();
    let config = tcl_lexer::LexerConfig::from_grammar(grammar);
    match cmd.name() {
        "lindex" if args.len() == 2 => Some(Candidate {
            command: LINDEX,
            list_arg: args[0].clone(),
            list_value: list_operand_value(&args[0], cmd.arg_tokens().first()?.kind, &config),
            index_arg: args[1].clone(),
            is_lset: false,
        }),
        "string" if args.len() == 3 && args[0] == "index" => Some(Candidate {
            command: STRING_INDEX,
            list_arg: args[1].clone(),
            list_value: None,
            index_arg: args[2].clone(),
            is_lset: false,
        }),
        _ => None,
    }
}

/// The whole-word `[lindex …]` / `[string index …]` substitutions among a
/// command's argument words, each with where its word starts when the words
/// are recorded: a braced word is literal text, never substituted, except one
/// of those the command `substitutes` itself ([`substituted_arguments`]).
fn argument_candidates(
    args: &[String],
    tokens: Option<&crate::ir::CommandTokens>,
    grammar: tcl_dialect::LexerGrammar,
    substitutes: &[usize],
) -> Vec<(Candidate, Option<u32>)> {
    args.iter()
        .enumerate()
        .filter(|&(index, _)| {
            substitutes.contains(&index)
                || !tokens.is_some_and(|tokens| tokens.arg_is_braced_literal(index))
        })
        .filter_map(|(index, word)| {
            let start = tokens
                .and_then(|tokens| tokens.argv.get(index + 1))
                .map(|span| span.start());
            Some((parse_index_sub(word, grammar)?, start))
        })
        .collect()
}

/// The arguments in which `command` itself runs the `[…]` and reads the
/// variables: a template (`subst {[lindex $l $i]}`) and the first expression
/// (`while {[lindex $l $i]} …`), the one that is always evaluated.
fn substituted_arguments(command: &str, args: &[String], registry: &CommandRegistry) -> Vec<usize> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let template = registry
        .substitutions_performed(command, &words)
        .filter(|kinds| kinds.commands && kinds.variables)
        .and_then(|_| args.len().checked_sub(1));
    let expression = registry
        .arg_indices_for_role(command, &words, tcl_registry::ArgRole::Expr)
        .into_iter()
        .min();
    template.into_iter().chain(expression).collect()
}

/// Index accesses embedded as `[…]` command substitutions inside an expression,
/// restricted to *guaranteed-to-evaluate* positions (short-circuit operands and
/// non-selected ternary arms are skipped).
fn index_subs_in_expr(expr: &ExprNode, grammar: tcl_dialect::LexerGrammar) -> Vec<Candidate> {
    let mut out = Vec::new();
    walk_eager(expr, &mut |e| {
        if let ExprNode::Command { text, .. } = e
            && let Some(c) = parse_index_sub(text, grammar)
        {
            out.push(c);
        }
    });
    out
}

/// Constant truthiness of a literal expression node (`Some(true/false)`), else
/// `None`.
fn const_bool(expr: &ExprNode) -> Option<bool> {
    use tcl_syntax::expr::ast::UnaryOp;
    // Fold the boolean-relevant unaries over a constant operand:
    // `+`/`-` preserve zero-ness (`-1` is
    // true, `-0` false), `!`/`not` invert it. `~` needs the integer value (a
    // bitwise-not guard is rare) so it stays conservative. Verified against
    // tclsh 8.4–9.0: `-1 && 1/0`, `!0 && 1/0` evaluate the RHS (a forced
    // arm → divide-by-zero), while `+0 && 1/0` short-circuits.
    if let ExprNode::Unary { op, operand } = expr {
        return match op {
            UnaryOp::Neg | UnaryOp::Pos => const_bool(operand),
            UnaryOp::Not | UnaryOp::WordNot => const_bool(operand).map(|b| !b),
            UnaryOp::BitNot => None,
        };
    }
    let ExprNode::Literal { text, .. } = expr else {
        return None;
    };
    let t = text.trim();
    if let Ok(n) = t.parse::<i64>() {
        return Some(n != 0);
    }
    if let Ok(f) = t.parse::<f64>() {
        return Some(f != 0.0);
    }
    match t.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => Some(true),
        "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

/// Visit `expr` and every **guaranteed-to-evaluate** sub-expression.  The
/// short-circuit operand of `&&`/`||`/`and`/`or` and the non-selected ternary
/// arm run only when forced by a *constant* guard.
fn walk_eager(expr: &ExprNode, visit: &mut impl FnMut(&ExprNode)) {
    // Public entry: the top of an expression tree is nesting depth 0; the
    // recursion cap lives in [`walk_eager_at`].
    walk_eager_at(expr, visit, 0);
}

fn walk_eager_at(expr: &ExprNode, visit: &mut impl FnMut(&ExprNode), depth: u32) {
    use tcl_syntax::expr::ast::BinOp;
    // Native-stack safety net: walks the `ExprNode` tree, one
    // native frame per level. Past the cap, stop descending — the visitor
    // simply isn't invoked on sub-expressions buried deeper than the cap
    // (a conservative under-visit only reachable past 256 levels of
    // expression nesting); never a crash.
    if MAX_EXPR_NODE_DEPTH.exceeded(depth) {
        return;
    }
    visit(expr);
    match expr {
        ExprNode::Binary { op, left, right } => {
            walk_eager_at(left, visit, depth + 1);
            let lazy = matches!(op, BinOp::And | BinOp::Or | BinOp::WordAnd | BinOp::WordOr);
            if !lazy {
                walk_eager_at(right, visit, depth + 1);
                return;
            }
            let Some(guard) = const_bool(left) else {
                return; // maybe-dead RHS — leave it skipped
            };
            let is_and = matches!(op, BinOp::And | BinOp::WordAnd);
            let forced = if is_and { guard } else { !guard };
            if forced {
                walk_eager_at(right, visit, depth + 1);
            }
        }
        ExprNode::Unary { operand, .. } => walk_eager_at(operand, visit, depth + 1),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            walk_eager_at(condition, visit, depth + 1);
            match const_bool(condition) {
                Some(true) => walk_eager_at(true_branch, visit, depth + 1),
                Some(false) => walk_eager_at(false_branch, visit, depth + 1),
                None => {}
            }
        }
        ExprNode::Call { args, .. } => {
            for a in args {
                walk_eager_at(a, visit, depth + 1);
            }
        }
        _ => {}
    }
}

/// All index accesses a statement performs, each with where the word holding
/// it starts (`None`: read at the statement's own versions).
fn statement_candidates(
    stmt: &Statement,
    grammar: tcl_dialect::LexerGrammar,
    registry: &CommandRegistry,
) -> Vec<(Candidate, Option<u32>)> {
    let mut out = Vec::new();
    match stmt {
        Statement::Call {
            command,
            args,
            tokens,
            ..
        } => {
            if command == LINDEX && args.len() == 2 {
                out.push((
                    Candidate {
                        command: LINDEX,
                        list_arg: args[0].clone(),
                        list_value: tokens.as_ref().and_then(|seen| {
                            let kind = *seen.argv_kinds.get(1)?;
                            let config = tcl_lexer::LexerConfig::from_grammar(grammar);
                            list_operand_value(&args[0], kind, &config)
                        }),
                        index_arg: args[1].clone(),
                        is_lset: false,
                    },
                    None,
                ));
            } else if command == LSET && args.len() == 3 {
                out.push((
                    Candidate {
                        command: LSET,
                        list_arg: args[0].clone(),
                        list_value: None,
                        index_arg: args[1].clone(),
                        is_lset: true,
                    },
                    None,
                ));
            }
            let substituted = substituted_arguments(command, args, registry);
            out.extend(argument_candidates(
                args,
                tokens.as_ref(),
                grammar,
                &substituted,
            ));
        }
        Statement::AssignValue { value, .. } => {
            if let Some(c) = parse_index_sub(value, grammar) {
                out.push((c, None));
            }
        }
        Statement::Barrier {
            command,
            args,
            tokens,
            ..
        } => {
            // Tokens made for a barrier with no source words mark every word
            // braced.
            let tokens = tokens.as_ref().filter(|seen| seen.synthetic.is_none());
            out.extend(
                argument_candidates(
                    args,
                    tokens,
                    grammar,
                    &substituted_arguments(command, args, registry),
                )
                .into_iter()
                .map(|(candidate, _)| (candidate, None)),
            );
        }
        Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } => {
            out.extend(
                index_subs_in_expr(expr, grammar)
                    .into_iter()
                    .map(|candidate| (candidate, None)),
            );
        }
        _ => {}
    }
    if let Statement::Return {
        expr: Some(expr), ..
    } = stmt
    {
        out.extend(
            index_subs_in_expr(expr, grammar)
                .into_iter()
                .map(|candidate| (candidate, None)),
        );
    }
    out
}

/// Cheap pre-scan: any index access with a plain `$var` index?
fn has_candidate(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    grammar: tcl_dialect::LexerGrammar,
    registry: &CommandRegistry,
) -> bool {
    for sb in ssa.blocks.values() {
        for s in &sb.statements {
            for (c, _) in statement_candidates(&s.statement, grammar, registry) {
                if plain_var_name(&c.index_arg, tcl_lexer::LexerConfig::from_grammar(grammar))
                    .is_some()
                {
                    return true;
                }
            }
        }
    }
    for block in cfg.blocks.values() {
        let mut cands: Vec<Candidate> = Vec::new();
        match &block.terminator {
            Some(Terminator::Return {
                value,
                expr,
                braced,
                ..
            }) => {
                if let Some(v) = value
                    && !braced
                    && let Some(c) = parse_index_sub(v, grammar)
                {
                    cands.push(c);
                }
                if let Some(e) = expr {
                    cands.extend(index_subs_in_expr(e, grammar));
                }
            }
            Some(Terminator::Branch { condition, .. }) => {
                cands.extend(index_subs_in_expr(condition, grammar));
            }
            _ => {}
        }
        if cands.iter().any(|c| {
            plain_var_name(&c.index_arg, tcl_lexer::LexerConfig::from_grammar(grammar)).is_some()
        }) {
            return true;
        }
    }
    false
}

/// Dynamic out-of-range findings for this function (empty if none), over
/// the solver's result `sccp` and the type lattice `types`: the lattice seeds
/// the intervals, and its range refinements narrow an index the types prove
/// an integer where it is read ([`refine_interval`]). `executable` restricts
/// to SCCP-reachable blocks.
///
/// `release` carries the dialect-derived facts a proof reads: the numeric-literal
/// grammar, which decides what an index literal in the guarded expression *is*
/// (`0755` is 493 up to 8.6 and 755 from 9.0), the character model, and whether
/// `lset` appends at a list's length — so a version-blind read can prove a range
/// that reality never has.
#[must_use]
pub fn find_interval_bounds_with<S, T>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    (sccp, types): (&SccpResult, &HashMap<ValueKey, TypeLattice, T>),
    executable: &std::collections::HashSet<BlockId, S>,
    release: BoundsRelease,
    (grammar, registry): (tcl_dialect::LexerGrammar, &CommandRegistry),
) -> Vec<BoundsFinding>
where
    S: std::hash::BuildHasher,
    T: std::hash::BuildHasher,
{
    if !has_candidate(cfg, ssa, grammar, registry) {
        return Vec::new();
    }
    let ctx = BoundsCtx {
        ssa,
        sccp,
        types,
        intervals: compute_intervals_with(
            cfg,
            ssa,
            &sccp.values,
            release.numbers,
            tcl_lexer::LexerConfig::from_grammar(grammar),
        ),
        lengths: list_length_map(ssa, grammar),
        grammar,
        release,
        str_lengths: string_length_map(ssa, release),
        phi_index: ssa
            .blocks
            .values()
            .flat_map(|sb| sb.phis.iter())
            .map(|p| ((p.name, p.version), p))
            .collect(),
        defs: ssa
            .blocks
            .values()
            .flat_map(|sb| sb.statements.iter())
            .flat_map(|s| s.defs.iter().map(move |(&sym, &ver)| ((sym, ver), s)))
            .collect(),
    };
    let mut findings = Vec::new();

    for (bid, sb) in &ssa.blocks {
        if !executable.contains(bid) {
            continue;
        }
        let bn = *bid;
        for (idx, s) in sb.statements.iter().enumerate() {
            let Some(span) = statement_span(&s.statement) else {
                continue;
            };
            let candidates = statement_candidates(&s.statement, grammar, registry);
            let host = candidates
                .iter()
                .any(|(_, start)| start.is_some())
                .then(|| statement_substitutions((cfg.blocks.get(bid), sb), (bn, idx), grammar))
                .flatten();
            for (cand, start) in candidates {
                let names = [&cand.list_arg, &cand.index_arg]
                    .map(|arg| plain_var_name(arg, tcl_lexer::LexerConfig::from_grammar(grammar)));
                let writers: Vec<_> = match (&host, start) {
                    (Some(host), Some(start)) => host
                        .calls_before(start)
                        .filter(|call| names.iter().flatten().any(|name| call.spells(name)))
                        .collect(),
                    _ => Vec::new(),
                };
                let mut written = WrittenOperands::default();
                if !writers.is_empty() {
                    let Some(left) = ctx.written_operands(&names, &writers, &s.uses, registry)
                    else {
                        continue;
                    };
                    written = left;
                }
                let versions = match (&host, start) {
                    (Some(host), Some(start)) => host.versions_at(Some(start)),
                    _ => Cow::Borrowed(&s.uses),
                };
                let site = CandidateSite {
                    bn,
                    span,
                    version_map: &versions,
                    entry_versions: &sb.entry_versions,
                    block_stmts: &sb.statements,
                    stmt_idx: idx,
                    written,
                };
                ctx.process(&cand, &site, &mut findings);
            }
        }
        // Index accesses in a `return [...]` value / branch condition: the read
        // versions are the block's exit versions; anchor on the terminator.
        let Some(block) = cfg.blocks.get(bid) else {
            continue;
        };
        ctx.process_terminator(block, sb, bn, &mut findings);
    }
    findings
}

/// The substitutions of a statement: a word reads the statement's versions
/// less the names one in an earlier word of the command may have written.
fn statement_substitutions(
    blocks: (Option<&crate::cfg::Block>, &crate::ssa::SsaBlock),
    (block, index): (BlockId, usize),
    grammar: tcl_dialect::LexerGrammar,
) -> Option<crate::value_transfer::HostSubstitutions> {
    crate::value_transfer::HostSubstitutions::of(
        blocks,
        crate::value_transfer::SubstitutionHost::Statement(crate::value_transfer::StatementId {
            block,
            index,
        }),
        tcl_lexer::LexerConfig::from_grammar(grammar),
        None,
    )
}

/// What earlier words of the same command left in the operands of an index
/// read, for each operand one of them names.
#[derive(Default)]
struct WrittenOperands {
    container: Option<String>,
    index: Option<i64>,
    /// The commands of those words.
    commands: Vec<String>,
}

/// Read-only analysis state shared by the per-candidate bounds checks,
/// borrowed for the duration of [`find_interval_bounds`].
struct BoundsCtx<'a, T> {
    ssa: &'a SsaFunction,
    /// The solver's result, whose range refinements in force at a block
    /// narrow an index read there ([`refine_interval`]).
    sccp: &'a SccpResult,
    /// The type lattice, which proves an index an integer.
    types: &'a HashMap<ValueKey, TypeLattice, T>,
    intervals: HashMap<ValueKey, Interval>,
    lengths: HashMap<ValueKey, i64>,
    str_lengths: HashMap<ValueKey, i64>,
    phi_index: PhiIndex<'a>,
    defs: DefIndex<'a>,
    release: BoundsRelease,
    /// The document dialect's lexer grammar — how a literal list word divides
    /// and where a `[…]` substitution's word boundaries fall, so a length
    /// proof matches the document's own parser.
    grammar: tcl_dialect::LexerGrammar,
}

/// The single index-access call site `process` evaluates: the versions
/// reaching it and where in the block it sits.
struct CandidateSite<'a> {
    bn: crate::cfg::BlockId,
    span: Span,
    version_map: &'a HashMap<Symbol, Version>,
    entry_versions: &'a HashMap<Symbol, Version>,
    block_stmts: &'a [crate::ssa::SsaStatement],
    stmt_idx: usize,
    written: WrittenOperands,
}

impl<T: std::hash::BuildHasher> BoundsCtx<'_, T> {
    /// What the calls `writers` leave in the container and the index `names`
    /// when they run over the values of `uses`, or `None` where that is not
    /// exact.
    fn written_operands(
        &self,
        names: &[Option<String>; 2],
        writers: &[&crate::word_subst::LiftedCall],
        uses: &HashMap<Symbol, Version>,
        registry: &CommandRegistry,
    ) -> Option<WrittenOperands> {
        let mut state = LoopState::default();
        for name in names.iter().flatten() {
            let held = self
                .ssa
                .var_symbol(name)
                .and_then(|symbol| Some((symbol, *uses.get(&symbol)?)))
                .and_then(|key| match self.sccp.values.get(&key)? {
                    LatticeValue::Const(value) => Some(const_to_exact(value)),
                    _ => None,
                });
            state.set(name.clone(), held.map_or(Slot::Scalar, Slot::Value));
        }
        let driver = LatticeDriver::over_registry(registry, FoldPolicy::from_registry(registry));
        let state = enumerate_calls(&driver, writers, state)?;
        let left = |name: &Option<String>| -> Option<Option<String>> {
            let Some(name) = name
                .as_ref()
                .filter(|name| writers.iter().any(|call| call.spells(name)))
            else {
                return Some(None);
            };
            match state.get(name)? {
                Slot::Value(value) => Some(Some(value.as_str().ok()?.to_owned())),
                _ => None,
            }
        };
        let index = match left(&names[1])? {
            Some(text) => Some(parse_whole_int(&text, self.release.numbers)?),
            None => None,
        };
        Some(WrittenOperands {
            container: left(&names[0])?,
            index,
            commands: writers.iter().map(|call| call.command.clone()).collect(),
        })
    }

    /// Resolve the list length backing `cand` at one call site, if known.
    fn length_for_list(&self, cand: &Candidate, site: &CandidateSite) -> Option<i64> {
        let ssa = self.ssa;
        let mut visited = std::collections::HashSet::new();
        if cand.is_lset {
            // `lset`'s first arg is a variable *name*, recorded as a def —
            // use the version reaching this statement.
            let lname = cand.list_arg.trim();
            if lname.contains('$') || lname.contains('[') {
                return None;
            }
            let reaching = reaching_versions(site.entry_versions, site.block_stmts, site.stmt_idx);
            let lver = *reaching.get(&ssa.var_symbol(lname)?)?;
            return resolve_list_length(
                ssa,
                lname,
                lver,
                &self.phi_index,
                &self.defs,
                &self.lengths,
                &mut visited,
            );
        }
        // A *value* arg: a cooked literal list, or a reference to a list.
        if let Some(value) = &cand.list_value {
            let rules = tcl_syntax::word_rules::WordValueRules::from_grammar(&self.grammar);
            return i64::try_from(rules.split_list(value).ok()?.len()).ok();
        }
        if !cand.list_arg.contains('\\')
            && let Some(lit) = literal_list_length(
                &cand.list_arg,
                tcl_syntax::word_rules::WordValueRules::from_grammar(&self.grammar),
            )
        {
            return Some(lit);
        }
        let list_name = plain_var_name(
            &cand.list_arg,
            tcl_lexer::LexerConfig::from_grammar(self.grammar),
        )?;
        let list_version = *site.version_map.get(&ssa.var_symbol(&list_name)?)?;
        resolve_list_length(
            ssa,
            &list_name,
            list_version,
            &self.phi_index,
            &self.defs,
            &self.lengths,
            &mut visited,
        )
    }

    /// Evaluate one candidate index access; push a finding when the index
    /// interval is provably out of range for the resolved length.
    fn process(&self, cand: &Candidate, site: &CandidateSite, findings: &mut Vec<BoundsFinding>) {
        let ssa = self.ssa;
        let Some(index_var) = plain_var_name(
            &cand.index_arg,
            tcl_lexer::LexerConfig::from_grammar(self.grammar),
        ) else {
            return;
        };
        let length = if let Some(text) = &site.written.container {
            if cand.command == STRING_INDEX {
                self.release.string_length(text)
            } else {
                literal_list_length(
                    text,
                    tcl_syntax::word_rules::WordValueRules::from_grammar(&self.grammar),
                )
            }
        } else if cand.command == STRING_INDEX {
            let str_var = plain_var_name(
                &cand.list_arg,
                tcl_lexer::LexerConfig::from_grammar(self.grammar),
            );
            str_var.and_then(|sv| {
                ssa.var_symbol(&sv)
                    .and_then(|str_sym| site.version_map.get(&str_sym).map(|&v| (str_sym, v)))
                    .and_then(|(str_sym, v)| self.str_lengths.get(&(str_sym, v)).copied())
            })
        } else {
            self.length_for_list(cand, site)
        };
        let Some(length) = length else {
            return;
        };
        let iv = if let Some(index) = site.written.index {
            constant(index)
        } else {
            let Some(&index_version) = ssa
                .var_symbol(&index_var)
                .and_then(|symbol| site.version_map.get(&symbol))
                .filter(|&&version| version != 0)
            else {
                return;
            };
            refine_interval(
                &self.intervals,
                ssa,
                (self.sccp, self.types),
                site.bn,
                &index_var,
                index_version,
            )
        };
        if iv.is_top() || iv.is_bottom() {
            return;
        }
        let Some(reason) = classify(
            iv,
            length,
            cand.is_lset,
            self.release.lset_appends_at_length,
        ) else {
            return;
        };
        let code = if cand.is_lset {
            DiagCode::W231
        } else if cand.command == STRING_INDEX {
            DiagCode::W232
        } else {
            DiagCode::W230
        };
        findings.push(BoundsFinding {
            span: site.span,
            code,
            command: cand.command.to_owned(),
            index_var,
            index_interval: iv,
            length,
            reason: reason.to_owned(),
            writers: site.written.commands.clone(),
        });
    }

    /// Index accesses in a `return [...]` value / branch condition: the read
    /// versions are the block's exit versions; anchor on the terminator.
    fn process_terminator(
        &self,
        block: &crate::cfg::Block,
        sb: &crate::ssa::SsaBlock,
        bn: crate::cfg::BlockId,
        findings: &mut Vec<BoundsFinding>,
    ) {
        let exit_site = |span: Span| CandidateSite {
            bn,
            span,
            version_map: &sb.exit_versions,
            entry_versions: &sb.exit_versions,
            block_stmts: &sb.statements,
            stmt_idx: sb.statements.len(),
            written: WrittenOperands::default(),
        };
        match &block.terminator {
            Some(Terminator::Return {
                value,
                expr,
                span,
                braced,
                ..
            }) => {
                let Some(span) = span else { return };
                if let Some(v) = value
                    && !braced
                    && let Some(cand) = parse_index_sub(v, self.grammar)
                {
                    self.process(&cand, &exit_site(*span), findings);
                }
                if let Some(e) = expr {
                    for cand in index_subs_in_expr(e, self.grammar) {
                        self.process(&cand, &exit_site(*span), findings);
                    }
                }
            }
            Some(Terminator::Branch {
                condition, span, ..
            }) => {
                let Some(span) = span else { return };
                for cand in index_subs_in_expr(condition, self.grammar) {
                    self.process(&cand, &exit_site(*span), findings);
                }
            }
            _ => {}
        }
    }
}

/// A divide-by-zero finding: a `/` or `%` whose divisor is provably the
/// single point `[0, 0]` on the always-evaluated spine of an executable
/// expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DivZeroFinding {
    /// Source span of the enclosing statement / terminator.
    pub span: Span,
    /// The offending operator: `"/"` (divide) or `"%"` (modulo).
    pub op: &'static str,
}

/// The expression a flat IR statement evaluates, if any.
fn statement_expr(stmt: &Statement) -> Option<&ExprNode> {
    match stmt {
        Statement::AssignExpr { expr, .. } | Statement::ExprEval { expr, .. } => Some(expr),
        Statement::Return { expr, .. } => expr.as_ref(),
        _ => None,
    }
}

/// Does `expr` contain a `/` or `%` operator anywhere (eager or not)?
/// Cheap pre-scan helper.
fn expr_has_divisor(expr: &ExprNode) -> bool {
    use tcl_syntax::expr::ast::BinOp;
    let mut found = false;
    walk_eager(expr, &mut |e| {
        if let ExprNode::Binary { op, .. } = e
            && matches!(op, BinOp::Div | BinOp::Mod)
        {
            found = true;
        }
    });
    found
}

/// Push a [`DivZeroFinding`] for each unconditionally-evaluated `/` / `%`
/// whose divisor abstract-evaluates to exactly `[0, 0]`. Short-circuited
/// `&&`/`||` operands and dead ternary arms are skipped by [`walk_eager`],
/// so a guarded `1/$d` never yields a finding. Only owned `Copy`/`'static`
/// data escapes the walk closure.
fn collect_divzero(
    expr: &ExprNode,
    span: Span,
    env: &HashMap<String, Interval>,
    numbers: NumberSyntax,
    out: &mut Vec<DivZeroFinding>,
) {
    use tcl_syntax::expr::ast::BinOp;
    walk_eager(expr, &mut |e| {
        if let ExprNode::Binary { op, right, .. } = e {
            let op = match op {
                BinOp::Div => "/",
                BinOp::Mod => "%",
                _ => return,
            };
            let iv = crate::intervals::eval_expr(right, env, numbers);
            if iv.lo == Some(0) && iv.hi == Some(0) {
                out.push(DivZeroFinding { span, op });
            }
        }
    });
}

/// Cheap pre-scan: does any reachable expression contain a `/` or `%`?
fn has_division(cfg: &CfgFunction, ssa: &SsaFunction) -> bool {
    for sb in ssa.blocks.values() {
        for s in &sb.statements {
            if statement_expr(&s.statement).is_some_and(expr_has_divisor) {
                return true;
            }
        }
    }
    for block in cfg.blocks.values() {
        let has = match &block.terminator {
            Some(Terminator::Branch { condition, .. }) => expr_has_divisor(condition),
            Some(Terminator::Return { expr: Some(e), .. }) => expr_has_divisor(e),
            _ => false,
        };
        if has {
            return true;
        }
    }
    false
}

/// Divisions / modulo whose divisor is provably `[0, 0]` (a runtime error).
///
/// Sound: the divisor's interval (narrowed at the use site by the range
/// refinements of the solver's result `sccp` in force there, for a divisor
/// the type lattice `types` proves an integer) must be
/// exactly `[0, 0]`, and the block must be SCCP-executable. Shares the same
/// interval machinery (`compute_intervals_with` / `refine_interval` /
/// `eval_expr`) as [`find_interval_bounds_with`], including its `numbers`
/// numeral grammar — a divisor literal is read for the target release, so a
/// spelling that is not a numeral there (`0o0` under 8.4) proves nothing.
/// Findings are returned in source-span order for deterministic output.
#[must_use]
pub fn find_divide_by_zero_with<S, T>(
    cfg: &CfgFunction,
    ssa: &SsaFunction,
    (sccp, types): (&SccpResult, &HashMap<ValueKey, TypeLattice, T>),
    executable: &std::collections::HashSet<BlockId, S>,
    (numbers, config): (NumberSyntax, tcl_lexer::LexerConfig),
) -> Vec<DivZeroFinding>
where
    S: std::hash::BuildHasher,
    T: std::hash::BuildHasher,
{
    if !has_division(cfg, ssa) {
        return Vec::new();
    }
    let intervals = compute_intervals_with(cfg, ssa, &sccp.values, numbers, config);

    let env_for =
        |uses: &HashMap<Symbol, Version>, bn: crate::cfg::BlockId| -> HashMap<String, Interval> {
            uses.iter()
                .filter(|&(_, &ver)| ver > 0)
                .map(|(&sym, &ver)| {
                    let name = ssa.var_name(sym);
                    (
                        name.to_owned(),
                        refine_interval(&intervals, ssa, (sccp, types), bn, name, ver),
                    )
                })
                .collect()
        };

    let mut findings: Vec<DivZeroFinding> = Vec::new();
    for (bid, sb) in &ssa.blocks {
        if !executable.contains(bid) {
            continue;
        }
        let bn = *bid;
        for s in &sb.statements {
            if let Some(expr) = statement_expr(&s.statement) {
                let span = statement_span(&s.statement).unwrap_or_else(|| Span::new(0, 0));
                collect_divzero(expr, span, &env_for(&s.uses, bn), numbers, &mut findings);
            }
        }
        let Some(block) = cfg.blocks.get(bid) else {
            continue;
        };
        match &block.terminator {
            Some(Terminator::Branch {
                condition,
                span: Some(span),
                ..
            }) => collect_divzero(
                condition,
                *span,
                &env_for(&sb.exit_versions, bn),
                numbers,
                &mut findings,
            ),
            Some(Terminator::Return {
                expr: Some(e),
                span: Some(span),
                ..
            }) => collect_divzero(
                e,
                *span,
                &env_for(&sb.exit_versions, bn),
                numbers,
                &mut findings,
            ),
            _ => {}
        }
    }
    // Deterministic, source-order output (HashMap block iteration is not).
    findings.sort_by_key(|f| (f.span.start(), f.span.end(), f.op));
    findings
}

/// The source span of an IR statement, for anchoring a finding.  Only the flat
/// statement shapes that appear in CFG-lowered SSA blocks carry an index access;
/// structured statements (`If`/`For`/…) are gone by this point, so they need no
/// span here.
fn statement_span(stmt: &Statement) -> Option<Span> {
    match stmt {
        Statement::AssignConst { span, .. }
        | Statement::AssignExpr { span, .. }
        | Statement::AssignValue { span, .. }
        | Statement::Incr { span, .. }
        | Statement::ExprEval { span, .. }
        | Statement::Call { span, .. }
        | Statement::Return { span, .. }
        | Statement::Barrier { span, .. } => Some(*span),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::analyser::Analyser;

    /// Only a word that is one whole reference names a variable: `${a}x${b}`
    /// is two references and text, `$i:j` reads `i` then `:j` (a lone `:`
    /// ends a bare name, Tcl 8.4.20 through 9.1.0).
    #[test]
    fn plain_var_name_takes_one_whole_reference() {
        use super::plain_var_name;
        assert_eq!(
            plain_var_name(" $i ", tcl_lexer::LexerConfig::default()),
            Some("i".to_owned())
        );
        assert_eq!(
            plain_var_name("${i}", tcl_lexer::LexerConfig::default()),
            Some("i".to_owned())
        );
        assert_eq!(
            plain_var_name("${a}x${b}", tcl_lexer::LexerConfig::default()),
            None
        );
        assert_eq!(
            plain_var_name("$i:j", tcl_lexer::LexerConfig::default()),
            None
        );
        assert_eq!(
            plain_var_name("$a(i)", tcl_lexer::LexerConfig::default()),
            None
        );
    }

    /// The name is read under the document's grammar: `$iŁ` names `iŁ` in
    /// Tcl 8.4.20 and `i` then text in 8.5–9.1; `${i{j}}` names `i{j}` in
    /// 9.0–9.1 and `i{j` then text `}` in 8.4.20–8.6.
    #[test]
    fn plain_var_name_follows_the_dialect_grammar() {
        use super::plain_var_name;
        let tcl84 = tcl_lexer::LexerConfig {
            var_syntax: tcl_dialect::VarSyntax::Tcl84,
            braced_var: tcl_dialect::BracedVarStyle::FirstClose,
            ..tcl_lexer::LexerConfig::default()
        };
        let tcl9 = tcl_lexer::LexerConfig::default();
        assert_eq!(plain_var_name("$iŁ", tcl84), Some("iŁ".to_owned()));
        assert_eq!(plain_var_name("$iŁ", tcl9), None);
        assert_eq!(plain_var_name("${i{j}}", tcl84), None);
        assert_eq!(plain_var_name("${i{j}}", tcl9), Some("i{j}".to_owned()));
    }

    /// `walk_eager` recurses once per
    /// `ExprNode` level, so it needs a depth cap. A tree built
    /// directly is unbounded (the Pratt parser caps its own output at 256)
    /// and empirically overflowed the native stack (SIGABRT) in the low
    /// thousands of levels on a 2 MiB thread. 3000 is past that crash range
    /// and past `MAX_EXPR_NODE_DEPTH` (256); the assertion is that it returns
    /// at all.
    #[test]
    fn deeply_nested_walk_eager_survives() {
        use crate::expr_ast::{ExprNode, UnaryOp};
        let mut node = ExprNode::Literal {
            text: "1".into(),
            start: 0,
            end: 1,
        };
        for _ in 0..3000 {
            node = ExprNode::Unary {
                op: UnaryOp::Neg,
                operand: Box::new(node),
            };
        }
        let mut count = 0usize;
        super::walk_eager(&node, &mut |_| count += 1);
        // The visitor ran without overflowing the native stack; it stops
        // descending at the cap, so it visits at most ~257 nodes here.
        assert!(count >= 1);
    }

    /// The `op` of every W233 divide-by-zero finding for `src`'s top level.
    fn divzero(src: &str) -> Vec<&'static str> {
        use crate::compilation_unit::CompilationUnit;
        use tcl_registry::CommandRegistry;
        let registry = CommandRegistry::build_default();
        let cu = CompilationUnit::build_for(src, &registry, false);
        let fu = &cu.top_level;
        super::find_divide_by_zero_with(
            &fu.cfg,
            &fu.ssa,
            (&fu.sccp, &fu.types),
            &fu.sccp.executable_blocks,
            (
                tcl_dialect::NumberSyntax::default(),
                tcl_lexer::LexerConfig::default(),
            ),
        )
        .iter()
        .map(|d| d.op)
        .collect()
    }

    #[test]
    fn provably_zero_divisor_fires_w233() {
        // `$d` is the SCCP/interval constant 0 → `1 / $d` is a runtime error.
        assert_eq!(divzero("set d 0\nset x [expr {1 / $d}]"), vec!["/"]);
        assert_eq!(divzero("set d 0\nexpr {1 / $d}"), vec!["/"]);
        assert_eq!(divzero("set d 0\nexpr {5 % $d}"), vec!["%"]);
    }

    #[test]
    fn nonzero_or_guarded_divisor_is_clean() {
        // A non-zero divisor: no finding.
        assert!(divzero("set d 3\nset x [expr {1 / $d}]").is_empty());
        // Guarded by `$d != 0`: SCCP marks the division block unreachable.
        assert!(divzero("set d 0\nif {$d != 0} { expr {1 / $d} }").is_empty());
        // No division at all.
        assert!(divzero("set x 1\nset y 2").is_empty());
    }

    fn bounds(src: &str) -> Vec<(String, String)> {
        bounds_for(src, "tcl8.6")
    }

    fn bounds_for(src: &str, dialect: &str) -> Vec<(String, String)> {
        let mut a = Analyser::new();
        a.analyse(src, dialect)
            .diagnostics
            .iter()
            .filter(|d| matches!(d.code.as_str(), "W230" | "W231" | "W232"))
            .map(|d| (d.code.to_string(), d.message.clone()))
            .collect()
    }

    /// The index `$j` is the list's length: an append from 8.6, a raise on
    /// tclsh 8.4.20 and 8.5.19; a document naming no release is not told.
    #[test]
    fn lset_index_at_the_length_follows_the_release() {
        let src = "proc f {v} { set l {a b c}\n set j 3\n lset l $j $v }";
        for dialect in ["tcl8.4", "tcl8.5"] {
            let v = bounds_for(src, dialect);
            assert_eq!(v.len(), 1, "{dialect}: {v:?}");
            assert_eq!(v[0].0, "W231");
            assert!(v[0].1.contains("past the end (3)"), "{v:?}");
        }
        for dialect in ["tcl8.6", "tcl9.0", "tcl9.1", "tcl"] {
            assert!(bounds_for(src, dialect).is_empty(), "{dialect}");
        }
        let past = "proc f {v} { set l {a b c}\n set j 4\n lset l $j $v }";
        for dialect in ["tcl8.4", "tcl8.6", "tcl"] {
            assert_eq!(bounds_for(past, dialect).len(), 1, "{dialect}");
        }
    }

    #[test]
    fn lset_loop_counter_past_append_fires_w231() {
        // `$j ∈ [4, 8]` against a length-3 list — the interval domain proves
        // every iteration is past the append slot.  The list length is
        // recovered through the loop-header phi `lset` induces.
        let v = bounds(
            "proc f {v} {\n    set l {a b c}\n    for {set j 4} {$j < 9} {incr j} { lset l $j $v }\n}\n",
        );
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].0, "W231");
        assert!(v[0].1.contains("$j"), "{v:?}");
    }

    #[test]
    fn string_index_const_var_past_end_fires_w232() {
        // `$i` is the SCCP constant 10 against a 5-char string — past end.
        assert_eq!(
            bounds("proc f {} {\n    set s \"hello\"\n    set i 10\n    return [string index $s $i]\n}\n")
                .iter()
                .map(|(c, _)| c.clone())
                .collect::<Vec<_>>(),
            vec!["W232"]
        );
        // `$i == length` is also out of range for `string index`.
        assert_eq!(
            bounds("proc f {} { set s \"hello\"\n set i 5\n return [string index $s $i] }").len(),
            1
        );
    }

    #[test]
    fn dynamic_bounds_silent_when_not_provable() {
        // In-range index — no diagnostic.
        assert!(
            bounds("proc f {} { set s \"hello\"\n set i 2\n return [string index $s $i] }")
                .is_empty()
        );
        // Unknown string + unknown index (both params) — not provable.
        assert!(bounds("proc f {s i} { return [string index $s $i] }").is_empty());
        // The legal append slot (`index == length`) for `lset` is silent.
        assert!(bounds("proc f {v} { set l {a b c}\n set j 3\n lset l $j $v }").is_empty());
    }

    #[test]
    fn lset_preserves_length_through_linear_chain_fires_w231() {
        // (precision gain): a length-preserving `lset` is now
        // seen through to its input, so the length survives a linear `lset`
        // chain. `lset l 99` on the (still length-3) list is a real Tcl error
        // ("list index out of range") — W231 correctly fires.
        let v = bounds("proc f {v w} { set l {a b c}\n lset l 0 $v\n set j 99\n lset l $j $w }");
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(v[0].0, "W231");
    }

    #[test]
    fn lset_after_length_growing_op_is_silent() {
        // (false-positive fix): a length-*growing* def
        // (`lappend`) in the loop body makes the list length unknown at the
        // `lset`, so no bound can be proven. The pre-loop length of 3 must NOT
        // be trusted — `lset l 5` is the legal append slot after two lappends.
        assert!(
            bounds(
                "proc f {v} { set l {a b c}\n foreach i {1} { lappend l x y\n lset l 5 $v }\n}",
            )
            .is_empty(),
            "a length-growing op in the loop must poison the length, not trust the pre-loop value",
        );
        // `concat`/reassignment in the loop is equally opaque — no false W231.
        assert!(
            bounds(
                "proc f {v} { set l {a b c}\n foreach i {1} { set l [concat $l x y z]\n lset l 5 $v }\n}",
            )
            .is_empty(),
        );
    }

    /// #2954 C154 and C155: tclsh prints the braced text, and `0 a` for the
    /// write, so neither statement reads `$l` at index 5. A braced word
    /// performs no substitution, and a write in an earlier word of the same
    /// command lands before a later word's `[lindex]` runs. The whole-word
    /// read, a write after it and a `foreach` list word are the controls; a
    /// literal list in the substitution is read cooked (`b`, in range).
    #[test]
    fn a_braced_word_or_an_earlier_words_write_is_no_index_read_2954() {
        let v = bounds("set i 1\nputs [lindex {a b c} $i]\nputs [lindex \"a b c\" $i]\n");
        assert!(v.is_empty(), "{v:?}");
        for head in [
            "set l {a b c}\nfor {set i 0} {$i < 5} {incr i} {}\n",
            "set l {a b c}\nset i 5\n",
        ] {
            for tail in [
                "puts {[lindex $l $i]}\n",
                "lappend out [set i 0] [lindex $l $i]\n",
                "puts [set i 0][lindex $l $i]\n",
            ] {
                let v = bounds(&format!("{head}{tail}"));
                assert!(v.is_empty(), "{tail}: {v:?}");
            }
            for tail in [
                "puts [lindex $l $i]\n",
                "lappend out [lindex $l $i] [set i 0]\n",
                "foreach x [lindex $l $i] {puts $x}\n",
            ] {
                let v = bounds(&format!("{head}{tail}"));
                assert_eq!(v.len(), 1, "{tail}: {v:?}");
                assert_eq!(v[0].0, "W230");
            }
        }
    }

    /// #3172: a braced `return` or `tailcall` argument is text; the bare
    /// word is the control.
    #[test]
    fn a_braced_return_argument_is_no_index_read_3172() {
        for head in ["return", "return -code ok", "tailcall puts"] {
            let read = |word: &str| {
                bounds(&format!(
                    "proc q {{}} {{\n set l {{a b c}}\n set i 5\n {head} {word}\n}}\n"
                ))
                .len()
            };
            assert_eq!(read("{[lindex $l $i]}"), 0, "{head}");
            assert_eq!(read("[lindex $l $i]"), 1, "{head}");
        }
    }

    /// #3171: an earlier word that stores a constant index, and a template
    /// that `subst` reads; the index in range is the control.
    #[test]
    fn a_stored_index_and_a_template_are_index_reads_3171() {
        let read =
            |i: u8, tail: &str| bounds(&format!("set l {{a b c}}\nset i {i}\n{tail}\n")).len();
        assert_eq!(read(1, "list [set i 5] [lindex $l $i]"), 1);
        assert_eq!(read(5, "list [set i 1] [lindex $l $i]"), 0);
        assert_eq!(read(1, "list [set i $argc] [lindex $l $i]"), 0);
        for (i, word, expected) in [
            (1, "[incr i 4]", 1),
            (1, "[incr i]", 0),
            (5, "[append i 0]", 1),
            (1, "[append i 0]", 1),
            (1, "[scan 5 %d i]", 1),
            (5, "[scan 1 %d i]", 0),
            (5, "[scan x %d i]", 1),
            (1, "[lassign {5} i]", 1),
            (5, "[lassign {1 5} i]", 0),
            (5, "[lappend l d e]", 1),
            (5, "[lappend l d e f]", 0),
            (5, "[lappend l $argc e f]", 0),
            (1, "[set l {}]", 1),
            (1, "[set l {a b}]", 0),
            (1, "[set i 9] [set i 2]", 0),
            (1, "[set i 2] [set i 9]", 1),
            (1, "[set l {}] [incr i]", 1),
            (1, "[incr i nine]", 0),
            (1, "[incr i $argc]", 0),
        ] {
            let tail = format!("list {word} [lindex $l $i]");
            assert_eq!(read(i, &tail), expected, "{i} {word}");
        }
        assert_eq!(read(1, "set i 9; subst {[lindex $l $i]}"), 1);
        assert_eq!(read(5, "subst {[lindex $l $i]}"), 1);
        assert_eq!(read(1, "subst {[lindex $l $i]}"), 0);
        assert_eq!(read(5, "subst -nocommands {[lindex $l $i]}"), 0);
        assert_eq!(read(5, "puts {[lindex $l $i]}"), 0);
    }

    /// #3173: an earlier word may write the index through a script or a
    /// name; one that only reads it is the control.
    #[test]
    fn an_earlier_words_nested_write_is_seen_3173() {
        let read = |word: &str| {
            bounds(&format!(
                "set l {{a b c}}\nset i 5\nputs [list {word} [lindex $l $i]]\n\
                 lappend out {word} [lindex $l $i]\n"
            ))
            .len()
        };
        for word in [
            "[eval {set i 0}]",
            "[if {1} {set i 0}]",
            "[uplevel 0 {set i 0}]",
            "[subst {[set i 0]}]",
            "[foreach i {0} {}]",
        ] {
            assert_eq!(read(word), 0, "{word}");
        }
        assert_eq!(read("[string length $i]"), 2);
    }
}
