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

//! Size search over `expr` text for the aggressive tier.
//!
//! Every node is spelled four ways: as its value or as any operand with the
//! same truth value, each plain and negated. Building all four bottom-up lets
//! a negation settle at whichever depth costs least, so De Morgan's laws,
//! comparison inversion and double negation are one search, not separate
//! rewrites. Lengths are those of the emitted text.
//!
//! Each spelling evaluates the same operands in the same order with the same
//! short-circuiting. The exception is a leading factor shared by neighbouring
//! terms (`$a&&$b||$a&&$c`), read once instead of twice, and only where
//! nothing between the two reads can run code.

use tcl_compiler::{BinOp, ExprNode, UnaryOp, parse_expr_for_profile};
use tcl_dialect::DialectProfile;
use tcl_dialect::model::Family;
use tcl_syntax::expr::ast::fixed_string_operand;
use tcl_syntax::naming::is_bare_var_name;
use tcl_syntax::number::NumberSyntax;

/// How the expression's result is consumed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Context {
    /// The value itself is observable.
    Value,
    /// Only its truth is, as in an `if` condition.
    Truth,
}

/// Nesting past which the search gives up and the text stays as written.
const MAX_SEARCH_DEPTH: tcl_core_types::RecursionLimit = tcl_core_types::RecursionLimit(128);

const TERNARY: u8 = 0;
const UNARY: u8 = 12;
const PRIMARY: u8 = 13;

/// One spelling, with the binding strength that decides its parentheses.
#[derive(Clone)]
struct Spelling {
    text: String,
    strength: u8,
}

impl Spelling {
    fn new(text: impl Into<String>, strength: u8) -> Self {
        Self {
            text: text.into(),
            strength,
        }
    }

    /// The text as an operand of an operator binding at `strength`.
    fn operand(&self, strength: u8) -> String {
        if self.strength < strength {
            format!("({})", self.text)
        } else {
            self.text.clone()
        }
    }

    fn operand_len(&self, strength: u8) -> usize {
        self.text.len() + if self.strength < strength { 2 } else { 0 }
    }

    fn not(&self) -> Self {
        Self::new(format!("!{}", self.operand(UNARY)), UNARY)
    }

    fn improve(&mut self, candidate: Self) {
        if candidate.text.len() < self.text.len() {
            *self = candidate;
        }
    }
}

/// The shortest known spellings of one node.
#[derive(Clone)]
struct Forms {
    value: Spelling,
    truth: Spelling,
    not_value: Spelling,
    not_truth: Spelling,
    /// The value is always `0` or `1`.
    boolean: bool,
    /// The truth value, for a literal.
    constant: Option<bool>,
}

impl Forms {
    /// Forms of a node whose value is spelled `value`.
    fn of(value: Spelling, boolean: bool) -> Self {
        let not = value.not();
        Self {
            truth: value.clone(),
            value,
            not_value: not.clone(),
            not_truth: not,
            boolean,
            constant: None,
        }
    }

    /// Forms of a node with a boolean value and a known complement.
    fn of_pair(plain: Spelling, negated: Spelling) -> Self {
        Self {
            value: plain.clone(),
            truth: plain,
            not_value: negated.clone(),
            not_truth: negated,
            boolean: true,
            constant: None,
        }
        .settled()
    }

    /// Let each form borrow from the others until none gets shorter.
    fn settled(mut self) -> Self {
        for _ in 0..2 {
            self.truth.improve(self.value.clone());
            self.truth.improve(self.not_truth.not());
            self.not_value.improve(self.truth.not());
            self.not_truth.improve(self.not_value.clone());
            if self.boolean {
                self.value.improve(self.not_truth.not());
            }
        }
        self
    }

    fn negated(&self) -> Self {
        let back = if self.boolean {
            self.value.clone()
        } else {
            self.not_truth.not()
        };
        Self {
            value: self.not_value.clone(),
            truth: self.not_truth.clone(),
            not_value: back,
            not_truth: self.truth.clone(),
            boolean: true,
            constant: self.constant.map(|truth| !truth),
        }
        .settled()
    }

    /// Take the other's spellings of the same node where they are shorter;
    /// `same_value` says its value matches too, not only its truth.
    fn improve(&mut self, other: &Self, same_value: bool) {
        if same_value {
            self.value.improve(other.value.clone());
        }
        self.truth.improve(other.truth.clone());
        self.not_value.improve(other.not_value.clone());
        self.not_truth.improve(other.not_truth.clone());
    }
}

/// `&&` for `and`, `||` for `or`; `None` for any other operator.
fn logical(op: BinOp) -> Option<BinOp> {
    match op {
        BinOp::And | BinOp::WordAnd => Some(BinOp::And),
        BinOp::Or | BinOp::WordOr => Some(BinOp::Or),
        _ => None,
    }
}

fn dual(op: BinOp) -> BinOp {
    if op == BinOp::And {
        BinOp::Or
    } else {
        BinOp::And
    }
}

/// The operands of a run of one logical operator, however it is grouped.
fn terms(node: &ExprNode, op: BinOp) -> Vec<&ExprNode> {
    let mut out = Vec::new();
    let mut pending = vec![node];
    while let Some(next) = pending.pop() {
        match next {
            ExprNode::Binary {
                op: inner,
                left,
                right,
            } if logical(*inner) == Some(op) => {
                pending.push(right);
                pending.push(left);
            }
            _ => out.push(next),
        }
    }
    out
}

/// The shortest `op` chain over `items`, given as (plain, negated) pairs. A
/// run of neighbours may be written `!(…)` around the dual operator.
fn chain(op: BinOp, items: &[(&Spelling, &Spelling)]) -> Spelling {
    // Reaching each item outside and inside such a group: (cost, came from a group).
    let mut steps: Vec<[(usize, bool); 2]> = Vec::with_capacity(items.len());
    let (mut outside, mut inside) = (0usize, usize::MAX / 2);
    for (plain, negated) in items {
        let open = outside + 3;
        let step = [
            (outside.min(inside), inside < outside),
            (inside.min(open), inside <= open),
        ];
        outside = step[0].0 + 2 + plain.operand_len(op.precedence());
        inside = step[1].0 + 2 + negated.operand_len(dual(op).precedence());
        steps.push(step);
    }
    let mut grouped = vec![false; items.len()];
    let mut state = inside < outside;
    for (index, step) in steps.iter().enumerate().rev() {
        grouped[index] = state;
        state = step[usize::from(state)].1;
    }

    let mut parts: Vec<String> = Vec::new();
    let mut index = 0;
    while index < items.len() {
        if !grouped[index] {
            parts.push(items[index].0.operand(op.precedence()));
            index += 1;
            continue;
        }
        let end = (index..items.len())
            .find(|&at| !grouped[at])
            .unwrap_or(items.len());
        let inner: Vec<String> = items[index..end]
            .iter()
            .map(|(_, negated)| negated.operand(dual(op).precedence()))
            .collect();
        parts.push(format!("!({})", inner.join(dual(op).as_str())));
        index = end;
    }
    let strength = if parts.len() > 1 {
        op.precedence()
    } else {
        UNARY
    };
    Spelling::new(parts.join(op.as_str()), strength)
}

fn chain_forms(op: BinOp, items: &[Forms]) -> Forms {
    let plain: Vec<_> = items.iter().map(|f| (&f.truth, &f.not_truth)).collect();
    let negated: Vec<_> = items.iter().map(|f| (&f.not_truth, &f.truth)).collect();
    Forms::of_pair(chain(op, &plain), chain(dual(op), &negated))
}

struct Search {
    /// Whether a word operator may abut a delimiter (`$a eq"b"`). True of
    /// C Tcl from 8.4 on; not measured on BIG-IP.
    tight_words: bool,
}

impl Search {
    fn forms(&self, node: &ExprNode, depth: u32) -> Option<Forms> {
        if MAX_SEARCH_DEPTH.exceeded(depth) {
            return None;
        }
        let below = depth + 1;
        Some(match node {
            ExprNode::Literal { text, .. } => literal_forms(text),
            ExprNode::String { text, .. } | ExprNode::Command { text, .. } => {
                Forms::of(Spelling::new(text, PRIMARY), false)
            }
            ExprNode::Var { text, .. } => Forms::of(Spelling::new(var_text(text), PRIMARY), false),
            ExprNode::Call { function, args, .. } => {
                let args: Option<Vec<String>> = args
                    .iter()
                    .map(|arg| Some(self.forms(arg, below)?.value.text))
                    .collect();
                let text = format!("{function}({})", args?.join(","));
                Forms::of(Spelling::new(text, PRIMARY), false)
            }
            ExprNode::Unary {
                op: UnaryOp::Not | UnaryOp::WordNot,
                operand,
            } => self.forms(operand, below)?.negated(),
            ExprNode::Unary { op, operand } => {
                let operand = self.forms(operand, below)?.value.operand(UNARY);
                Forms::of(Spelling::new(format!("{op}{operand}"), UNARY), false)
            }
            ExprNode::Binary { op, left, right } => {
                if let Some(op) = logical(*op) {
                    let items: Option<Vec<Forms>> = terms(node, op)
                        .into_iter()
                        .map(|term| self.forms(term, below))
                        .collect();
                    chain_forms(op, &items?)
                } else {
                    self.binary(*op, left, right, below)?
                }
            }
            ExprNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => ternary_forms(
                &self.forms(condition, below)?,
                &self.forms(true_branch, below)?,
                &self.forms(false_branch, below)?,
            ),
            ExprNode::CompiledWord { .. } | ExprNode::Raw { .. } => return None,
        })
    }

    fn binary(&self, op: BinOp, left: &ExprNode, right: &ExprNode, depth: u32) -> Option<Forms> {
        let strength = op.precedence();
        let (left_strength, right_strength) = if op.is_right_assoc() {
            (strength + 1, strength)
        } else {
            (strength, strength + 1)
        };
        // A string that is a number in no release makes `==` compare strings.
        let as_strings = compares_as_strings(left) || compares_as_strings(right);
        let left = self.forms(left, depth)?.value.operand(left_strength);
        let right = self.forms(right, depth)?.value.operand(right_strength);
        let spell = |op: BinOp| {
            let op = match op {
                BinOp::StrEq if as_strings => BinOp::Eq,
                BinOp::StrNe if as_strings => BinOp::Ne,
                other => other,
            };
            Spelling::new(self.join(&left, op, &right), strength)
        };
        // The ordered numeric comparisons have no complement when an operand
        // may be NaN, and nothing here can rule that out.
        let inverse = op.inverse().filter(|_| !op.inverse_needs_non_nan());
        Some(match inverse {
            Some(inverse) => Forms::of_pair(spell(op), spell(inverse)),
            None => Forms::of(spell(op), op.yields_boolean()),
        })
    }

    fn join(&self, left: &str, op: BinOp, right: &str) -> String {
        let word = op.as_str();
        if !word.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return format!("{left}{word}{right}");
        }
        let before = if self.tight_words && left.ends_with(['"', '}', ')', ']']) {
            ""
        } else {
            " "
        };
        let after = if self.tight_words && right.starts_with(['"', '{', '(', '[', '$']) {
            ""
        } else {
            " "
        };
        format!("{left}{before}{word}{after}{right}")
    }
}

fn literal_forms(text: &str) -> Forms {
    let mut forms = Forms::of(Spelling::new(text, PRIMARY), matches!(text, "0" | "1"));
    if let Some(truth) = tcl_syntax::boolean::truthiness_in_every_release(text) {
        let digit = |on: bool| Spelling::new(if on { "1" } else { "0" }, PRIMARY);
        forms.constant = Some(truth);
        forms.truth = digit(truth);
        forms.not_value = digit(!truth);
        forms.not_truth = digit(!truth);
    }
    forms
}

/// `${name}` as `$name`; inside an expression no neighbour can extend it.
fn var_text(text: &str) -> String {
    text.strip_prefix("${")
        .and_then(|rest| rest.strip_suffix('}'))
        .filter(|name| is_bare_var_name(name))
        .map_or_else(|| text.to_owned(), |name| format!("${name}"))
}

fn compares_as_strings(node: &ExprNode) -> bool {
    matches!(node, ExprNode::String { text, .. }
        if fixed_string_operand(text).is_some_and(is_never_a_number))
}

/// Whether no release reads `value` as a number.
pub(super) fn is_never_a_number(value: &str) -> bool {
    !NumberSyntax::any(|syntax| tcl_syntax::number::is_whole_number(value, syntax))
}

fn ternary_forms(condition: &Forms, yes: &Forms, no: &Forms) -> Forms {
    let select = |yes: &Spelling, no: &Spelling| {
        let spell = |test: &Spelling, first: &Spelling, second: &Spelling| {
            Spelling::new(
                format!("{}?{}:{}", test.operand(1), first.text, second.text),
                TERNARY,
            )
        };
        let mut best = spell(&condition.truth, yes, no);
        best.improve(spell(&condition.not_truth, no, yes));
        best
    };
    let digits = yes.boolean && no.boolean;
    let mut forms = Forms {
        value: select(&yes.value, &no.value),
        truth: select(&yes.truth, &no.truth),
        not_value: select(&yes.not_value, &no.not_value),
        not_truth: select(&yes.not_truth, &no.not_truth),
        boolean: digits,
        constant: None,
    }
    .settled();

    let refuted = condition.negated();
    match (yes.constant, no.constant) {
        (Some(true), Some(false)) => forms.improve(&refuted.negated(), digits),
        (Some(false), Some(true)) => forms.improve(&refuted, digits),
        _ => {}
    }
    let pair = |first: &Forms, second: &Forms| [first.clone(), second.clone()];
    if no.constant == Some(false) {
        forms.improve(&chain_forms(BinOp::And, &pair(condition, yes)), digits);
    }
    if yes.constant == Some(true) {
        forms.improve(&chain_forms(BinOp::Or, &pair(condition, no)), digits);
    }
    if yes.constant == Some(false) {
        forms.improve(&chain_forms(BinOp::And, &pair(&refuted, no)), digits);
    }
    if no.constant == Some(true) {
        forms.improve(&chain_forms(BinOp::Or, &pair(&refuted, yes)), digits);
    }
    forms.settled()
}

/// Whether evaluating `node` can run no script: its operands are literals
/// and plain variable reads.
pub(super) fn runs_no_code(node: &ExprNode) -> bool {
    match node {
        ExprNode::Literal { .. } => true,
        ExprNode::Var { text, .. } => !text.contains('['),
        ExprNode::String { text, .. } => text.starts_with('{') || !text.contains('['),
        ExprNode::Unary { operand, .. } => runs_no_code(operand),
        ExprNode::Binary { left, right, .. } => runs_no_code(left) && runs_no_code(right),
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => [condition, true_branch, false_branch]
            .into_iter()
            .all(|part| runs_no_code(part)),
        _ => false,
    }
}

fn joined(op: BinOp, nodes: Vec<ExprNode>) -> Option<ExprNode> {
    nodes.into_iter().reduce(|left, right| ExprNode::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Take leading factors shared by neighbouring terms out of every logical
/// chain: `a&&b||a&&c` is `a&&(b||c)`, and `(a||b)&&(a||c)` is `a||b&&c`.
fn factored(node: &ExprNode, depth: u32) -> ExprNode {
    if MAX_SEARCH_DEPTH.exceeded(depth) {
        return node.clone();
    }
    let below = |child: &ExprNode| Box::new(factored(child, depth + 1));
    match node {
        ExprNode::Binary { op, left, right } => {
            let Some(op) = logical(*op) else {
                return ExprNode::Binary {
                    op: *op,
                    left: below(left),
                    right: below(right),
                };
            };
            let items: Vec<ExprNode> = terms(node, op)
                .into_iter()
                .map(|term| factored(term, depth + 1))
                .collect();
            factored_chain(op, &items, depth + 1)
        }
        ExprNode::Unary { op, operand } => ExprNode::Unary {
            op: *op,
            operand: below(operand),
        },
        ExprNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => ExprNode::Ternary {
            condition: below(condition),
            true_branch: below(true_branch),
            false_branch: below(false_branch),
        },
        other => other.clone(),
    }
}

fn factored_chain(op: BinOp, items: &[ExprNode], depth: u32) -> ExprNode {
    let inner = dual(op);
    let spelled = |node: &ExprNode| tcl_compiler::expr_ast::render_expr(node);
    let factors: Vec<Vec<&ExprNode>> = items.iter().map(|item| terms(item, inner)).collect();
    let mut out: Vec<ExprNode> = Vec::new();
    let mut start = 0;
    while start < items.len() {
        let lead = &factors[start];
        let mut end = start + 1;
        let mut shared = lead.len().saturating_sub(1);
        // Every term but the last sits between two reads of the factor.
        while end < items.len() && runs_no_code(&items[end - 1]) {
            let limit = shared.min(factors[end].len() - 1);
            let common = (0..limit)
                .take_while(|&at| spelled(lead[at]) == spelled(factors[end][at]))
                .count();
            if common == 0 {
                break;
            }
            shared = common;
            end += 1;
        }
        if end - start > 1 && !MAX_SEARCH_DEPTH.exceeded(depth) {
            let rests: Vec<ExprNode> = factors[start..end]
                .iter()
                .filter_map(|list| {
                    joined(inner, list[shared..].iter().map(|&n| n.clone()).collect())
                })
                .collect();
            let mut product: Vec<ExprNode> = lead[..shared].iter().map(|&n| n.clone()).collect();
            product.push(factored_chain(op, &rests, depth + 1));
            out.extend(joined(inner, product));
        } else {
            out.extend(items[start..end].iter().cloned());
        }
        start = end;
    }
    joined(op, out).expect("a chain has at least one term")
}

/// The shortest equivalent of `text` found, or `None` when it cannot be
/// parsed or searched. May be longer than `text`; the caller compares.
pub(super) fn shortest(
    text: &str,
    context: Context,
    dialect: &'static DialectProfile,
) -> Option<String> {
    let node = parse_expr_for_profile(text, Some(dialect));
    let search = Search {
        tight_words: super::core_family(dialect) == Some(Family::Tcl),
    };
    let pick = |node: &ExprNode| {
        let forms = search.forms(node, 0)?;
        Some(match context {
            Context::Value => forms.value.text,
            Context::Truth => forms.truth.text,
        })
    };
    let mut best = pick(&node)?;
    let shared = factored(&node, 0);
    if let Some(candidate) = pick(&shared)
        && candidate.len() < best.len()
    {
        best = candidate;
    }
    let readable = !matches!(
        parse_expr_for_profile(&best, Some(dialect)),
        ExprNode::Raw { .. }
    );
    readable.then_some(best)
}
