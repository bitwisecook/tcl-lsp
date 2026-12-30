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

//! Read-only queries over the engine's parsed tree. These queries describe
//! pattern structure without executing the matcher.

use crate::ast::{CharSet, ClassKind, Node};
use crate::defs::{DUPINF, REG_ICASE, REG_NLANCH};
use crate::{Info, InfoFlag, Span, SyntaxFeature};

pub use crate::ast::Anchor;

/// The parser token that produced one consuming atom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtomKind {
    /// A literal character, including a decoded ARE escape.
    Literal(u32),
    Wildcard,
    BracketExpression,
    Shorthand,
}

/// One literal member of a bracket expression, in source order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BracketLiteralMember {
    /// The decoded regex input unit.
    pub character: u32,
    /// Span in regex input units, including the full escape when present.
    pub span: Span,
}

#[derive(Debug)]
pub(crate) struct LocatedAtom {
    pub(crate) kind: AtomKind,
    pub(crate) span: Span,
    pub(crate) bracket_literals: Option<Box<[BracketLiteralMember]>>,
}

/// Parsed editor construct with its exact span in regex input units.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EditorComponent {
    pub kind: EditorComponentKind,
    pub span: Span,
}

/// Structural syntax useful for editor highlighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorComponentKind {
    Group,
    CharacterClass,
    Quantifier,
    Anchor,
    Escape,
    Backreference,
    Alternation,
    Wildcard,
}

#[derive(Default)]
pub(crate) struct Inspection {
    pub(crate) collect_bracket_literals: bool,
    pub(crate) atoms: Vec<LocatedAtom>,
    pub(crate) features: Vec<SyntaxFeature>,
    pub(crate) empty_alternatives: Vec<Span>,
    pub(crate) editor_components: Vec<EditorComponent>,
}

/// Effective repetition bounds. An absent maximum means unbounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Repetition {
    pub min: u32,
    pub max: Option<u32>,
}

impl Repetition {
    pub const ONCE: Self = Self {
        min: 1,
        max: Some(1),
    };

    fn parsed(min: i32, max: i32) -> Self {
        Self {
            min: min as u32,
            max: (max != DUPINF).then_some(max as u32),
        }
    }
}

/// A consuming term of a linear pattern, with the atom's original source span.
#[derive(Clone, Copy, Debug)]
pub struct LinearTerm<'a> {
    pub kind: AtomKind,
    pub span: Span,
    pub repetition: Repetition,
    set: &'a CharSet,
    bracket_literals: Option<&'a [BracketLiteralMember]>,
}

impl<'a> LinearTerm<'a> {
    /// Ordered, decoded members of a positive bracket expression containing
    /// only literals. Repeated members are retained. The expression still
    /// consumes one character per repetition.
    #[must_use]
    pub fn ordered_bracket_literals(self) -> Option<&'a [BracketLiteralMember]> {
        self.bracket_literals
    }

    /// The sole character admitted by the set, when known. Case-insensitive
    /// letters are excluded because they may admit more than one character.
    #[must_use]
    pub fn single_character(self) -> Option<u32> {
        single_character(self.set)
    }

    /// Whether the set admits exactly ASCII decimal digits.
    #[must_use]
    pub fn is_ascii_digits(self) -> bool {
        self.ascii_digit_subset() && (b'0'..=b'9').all(|digit| self.set.matches(u32::from(digit)))
    }

    /// Greatest admitted digit value in a nonempty, ASCII decimal-only set.
    #[must_use]
    pub fn max_ascii_digit(self) -> Option<u8> {
        if !self.ascii_digit_subset() {
            return None;
        }
        (b'0'..=b'9')
            .rev()
            .find(|&digit| self.set.matches(u32::from(digit)))
            .map(|digit| digit - b'0')
    }

    fn ascii_digit_subset(self) -> bool {
        !self.set.negated
            && self
                .set
                .classes
                .iter()
                .all(|class| *class == ClassKind::Digit)
            && self
                .set
                .ranges
                .iter()
                .all(|&(lo, hi)| u32::from(b'0') <= lo && hi <= u32::from(b'9'))
    }
}

/// The elements of a single sequence. Groups are transparent when the
/// sequence can represent their children and bounds without losing structure.
#[derive(Clone, Copy, Debug)]
pub enum LinearElement<'a> {
    Anchor(Anchor),
    Term(LinearTerm<'a>),
}

/// One element of a sequence with independent alternatives and fixed repeats.
#[derive(Debug)]
pub enum LinearChoiceElement<'a> {
    Linear(LinearElement<'a>),
    /// Alternatives in source order, each a nonempty sequence of consuming terms.
    Choice(Vec<Vec<LinearTerm<'a>>>),
    /// A composite operand stored once with its original source locations.
    FixedRepeat {
        elements: Vec<LinearChoiceElement<'a>>,
        count: u32,
        quantifier: Span,
    },
}

/// A linear sequence ending in one optional composite sequence.
///
/// The suffix's outer repetition is exactly zero or one. Its elements retain
/// their own bounds and source spans. This is a source-structure projection.
/// See [`SyntaxFacts::capture_participation`] for capture analysis.
#[derive(Debug)]
pub struct LinearOptionalSuffix<'a> {
    /// Linear elements before the optional group.
    pub prefix: Vec<LinearElement<'a>>,
    /// Consuming terms inside the optional group.
    pub suffix: Vec<LinearTerm<'a>>,
    /// Assertions following the optional group, in source order.
    pub trailing_anchors: Vec<Anchor>,
    /// Start of the quantified operand, in regex input units.
    pub operand_start: usize,
    /// Span of the quantifier, in regex input units.
    pub quantifier: Span,
}

/// Evidence of alternate ways to consume input during unbounded repetition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepetitionRiskKind {
    NestedVariableRepeat,
    OverlappingAlternatives,
    AdjacentUnboundedRepeats,
}

/// A structural performance candidate. A candidate makes no claim about
/// runtime complexity on a particular engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepetitionRisk {
    pub kind: RepetitionRiskKind,
    pub span: Span,
}

/// Whether the pattern explicitly requires a character as a singleton
/// consuming term. Broad sets and wildcards are excluded from this query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteralRequirement {
    Absent,
    Optional,
    Required,
    /// A lookahead or backreference makes the answer inconclusive.
    Unknown,
}

/// The structural participation of an existing capture group on successful paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureParticipation {
    /// The group cannot be visited, for example because it was quantified with `{0}`.
    Never,
    /// Some paths can skip the group. Assertions may constrain those paths.
    Conditional,
    /// A successful match must visit the group. It can still capture an empty string.
    Always,
}

/// An assertion that cannot hold in its concatenation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContradictoryAnchor {
    pub kind: Anchor,
    pub span: Span,
}

/// A fixed ASCII string with optional absolute start and end constraints.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiteralBranch {
    pub text: String,
    pub at_start: bool,
    pub at_end: bool,
}

impl LiteralBranch {
    /// Whether every subject accepted by `other` also satisfies this branch,
    /// under unanchored search starting at offset zero.
    #[must_use]
    pub fn covers(&self, other: &Self) -> bool {
        match (self.at_start, self.at_end) {
            (false, false) => other.text.contains(&self.text),
            (true, false) => other.at_start && other.text.starts_with(&self.text),
            (false, true) => other.at_end && other.text.ends_with(&self.text),
            (true, true) => other.at_start && other.at_end && other.text == self.text,
        }
    }
}

/// Parser facts for static analysis. Collecting them does not match input.
#[derive(Debug)]
pub struct SyntaxFacts {
    pub features: Vec<SyntaxFeature>,
    pub capture_count: usize,
    pub info: Info,
    pub(crate) root: Node,
    pub(crate) atoms: Vec<LocatedAtom>,
    pub(crate) flags: i32,
    pub(crate) empty_alternatives: Vec<Span>,
}

impl SyntaxFacts {
    /// Alternation operators next to an explicitly empty arm, in source order.
    /// An operator adjacent to two empty arms is returned once.
    #[must_use]
    pub fn empty_alternatives(&self) -> &[Span] {
        &self.empty_alternatives
    }

    /// Assertions whose constraints conflict with the surrounding sequence.
    #[must_use]
    pub fn contradictory_anchors(&self) -> Vec<ContradictoryAnchor> {
        let mut result = Vec::new();
        let mut pending = vec![&self.root];
        let line_anchors = self.has_line_anchors();
        let simple_sets = !self.info.contains(InfoFlag::Locale);
        while let Some(node) = pending.pop() {
            match node {
                Node::Concat(items) => {
                    find_contradictory_anchors(items, line_anchors, simple_sets, &mut result);
                    pending.extend(items.iter().rev());
                }
                Node::Alt(items) => pending.extend(items.iter().rev()),
                Node::Capture { sub, .. }
                | Node::Repeat { sub, .. }
                | Node::Look {
                    sub,
                    positive: true,
                } => pending.push(sub),
                _ => {}
            }
        }
        result.sort_unstable_by_key(|issue| issue.span.start);
        result
    }

    /// Query capture participation by the 1-based parser number.
    #[must_use]
    pub fn capture_participation(&self, group: usize) -> Option<CaptureParticipation> {
        (group != 0 && group <= self.capture_count)
            .then(|| capture_participation(&self.root, group))
    }

    /// Project a union of nonempty, case-sensitive fixed ASCII branches. Return
    /// unknown when any branch uses a construct outside the supported subset.
    /// Alternatives can occur inside concatenations and groups. Positive exact
    /// repetitions are expanded within a bounded work budget, excluding
    /// assertions inside repetitions.
    #[must_use]
    pub fn literal_branches(&self) -> Option<Vec<LiteralBranch>> {
        if self.flags & REG_ICASE != 0 || self.info.contains(InfoFlag::Locale) {
            return None;
        }
        project_literal_branches(&self.root, self.has_line_anchors())
    }

    /// A projected fixed ASCII branch equivalent to the entire pattern for
    /// a case-sensitive boolean search starting at offset zero. Uses the
    /// same supported grammar and branch limit as [`Self::literal_branches`].
    /// The projection does not preserve match extents or captures.
    #[must_use]
    pub fn literal_predicate(&self) -> Option<LiteralBranch> {
        let mut branches = self.literal_branches()?;
        let covering = branches
            .iter()
            .position(|candidate| branches.iter().all(|branch| candidate.covers(branch)))?;
        Some(branches.swap_remove(covering))
    }

    /// Project a pattern that consists of one sequence of consuming terms and
    /// anchors. Alternation, lookahead, backreferences and composite repeats
    /// have no such projection.
    #[must_use]
    pub fn linear_pattern(&self) -> Option<Vec<LinearElement<'_>>> {
        let mut atoms = self.atoms.iter();
        let mut elements = Vec::new();
        linearize(&self.root, &mut atoms, &mut elements)?;
        atoms.next().is_none().then_some(elements)
    }

    /// Project a sequence of anchors, consuming terms and independent choices.
    /// Each choice arm must consist of linear consuming terms. A composite
    /// repeat is supported when it has a fixed positive count. Choices and
    /// repeats remain compressed and retain the source spans of their terms.
    #[must_use]
    pub fn linear_pattern_with_choices(&self) -> Option<Vec<LinearChoiceElement<'_>>> {
        bounded_linear_tree(&self.root, true)?;
        let mut atoms = self.atoms.iter();
        let elements = linearize_choices(&self.root, &mut atoms)?;
        atoms.next().is_none().then_some(elements)
    }

    /// Project one optional composite terminal sequence and its prefix.
    ///
    /// The prefix is linear. The optional group contains at least two
    /// non-nullable linear terms and is followed by zero or more anchors.
    /// Capture groups are transparent to the projection. Work and tree
    /// depth are bounded.
    #[must_use]
    pub fn linear_optional_suffix(&self) -> Option<LinearOptionalSuffix<'_>> {
        linear_optional_suffix(&self.root, &self.atoms)
    }

    /// Whether line anchors can match at an interior newline.
    #[must_use]
    pub fn has_line_anchors(&self) -> bool {
        self.flags & REG_NLANCH != 0
    }

    /// A singleton character required at the start of every branch, when
    /// known. Zero-width anchors do not consume a character.
    #[must_use]
    pub fn first_required_character(&self) -> Option<u32> {
        match first_character(&self.root) {
            First::Character(value) => Some(value),
            First::Empty | First::Unknown => None,
        }
    }

    /// How every alternative uses the given singleton character.
    #[must_use]
    pub fn literal_requirement(&self, character: u32) -> LiteralRequirement {
        literal_requirement(&self.root, character)
    }

    /// Find the first supported ambiguous unbounded repeat. Work comparing
    /// branches is bounded independently of the size of the pattern.
    #[must_use]
    pub fn repetition_risk(&self) -> Option<RepetitionRisk> {
        let mut pending = vec![&self.root];
        let mut budget = 1024;
        while let Some(node) = pending.pop() {
            match node {
                Node::Repeat {
                    sub,
                    max,
                    operand_start,
                    quantifier,
                    ..
                } => {
                    if *max == DUPINF
                        && let Some((kind, start)) = repeat_risk(sub, *operand_start, &mut budget)
                    {
                        return Some(RepetitionRisk {
                            kind,
                            span: Span {
                                start,
                                end: quantifier.end,
                            },
                        });
                    }
                    pending.push(sub);
                }
                Node::Concat(items) => {
                    if let Some(span) = items
                        .windows(2)
                        .find_map(|pair| adjacent_repeat_overlap(pair, &mut budget))
                    {
                        return Some(RepetitionRisk {
                            kind: RepetitionRiskKind::AdjacentUnboundedRepeats,
                            span,
                        });
                    }
                    pending.extend(items.iter().rev());
                }
                Node::Alt(items) => pending.extend(items.iter().rev()),
                Node::Capture { sub, .. } | Node::Look { sub, .. } => pending.push(sub),
                _ => {}
            }
        }
        None
    }
}

#[derive(Clone)]
struct PendingLiteralBranch<'a> {
    nodes: Vec<(&'a Node, bool)>,
    literal: LiteralBranch,
    budget: usize,
}

fn project_literal_branches(root: &Node, line_anchors: bool) -> Option<Vec<LiteralBranch>> {
    const MAX_BRANCHES: usize = 32;
    const MAX_NODES_PER_BRANCH: usize = 4096;
    let mut pending_branches = vec![PendingLiteralBranch {
        nodes: vec![(root, false)],
        literal: LiteralBranch {
            text: String::new(),
            at_start: false,
            at_end: false,
        },
        budget: MAX_NODES_PER_BRANCH,
    }];
    let mut branches = Vec::new();
    while let Some(mut pending) = pending_branches.pop() {
        while let Some((item, repeated)) = pending.nodes.pop() {
            pending.budget = pending.budget.checked_sub(1)?;
            match item {
                Node::Concat(items) => {
                    if items.len() > pending.budget.saturating_sub(pending.nodes.len()) {
                        return None;
                    }
                    pending
                        .nodes
                        .extend(items.iter().rev().map(|item| (item, repeated)));
                }
                Node::Alt(items) => {
                    if branches.len() + pending_branches.len() + items.len() > MAX_BRANCHES {
                        return None;
                    }
                    let (first, rest) = items.split_first()?;
                    for alternative in rest.iter().rev() {
                        let mut fork = pending.clone();
                        fork.nodes.push((alternative, repeated));
                        pending_branches.push(fork);
                    }
                    pending.nodes.push((first, repeated));
                }
                Node::Capture { sub, .. } => pending.nodes.push((sub, repeated)),
                Node::Repeat { sub, min, max, .. } if *min > 0 && min == max => {
                    let count = usize::try_from(*min).ok()?;
                    if count > pending.budget.saturating_sub(pending.nodes.len()) {
                        return None;
                    }
                    pending
                        .nodes
                        .extend(std::iter::repeat_n((sub.as_ref(), true), count));
                }
                Node::Empty => {}
                Node::Anchor(kind @ (Anchor::Bos | Anchor::Bol), _)
                    if !repeated
                        && (*kind == Anchor::Bos || !line_anchors)
                        && pending.literal.text.is_empty()
                        && !pending.literal.at_end =>
                {
                    pending.literal.at_start = true;
                }
                Node::Anchor(kind @ (Anchor::Eos | Anchor::Eol), _)
                    if !repeated
                        && (*kind == Anchor::Eos || !line_anchors)
                        && !pending.literal.text.is_empty() =>
                {
                    pending.literal.at_end = true;
                }
                Node::Set(set) if !pending.literal.at_end => {
                    let byte = u8::try_from(single_character(set)?).ok()?;
                    if !byte.is_ascii() {
                        return None;
                    }
                    pending.literal.text.push(char::from(byte));
                }
                _ => return None,
            }
        }
        if pending.literal.text.is_empty() {
            return None;
        }
        branches.push(pending.literal);
    }
    Some(branches)
}

fn find_contradictory_anchors(
    items: &[Node],
    line_anchors: bool,
    simple_sets: bool,
    result: &mut Vec<ContradictoryAnchor>,
) {
    use crate::parser::min_len;

    let consuming = items.iter().position(|item| min_len(item) != 0);
    let last_consuming = items.iter().rposition(|item| min_len(item) != 0);
    let mut word_positions = 0b1111;
    for (index, item) in items.iter().enumerate() {
        let Node::Anchor(kind, span) = item else {
            // Other atoms may move the match to another position.
            word_positions = 0b1111;
            continue;
        };
        let contradiction = match kind {
            Anchor::Bos | Anchor::Bol if *kind == Anchor::Bos || !line_anchors => {
                consuming.is_some_and(|first| first < index)
            }
            Anchor::Eos | Anchor::Eol if *kind == Anchor::Eos || !line_anchors => {
                last_consuming.is_some_and(|last| last > index)
            }
            Anchor::Bol if simple_sets => index
                .checked_sub(1)
                .and_then(|prior| items.get(prior))
                .is_some_and(excludes_newline),
            Anchor::Eol if simple_sets => items.get(index + 1).is_some_and(excludes_newline),
            Anchor::WordBegin
            | Anchor::WordEnd
            | Anchor::WordBoundary
            | Anchor::NotWordBoundary => {
                // Bits denote neither, right only, left only, and both neighbours as word characters.
                let positions = match kind {
                    Anchor::WordBegin => 0b0010,
                    Anchor::WordEnd => 0b0100,
                    Anchor::WordBoundary => 0b0110,
                    Anchor::NotWordBoundary => 0b1001,
                    _ => unreachable!(),
                };
                let next = word_positions & positions;
                let incompatible = next == 0;
                word_positions = if incompatible { positions } else { next };
                incompatible
            }
            _ => false,
        };
        if contradiction && let Some(span) = span {
            result.push(ContradictoryAnchor {
                kind: *kind,
                span: *span,
            });
        }
    }
}

fn excludes_newline(node: &Node) -> bool {
    matches!(
        node,
        Node::Set(set) if set.classes.is_empty() && !set.matches(u32::from(b'\n'))
    )
}

fn capture_participation(node: &Node, group: usize) -> CaptureParticipation {
    use CaptureParticipation::{Always, Conditional, Never};

    match node {
        Node::Capture { subno, sub } => {
            if *subno == group {
                Always
            } else {
                capture_participation(sub, group)
            }
        }
        Node::Repeat { sub, min, .. } => match capture_participation(sub, group) {
            Always if *min == 0 => Conditional,
            participation => participation,
        },
        Node::Concat(items) => items
            .iter()
            .map(|item| capture_participation(item, group))
            .find(|participation| *participation != Never)
            .unwrap_or(Never),
        Node::Alt(items) => {
            // Each static capture has one definition. Other alternatives may skip it.
            if items
                .iter()
                .any(|item| capture_participation(item, group) != Never)
            {
                Conditional
            } else {
                Never
            }
        }
        _ => Never,
    }
}

/// Check the whole tree before invoking the recursive linear projection.
fn bounded_linear_tree(root: &Node, allow_choices: bool) -> Option<()> {
    let mut pending = vec![(root, 0_usize)];
    let mut budget = 4096_usize;
    while let Some((node, depth)) = pending.pop() {
        budget = budget.checked_sub(1)?;
        if depth > 128 {
            return None;
        }
        match node {
            Node::Alt(_) if !allow_choices => return None,
            Node::Concat(nodes) | Node::Alt(nodes) => {
                if nodes.len() > budget.saturating_sub(pending.len()) {
                    return None;
                }
                pending.extend(nodes.iter().map(|node| (node, depth + 1)));
            }
            Node::Capture { sub, .. } | Node::Repeat { sub, .. } => {
                pending.push((sub, depth + 1));
            }
            Node::Look { .. } | Node::Backref { .. } => return None,
            _ => {}
        }
    }
    Some(())
}

fn linear_optional_suffix<'a>(
    root: &'a Node,
    locations: &'a [LocatedAtom],
) -> Option<LinearOptionalSuffix<'a>> {
    bounded_linear_tree(root, false)?;
    let mut atoms = locations.iter();
    let mut pending = vec![root];
    let mut prefix = Vec::new();
    let mut suffix = None;
    let mut trailing_anchors = Vec::new();
    while let Some(node) = pending.pop() {
        match node {
            Node::Concat(nodes) => pending.extend(nodes.iter().rev()),
            Node::Capture { sub, .. } => pending.push(sub),
            Node::Empty => {}
            Node::Anchor(anchor, _) if suffix.is_some() => trailing_anchors.push(*anchor),
            Node::Repeat {
                sub,
                min: 0,
                max: 1,
                operand_start,
                quantifier,
                ..
            } if suffix.is_none() => {
                // Use a copy of the atom iterator: a single-term repeat is an
                // ordinary linear term, not the composite boundary sought here.
                let mut trial_atoms = atoms.clone();
                let mut terms = Vec::new();
                linearize(sub, &mut trial_atoms, &mut terms)?;
                if terms.len() > 1 {
                    let consuming = terms
                        .into_iter()
                        .map(|element| match element {
                            LinearElement::Term(term) if term.repetition.min > 0 => Some(term),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()?;
                    atoms = trial_atoms;
                    suffix = Some((consuming, *operand_start, *quantifier));
                } else {
                    linearize(node, &mut atoms, &mut prefix)?;
                }
            }
            _ if suffix.is_none() => linearize(node, &mut atoms, &mut prefix)?,
            _ => return None,
        }
    }
    if atoms.next().is_some() {
        return None;
    }
    let (suffix, operand_start, quantifier) = suffix?;
    Some(LinearOptionalSuffix {
        prefix,
        suffix,
        trailing_anchors,
        operand_start,
        quantifier,
    })
}

fn linearize_choices<'a>(
    root: &'a Node,
    atoms: &mut std::slice::Iter<'a, LocatedAtom>,
) -> Option<Vec<LinearChoiceElement<'a>>> {
    let mut pending = vec![root];
    let mut linear = Vec::new();
    let mut elements = Vec::new();
    while let Some(node) = pending.pop() {
        match node {
            Node::Concat(nodes) => pending.extend(nodes.iter().rev()),
            Node::Capture { sub, .. } => pending.push(sub),
            Node::Alt(branches) => {
                let mut arms = Vec::with_capacity(branches.len());
                for branch in branches {
                    linearize(branch, atoms, &mut linear)?;
                    if linear.is_empty() {
                        return None;
                    }
                    let terms = linear
                        .drain(..)
                        .map(|element| match element {
                            LinearElement::Term(term) => Some(term),
                            LinearElement::Anchor(_) => None,
                        })
                        .collect::<Option<Vec<_>>>()?;
                    arms.push(terms);
                }
                elements.push(LinearChoiceElement::Choice(arms));
            }
            Node::Repeat {
                sub,
                min,
                max,
                quantifier,
                ..
            } => {
                // Keep the existing linear representation for a single atom.
                let mut trial_atoms = atoms.clone();
                if linearize(node, &mut trial_atoms, &mut linear).is_some() {
                    *atoms = trial_atoms;
                    elements.extend(linear.drain(..).map(LinearChoiceElement::Linear));
                    continue;
                }
                if *min <= 0 || min != max || *max == DUPINF {
                    return None;
                }
                linear.clear();
                let body = linearize_choices(sub, atoms)?;
                if body.is_empty()
                    || body.iter().any(|element| {
                        matches!(
                            element,
                            LinearChoiceElement::Linear(LinearElement::Anchor(_))
                        )
                    })
                {
                    return None;
                }
                elements.push(LinearChoiceElement::FixedRepeat {
                    elements: body,
                    count: *min as u32,
                    quantifier: *quantifier,
                });
            }
            _ => {
                linearize(node, atoms, &mut linear)?;
                elements.extend(linear.drain(..).map(LinearChoiceElement::Linear));
            }
        }
    }
    Some(elements)
}

fn linearize<'a>(
    node: &'a Node,
    atoms: &mut std::slice::Iter<'a, LocatedAtom>,
    elements: &mut Vec<LinearElement<'a>>,
) -> Option<()> {
    match node {
        Node::Empty => {}
        Node::Set(set) => {
            let atom = atoms.next()?;
            elements.push(LinearElement::Term(LinearTerm {
                kind: atom.kind,
                span: atom.span,
                repetition: Repetition::ONCE,
                set,
                bracket_literals: atom.bracket_literals.as_deref(),
            }));
        }
        Node::Anchor(anchor, _) => elements.push(LinearElement::Anchor(*anchor)),
        Node::Concat(nodes) => {
            for node in nodes {
                linearize(node, atoms, elements)?;
            }
        }
        Node::Capture { sub, .. } => linearize(sub, atoms, elements)?,
        Node::Repeat { sub, min, max, .. } => {
            let offset = elements.len();
            linearize(sub, atoms, elements)?;
            let [LinearElement::Term(term)] = &mut elements[offset..] else {
                return None;
            };
            if term.repetition != Repetition::ONCE {
                return None;
            }
            term.repetition = Repetition::parsed(*min, *max);
        }
        Node::Alt(_) | Node::Look { .. } | Node::Backref { .. } => return None,
    }
    Some(())
}

fn single_character(set: &CharSet) -> Option<u32> {
    let [(lo, hi)] = set.ranges.as_slice() else {
        return None;
    };
    if lo != hi || set.negated || !set.classes.is_empty() || !set.matches(*lo) {
        return None;
    }
    if set.nocase && char::from_u32(*lo).is_some_and(char::is_alphabetic) {
        return None;
    }
    Some(*lo)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum First {
    Empty,
    Character(u32),
    Unknown,
}

fn first_character(node: &Node) -> First {
    match node {
        Node::Empty | Node::Anchor(..) => First::Empty,
        Node::Set(set) => single_character(set).map_or(First::Unknown, First::Character),
        Node::Capture { sub, .. } => first_character(sub),
        Node::Repeat { sub, min, .. } if *min > 0 => first_character(sub),
        Node::Concat(items) => items
            .iter()
            .map(first_character)
            .find(|first| *first != First::Empty)
            .unwrap_or(First::Empty),
        Node::Alt(branches) => {
            let first = branches.first().map_or(First::Empty, first_character);
            if branches
                .iter()
                .skip(1)
                .all(|branch| first_character(branch) == first)
            {
                first
            } else {
                First::Unknown
            }
        }
        _ => First::Unknown,
    }
}

fn literal_requirement(node: &Node, character: u32) -> LiteralRequirement {
    use LiteralRequirement::{Absent, Optional, Required, Unknown};
    match node {
        Node::Set(set) if single_character(set) == Some(character) => Required,
        Node::Empty | Node::Anchor(..) | Node::Set(_) => Absent,
        Node::Look { .. } | Node::Backref { .. } => Unknown,
        Node::Capture { sub, .. } => literal_requirement(sub, character),
        Node::Repeat { sub, min, .. } => match literal_requirement(sub, character) {
            Required if *min == 0 => Optional,
            other => other,
        },
        Node::Concat(items) => items.iter().fold(Absent, |result, item| {
            match (result, literal_requirement(item, character)) {
                (Required, _) | (_, Required) => Required,
                (Unknown, _) | (_, Unknown) => Unknown,
                (Optional, _) | (_, Optional) => Optional,
                _ => Absent,
            }
        }),
        Node::Alt(branches) => branches
            .iter()
            .map(|branch| literal_requirement(branch, character))
            .reduce(|left, right| match (left, right) {
                (Unknown, _) | (_, Unknown) => Unknown,
                _ if left == right => left,
                _ => Optional,
            })
            .unwrap_or(Absent),
    }
}

fn ungroup(mut node: &Node) -> &Node {
    while let Node::Capture { sub, .. } = node {
        node = sub;
    }
    node
}

fn repeat_risk(
    operand: &Node,
    start: usize,
    budget: &mut usize,
) -> Option<(RepetitionRiskKind, usize)> {
    match ungroup(operand) {
        Node::Repeat {
            sub,
            min,
            max,
            quantifier,
            ..
        } if min < max && *max >= 2 && matches!(ungroup(sub), Node::Set(_)) => {
            Some((RepetitionRiskKind::NestedVariableRepeat, quantifier.start))
        }
        Node::Alt(branches) if overlapping_branches(branches, budget) => {
            Some((RepetitionRiskKind::OverlappingAlternatives, start))
        }
        _ => None,
    }
}

fn adjacent_repeat_overlap(pair: &[Node], budget: &mut usize) -> Option<Span> {
    let [left, right] = pair else {
        return None;
    };
    let (left, _) = repeated_set(left)?;
    let (right, quantifier) = repeated_set(right)?;
    *budget = budget.checked_sub(1)?;
    sets_overlap(left, right).then_some(quantifier)
}

fn repeated_set(node: &Node) -> Option<(&CharSet, Span)> {
    let Node::Repeat {
        sub,
        max: DUPINF,
        quantifier,
        ..
    } = ungroup(node)
    else {
        return None;
    };
    let Node::Set(set) = ungroup(sub) else {
        return None;
    };
    Some((set, *quantifier))
}

const MAX_FIXED_BRANCH_TERMS: usize = 32;

fn fixed_sequence<'a>(node: &'a Node, sets: &mut Vec<&'a CharSet>) -> Option<()> {
    if sets.len() >= MAX_FIXED_BRANCH_TERMS {
        return None;
    }
    match ungroup(node) {
        Node::Set(set) => sets.push(set),
        Node::Concat(items) => {
            for item in items {
                fixed_sequence(item, sets)?;
            }
        }
        _ => return None,
    }
    Some(())
}

fn overlapping_branches(branches: &[Node], budget: &mut usize) -> bool {
    if branches.len() > 16 || *budget == 0 {
        return false;
    }
    let branches: Vec<_> = branches
        .iter()
        .filter_map(|branch| {
            let mut sets = Vec::new();
            fixed_sequence(branch, &mut sets)?;
            (!sets.is_empty()).then_some(sets)
        })
        .collect();
    for (index, left) in branches.iter().enumerate() {
        for right in &branches[index + 1..] {
            let (short, long) = if left.len() <= right.len() {
                (left, right)
            } else {
                (right, left)
            };
            if !long.len().is_multiple_of(short.len()) {
                continue;
            }
            let Some(remaining) = budget.checked_sub(long.len()) else {
                *budget = 0;
                return false;
            };
            *budget = remaining;
            // Equal-length alternatives may consume the same units. For
            // unequal lengths, check that repeating the shorter alternative
            // can cover every position in the longer one.
            if short
                .iter()
                .cycle()
                .zip(long)
                .all(|(a, b)| sets_overlap(a, b))
            {
                return true;
            }
        }
    }
    for long in &branches {
        let shorter: Vec<_> = branches
            .iter()
            .filter(|branch| branch.len() < long.len())
            .map(Vec::as_slice)
            .collect();
        if shorter.len() >= 2 && shorter_branches_cover(long, &shorter, budget) {
            return true;
        }
        if *budget == 0 {
            break;
        }
    }
    false
}

/// Each reachable position ends a sequence of whole shorter alternatives.
/// Aligned character sets must intersect at every position of each segment.
fn shorter_branches_cover(long: &[&CharSet], shorter: &[&[&CharSet]], budget: &mut usize) -> bool {
    let mut reached = [false; MAX_FIXED_BRANCH_TERMS + 1];
    reached[0] = true;
    for start in 0..long.len() {
        if !reached[start] {
            continue;
        }
        for branch in shorter {
            let end = start + branch.len();
            if end > long.len() || reached[end] {
                continue;
            }
            let Some(remaining) = budget.checked_sub(branch.len()) else {
                *budget = 0;
                return false;
            };
            *budget = remaining;
            if branch
                .iter()
                .zip(&long[start..end])
                .all(|(left, right)| sets_overlap(left, right))
            {
                if end == long.len() {
                    return true;
                }
                reached[end] = true;
            }
        }
    }
    false
}

fn sets_overlap(a: &CharSet, b: &CharSet) -> bool {
    if let Some(character) = single_character(a) {
        return b.matches(character);
    }
    if let Some(character) = single_character(b) {
        return a.matches(character);
    }
    // Searching a bounded alphabet gives positive evidence. For wider ranges
    // also check inclusive endpoints without enumerating Unicode.
    (0..=127).any(|ch| a.matches(ch) && b.matches(ch))
        || a.ranges
            .iter()
            .chain(&b.ranges)
            .flat_map(|&(lo, hi)| [lo, hi])
            .take(32)
            .any(|ch| a.matches(ch) && b.matches(ch))
}

#[cfg(test)]
mod tests {
    use crate::{
        Regex, SyntaxFeatureKind,
        defs::{REG_ADVANCED, REG_ICASE},
    };

    use super::*;
    use tcl_core_types::Characters;

    fn inspect(pattern: &str, flags: i32) -> SyntaxFacts {
        let units: Vec<_> = pattern.chars().map(u32::from).collect();
        Regex::inspect(&units, REG_ADVANCED | flags).expect("valid pattern")
    }

    #[test]
    fn simple_brackets_record_decoded_members_in_source_order() {
        let facts = inspect(r"[a\u003a:aa]", REG_ICASE);
        let elements = facts.linear_pattern().unwrap();
        let [LinearElement::Term(term)] = elements.as_slice() else {
            panic!("expected one term");
        };
        assert_eq!(term.kind, AtomKind::BracketExpression);
        assert_eq!(
            term.ordered_bracket_literals().unwrap(),
            [
                BracketLiteralMember {
                    character: 'a'.into(),
                    span: Span { start: 1, end: 2 }
                },
                BracketLiteralMember {
                    character: ':'.into(),
                    span: Span { start: 2, end: 8 }
                },
                BracketLiteralMember {
                    character: ':'.into(),
                    span: Span { start: 8, end: 9 }
                },
                BracketLiteralMember {
                    character: 'a'.into(),
                    span: Span { start: 9, end: 10 }
                },
                BracketLiteralMember {
                    character: 'a'.into(),
                    span: Span { start: 10, end: 11 }
                },
            ]
        );

        let re = Regex::compile_str(r"^[a\u003a:aa]$", REG_ADVANCED | REG_ICASE).unwrap();
        for (subject, expected) in [(":", true), ("A", true), ("a:aa", false), ("b", false)] {
            let units: Vec<_> = subject.chars().map(u32::from).collect();
            assert_eq!(
                matches!(re.exec(&units, 0, 0), crate::ExecOutcome::Matched(_)),
                expected,
                "{subject}"
            );
        }
    }

    #[test]
    fn complex_brackets_have_no_ordered_literal_projection() {
        for pattern in [
            "[a-b]",
            "[ab-b]",
            "[a[:digit:]]",
            r"[a\d]",
            "[a[.b.]]",
            "[a[=b=]]",
            "[^ab]",
        ] {
            let facts = inspect(pattern, 0);
            let elements = facts.linear_pattern().unwrap();
            let [LinearElement::Term(term)] = elements.as_slice() else {
                panic!("expected one term: {pattern}");
            };
            assert_eq!(term.kind, AtomKind::BracketExpression, "{pattern}");
            assert!(term.ordered_bracket_literals().is_none(), "{pattern}");
        }
    }

    #[test]
    fn bracket_inspection_and_runtime_compilation_report_the_same_errors() {
        for pattern in ["[a-z", "[z-a]", r"[a\D]", "[[.bogus.]]"] {
            let units: Vec<_> = pattern.chars().map(u32::from).collect();
            let inspected = Regex::inspect(&units, REG_ADVANCED).err().unwrap();
            let compiled = Regex::compile_located(&units, REG_ADVANCED).err().unwrap();
            assert_eq!(inspected.code, compiled.code, "{pattern}");
            assert_eq!(inspected.span, compiled.span, "{pattern}");
        }
    }

    #[test]
    fn cancelled_atoms_discard_ordered_bracket_members() {
        for pattern in ["[x]{0}([y][z]){0,0}[bb]", "^[x]{0}(?:[y][z]){0,0}[bb]$"] {
            let facts = inspect(pattern, 0);
            let members: Vec<_> = facts
                .linear_pattern()
                .unwrap()
                .into_iter()
                .filter_map(|element| match element {
                    LinearElement::Term(term) => term.ordered_bracket_literals(),
                    LinearElement::Anchor(_) => None,
                })
                .flatten()
                .map(|member| member.character)
                .collect();
            assert_eq!(members, [u32::from('b'), u32::from('b')], "{pattern}");
        }

        let facts = inspect(r"^(?:[x][y]){0}[b\u0062](?::[0-9]{1,5})?$", 0);
        let optional = facts.linear_optional_suffix().unwrap();
        let [LinearElement::Anchor(_), LinearElement::Term(term)] = optional.prefix.as_slice()
        else {
            panic!("expected an anchor and one term");
        };
        let members = term.ordered_bracket_literals().unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].character, u32::from('b'));
        assert_eq!(members[1].character, u32::from('b'));
        assert_eq!(members[1].span.end - members[1].span.start, 6);
        assert!(optional.suffix[1].ordered_bracket_literals().is_none());
    }

    #[test]
    fn independent_choices_preserve_branch_terms_and_separator_spans() {
        use LinearChoiceElement::{Choice, Linear};
        use LinearElement::{Anchor as Assertion, Term};

        let pattern = r"^(25[0-5]|[01]?[0-9][0-9]?).(?:[0-4]|\d{2})$";
        let facts = inspect(pattern, 0);
        assert!(facts.linear_pattern().is_none());
        let projection = facts.linear_pattern_with_choices().unwrap();
        let [
            Linear(Assertion(Anchor::Bol)),
            Choice(first),
            Linear(Term(dot)),
            Choice(second),
            Linear(Assertion(Anchor::Eol)),
        ] = projection.as_slice()
        else {
            panic!("expected two choices separated by one term: {projection:?}");
        };
        assert_eq!((first.len(), second.len()), (2, 2));
        assert_eq!(dot.kind, AtomKind::Wildcard);
        assert_eq!(&pattern[dot.span.start..dot.span.end], ".");
        assert_eq!(first[0][2].max_ascii_digit(), Some(5));
        assert!(!first[0][2].is_ascii_digits());
        assert_eq!(first[1][0].repetition.min, 0);
        assert_eq!(first[1][0].max_ascii_digit(), Some(1));
        assert_eq!(second[1][0].repetition.max, Some(2));
        assert_eq!(second[1][0].max_ascii_digit(), Some(9));
    }

    #[test]
    fn independent_choices_decline_unsupported_structure() {
        for pattern in ["(1|)", "(^1|2)", "(1|(2|3))", "(1|2)+", "(1|2)(?=3)"] {
            assert!(
                inspect(pattern, 0).linear_pattern_with_choices().is_none(),
                "{pattern}"
            );
        }
        let facts = inspect("[0-9a].[^0-9]", 0);
        for element in facts.linear_pattern().unwrap() {
            let LinearElement::Term(term) = element else {
                panic!("expected a term");
            };
            assert_eq!(term.max_ascii_digit(), None);
        }
    }

    #[test]
    fn fixed_composite_repeats_preserve_one_copy_of_the_original_terms() {
        use LinearChoiceElement::{Choice, FixedRepeat, Linear};
        use LinearElement::{Anchor as Assertion, Term};

        let pattern = "^(?:(25[0-5]|2[0-4][0-9]).){3}7$";
        let facts = inspect(pattern, 0);
        let projection = facts.linear_pattern_with_choices().unwrap();
        let [
            Linear(Assertion(Anchor::Bol)),
            FixedRepeat {
                elements,
                count,
                quantifier,
            },
            Linear(Term(last)),
            Linear(Assertion(Anchor::Eol)),
        ] = projection.as_slice()
        else {
            panic!("expected a fixed composite repeat and a final digit: {projection:?}");
        };
        let [Choice(arms), Linear(Term(dot))] = elements.as_slice() else {
            panic!("expected a choice and one delimiter: {elements:?}");
        };
        assert_eq!(*count, 3);
        assert_eq!(&pattern[quantifier.start..quantifier.end], "{3}");
        assert_eq!(arms.len(), 2);
        assert_eq!(dot.kind, AtomKind::Wildcard);
        assert_eq!(&pattern[dot.span.start..dot.span.end], ".");
        assert_eq!(&pattern[last.span.start..last.span.end], "7");
        assert!(
            inspect("^(?:1$.){3}2$", 0)
                .linear_pattern_with_choices()
                .is_none()
        );
    }

    #[test]
    fn optional_terminal_sequence_preserves_atoms_and_bounds() {
        for pattern in [
            r"^é.www(?:\:[0-9]{1,5})?$",
            r"^é.www(\:[0-9]{1,5}){0,1}$",
            r"^é.www((?:\:[0-9]{1,5}))??$",
        ] {
            let facts = inspect(pattern, 0);
            let projection = facts.linear_optional_suffix().expect(pattern);
            let terms = &projection.suffix;
            assert_eq!(terms.len(), 2, "{pattern}");
            assert_eq!(terms[0].single_character(), Some(u32::from(b':')));
            assert!(terms[1].is_ascii_digits());
            assert_eq!(terms[0].repetition, Repetition::ONCE);
            assert_eq!(
                terms[1].repetition,
                Repetition {
                    min: 1,
                    max: Some(5)
                }
            );
            let units: Vec<_> = pattern.chars().collect();
            let chars = |span: Span| units[span.start..span.end].iter().collect::<String>();
            assert_eq!(chars(terms[0].span), r"\:");
            assert_eq!(chars(terms[1].span), "[0-9]");
            assert_eq!(units[projection.operand_start], '(');
            assert!(matches!(
                chars(projection.quantifier).as_str(),
                "?" | "??" | "{0,1}"
            ));
            assert_eq!(projection.trailing_anchors, [Anchor::Eol]);
            assert!(projection.prefix.iter().any(|element| {
                matches!(element, LinearElement::Term(term) if term.kind == AtomKind::Wildcard)
            }));
        }
    }

    #[test]
    fn optional_terminal_sequence_fails_closed_on_other_shapes() {
        for pattern in [
            "ab",
            "ab(c)?",
            "ab(cd)?e$",
            "ab(cd)?(ef)?$",
            "ab(c(d)?e)?$",
            "ab(c|d)?$",
            "ab(?=c)d$",
            r"(a)b(c\1)?$",
            "ab(c$d)?$",
            "ab(cd)+$",
            "ab(?:)?$",
            "ab(cd){0}$",
        ] {
            assert!(
                inspect(pattern, 0).linear_optional_suffix().is_none(),
                "{pattern}"
            );
        }
    }

    #[test]
    fn optional_terminal_sequence_preserves_effective_anchor_mode() {
        let facts = inspect(r"(?n)^host(?:\:[0-9]{1,5})?$", 0);
        assert!(facts.has_line_anchors());
        let projection = facts.linear_optional_suffix().unwrap();
        assert!(matches!(
            projection.prefix[0],
            LinearElement::Anchor(Anchor::Bol)
        ));
        assert_eq!(projection.trailing_anchors, [Anchor::Eol]);
    }

    #[test]
    fn optional_terminal_sequence_bounds_work_and_depth() {
        let facts = inspect("host(?::[0-9])?$", 0);
        assert!(facts.linear_optional_suffix().is_some());

        let mut nodes = vec![Node::Empty; 4096];
        nodes.push(facts.root.clone());
        assert!(linear_optional_suffix(&Node::Concat(nodes), &facts.atoms).is_none());

        let deep = (0..129).fold(facts.root.clone(), |sub, _| Node::Capture {
            subno: 1,
            sub: Box::new(sub),
        });
        assert!(linear_optional_suffix(&deep, &facts.atoms).is_none());
    }

    #[test]
    fn invalid_collating_names_cover_the_name() {
        for (pattern, expected) in [
            ("é[[.bogus.]]", Span { start: 4, end: 9 }),
            ("é[[=bogus=]]", Span { start: 4, end: 9 }),
            ("é[a-[.bogus.]]", Span { start: 6, end: 11 }),
            ("é[[..]]", Span { start: 2, end: 4 }),
        ] {
            let units: Vec<_> = pattern.chars().map(u32::from).collect();
            let error = Regex::compile_located(&units, REG_ADVANCED).err().unwrap();
            assert_eq!(error.span, expected, "{pattern}");
        }
    }

    #[test]
    fn contradictory_anchors_respect_effective_mode_and_width() {
        let facts = inspect(r"ok|word\A|\Zword|\m\Y", 0);
        assert_eq!(
            facts.contradictory_anchors(),
            [
                ContradictoryAnchor {
                    kind: Anchor::Bos,
                    span: Span { start: 7, end: 9 },
                },
                ContradictoryAnchor {
                    kind: Anchor::Eos,
                    span: Span { start: 10, end: 12 },
                },
                ContradictoryAnchor {
                    kind: Anchor::NotWordBoundary,
                    span: Span { start: 19, end: 21 },
                },
            ]
        );
        for pattern in [r"(?n)\n^x$\n", "a*^b", r"a$z?", r"x\^", "(?q)x^"] {
            assert!(
                inspect(pattern, 0).contradictory_anchors().is_empty(),
                "{pattern}"
            );
        }
        assert_eq!(inspect(r"(?n)x\A", 0).contradictory_anchors().len(), 1);
        assert_eq!(
            inspect(r"(?n)[^\n]^x$[a-z]", 0)
                .contradictory_anchors()
                .len(),
            2
        );
        assert!(
            inspect(r"(?w).^[a-z]", 0)
                .contradictory_anchors()
                .is_empty()
        );
    }

    #[test]
    fn empty_alternatives_exclude_zero_width_operands_and_cancelled_groups() {
        assert_eq!(
            inspect(r"(?x)(| a || b | )", 0).empty_alternatives(),
            [
                Span { start: 5, end: 6 },
                Span { start: 10, end: 11 },
                Span { start: 14, end: 15 },
            ]
        );
        assert_eq!(
            inspect("|", 0).empty_alternatives(),
            [Span { start: 0, end: 1 }]
        );
        for pattern in ["", "(()|a)", "(?:|a){0}b", "(?q)foo|", r"foo\|"] {
            assert!(
                inspect(pattern, 0).empty_alternatives().is_empty(),
                "{pattern}"
            );
        }
    }

    #[test]
    fn capture_facts_distinguish_conditional_and_cancelled_groups() {
        use CaptureParticipation::{Always, Conditional, Never};
        let facts = inspect("((a)|(b)?)(c){0}(d)", 0);
        assert_eq!(
            (0..=6)
                .map(|group| facts.capture_participation(group))
                .collect::<Vec<_>>(),
            [
                None,
                Some(Always),
                Some(Conditional),
                Some(Conditional),
                Some(Never),
                Some(Always),
                None
            ]
        );
    }

    #[test]
    fn finite_literal_branches_keep_search_anchors_and_case_policy() {
        let early = inspect(r"^pre|[x]$", 0).literal_branches().unwrap();
        let covered = inspect(r"\Aprefix\Z|^suffix$", 0)
            .literal_branches()
            .unwrap();
        assert!(
            covered
                .iter()
                .all(|branch| early.iter().any(|prior| prior.covers(branch)))
        );
        let substring = inspect("prefi", 0).literal_branches().unwrap();
        assert!(!early.iter().any(|prior| prior.covers(&substring[0])));
        for pattern in ["(?i)ab", "(?n)^ab", "a[bc]", "[[=a=]]", "a*", "a|"] {
            assert!(
                inspect(pattern, 0).literal_branches().is_none(),
                "{pattern}"
            );
        }
    }

    #[test]
    fn finite_literal_branches_expand_nested_alternatives_and_bound_growth() {
        let branches = inspect(r"\A(?:north|south)/(v1|v2)\Z", 0)
            .literal_branches()
            .unwrap();
        assert_eq!(
            branches
                .iter()
                .map(|branch| branch.text.as_str())
                .collect::<Vec<_>>(),
            ["north/v1", "north/v2", "south/v1", "south/v2"]
        );
        assert!(
            branches
                .iter()
                .all(|branch| branch.at_start && branch.at_end)
        );

        let branches = inspect("^(?:a|b){5}$", 0).literal_branches().unwrap();
        assert_eq!(branches.len(), 32);
        assert_eq!(branches[0].text, "aaaaa");
        assert_eq!(branches[31].text, "bbbbb");
        assert!(inspect("^(?:a|b){6}$", 0).literal_branches().is_none());
        assert!(inspect("^(?:a|b.)$", 0).literal_branches().is_none());
        assert!(inspect("^(?:a|^b){2}$", 0).literal_branches().is_none());
    }

    #[test]
    fn literal_predicate_requires_one_branch_to_cover_the_union() {
        for (pattern, text, at_start, at_end) in [
            ("(?:prefix|ref|refresh)", "ref", false, false),
            ("^pre|^prefix$", "pre", true, false),
            (r"\Aprefix\Z|^pre", "pre", true, false),
            ("^prefix$|fix$", "fix", false, true),
            (r"\Ax\Z|^[x]$", "x", true, true),
            ("^(?:ab){2}c$", "ababc", true, true),
            ("^/api/|^/api/(?:health|metrics)$", "/api/", true, false),
            ("x{3}", "xxx", false, false),
        ] {
            assert_eq!(
                inspect(pattern, 0).literal_predicate(),
                Some(LiteralBranch {
                    text: text.into(),
                    at_start,
                    at_end,
                }),
                "{pattern}"
            );
        }
        for pattern in [
            "pre|fix",
            "^pre|prefix$",
            "^prefix$|^pre$",
            "(?i)pre|prefix",
            "(?n)^pre|^prefix$",
            "pre[fx]|pre",
            "pre|",
            "(?:^a){2}",
            "a{1,2}",
            "a{0}",
            "(?:a|b){2}",
            "(?i)a{2}",
            "(?:a{255}){255}",
        ] {
            assert!(
                inspect(pattern, 0).literal_predicate().is_none(),
                "{pattern}"
            );
        }
    }

    #[test]
    fn repeat_evidence_uses_the_parsed_operands_and_bounds() {
        let facts = inspect("prefix(?:a+)+?suffix", 0);
        assert_eq!(
            facts.repetition_risk(),
            Some(RepetitionRisk {
                kind: RepetitionRiskKind::NestedVariableRepeat,
                span: Span { start: 10, end: 14 },
            })
        );
        for pattern in [
            "(red|blue)+",
            "(ab|ac)+",
            "(a|ab)+",
            "(a+){2}",
            "(?q)(a+)+",
            r"\(a\+\)\+",
        ] {
            assert_eq!(inspect(pattern, 0).repetition_risk(), None, "{pattern}");
        }
        let folded = inspect("(a|A)+", REG_ICASE);
        assert_eq!(
            folded.repetition_risk().unwrap().kind,
            RepetitionRiskKind::OverlappingAlternatives
        );
        assert!(inspect("(a|A)+", 0).repetition_risk().is_none());
    }

    #[test]
    fn repeated_alternatives_can_share_a_complete_sequence_of_shorter_branches() {
        for (pattern, operand) in [
            ("é(p|qr|pqr)+?end", "(p|qr|pqr)+?"),
            ("(?:[ab]|[cd]|ad)*", "(?:[ab]|[cd]|ad)*"),
        ] {
            let risk = inspect(pattern, 0).repetition_risk().unwrap();
            assert_eq!(risk.kind, RepetitionRiskKind::OverlappingAlternatives);
            assert_eq!(
                pattern
                    .chars()
                    .skip(risk.span.start)
                    .take(risk.span.end - risk.span.start)
                    .collect::<String>(),
                operand
            );
        }

        for pattern in ["(p|qr|pr)+", "(p|qr|pq)+", "(p|qr|pqr){2}"] {
            assert!(inspect(pattern, 0).repetition_risk().is_none(), "{pattern}");
        }
    }

    #[test]
    fn complete_shorter_branch_coverage_spends_the_shared_budget() {
        let p = CharSet::one(u32::from('p'), false, Characters::Tcl91);
        let q = CharSet::one(u32::from('q'), false, Characters::Tcl91);
        let r = CharSet::one(u32::from('r'), false, Characters::Tcl91);
        let long = [&p, &q, &r];
        let first = [&p];
        let last = [&q, &r];

        let mut budget = 5;
        assert!(!shorter_branches_cover(
            &long,
            &[&first, &last],
            &mut budget
        ));
        assert_eq!(budget, 0);

        let mut budget = 6;
        assert!(shorter_branches_cover(&long, &[&first, &last], &mut budget));
        assert_eq!(budget, 0);
    }

    #[test]
    fn adjacent_repeats_require_overlap_and_highlight_the_second_quantifier() {
        let pattern = "é[ab]+[bc]*?end";
        let risk = inspect(pattern, 0).repetition_risk().unwrap();
        let units: Vec<_> = pattern.chars().collect();
        assert_eq!(risk.kind, RepetitionRiskKind::AdjacentUnboundedRepeats);
        assert_eq!(units[risk.span.start..risk.span.end], ['*', '?']);
        for pattern in ["a+b*", "a+_a*", "[ab]+[bc]{2,4}", r"a+\+a*"] {
            assert!(inspect(pattern, 0).repetition_risk().is_none(), "{pattern}");
        }
    }

    #[test]
    fn locates_lookahead_openers_and_backreferences_in_pattern_units() {
        let pattern = r"é(a)(?=b(?!c))\1";
        let units: Vec<_> = pattern.chars().collect();
        let features: Vec<_> = inspect(pattern, 0)
            .features
            .into_iter()
            .map(|feature| {
                let text = units[feature.span.start..feature.span.end]
                    .iter()
                    .collect::<String>();
                (feature.kind, text)
            })
            .collect();
        assert_eq!(
            features,
            [
                (SyntaxFeatureKind::Lookahead, "(?=".to_owned()),
                (SyntaxFeatureKind::Lookahead, "(?!".to_owned()),
                (SyntaxFeatureKind::Backreference, r"\1".to_owned()),
            ]
        );
        assert!(inspect(r"\(\?=a\)", 0).features.is_empty());
    }

    #[test]
    fn exposes_cooked_atoms_and_structural_delimiters() {
        let facts = inspect(r"^\d{1,3}\.12$", 0);
        let elements = facts.linear_pattern().unwrap();
        let [
            LinearElement::Anchor(Anchor::Bol),
            LinearElement::Term(digit),
            LinearElement::Term(dot),
            ..,
        ] = elements.as_slice()
        else {
            panic!("unexpected elements: {elements:?}");
        };
        assert!(digit.is_ascii_digits());
        assert_eq!(
            digit.repetition,
            Repetition {
                min: 1,
                max: Some(3)
            }
        );
        assert_eq!(dot.kind, AtomKind::Literal(u32::from(b'.')));
        assert_eq!(dot.span, Span { start: 8, end: 10 });

        let path = inspect(r"\A/(?:alpha|beta)(?:[?]key=)?", 0);
        assert_eq!(path.first_required_character(), Some(u32::from(b'/')));
        assert_eq!(
            path.literal_requirement(u32::from(b'?')),
            LiteralRequirement::Optional
        );
        assert_eq!(
            path.literal_requirement(u32::from(b'=')),
            LiteralRequirement::Optional
        );
        assert!(path.linear_pattern().is_none());
    }
}
