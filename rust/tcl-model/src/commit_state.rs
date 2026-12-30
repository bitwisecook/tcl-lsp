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

//! The commitment state of one value at one program point: the bounded
//! must/may pair the committed-intrep dataflow carries per value version.
//!
//! The dataflow itself lives in the compiler; this lattice element lives
//! here so declaration binding can seed a commitment without depending on
//! the optimiser-side pass.

use tcl_lexer::Span;
use tcl_registry::TclType;
use tcl_syntax::value::ValueRepresentation;

/// Upper bound on the tracked may-set — a value committed to more than this
/// many distinct intreps across paths widens to "unknown" (never fires).
pub const MAX_MAY_TYPES: usize = 3;

/// The commitment state of one SSA value at one program point.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommitState {
    /// Intreps the value may have committed on **some** path here (bounded by
    /// [`MAX_MAY_TYPES`]; empty ⇒ still pure on every path).
    may: Vec<TclType>,
    /// True when **every** executable path here has committed some intrep.
    all_committed: bool,
    /// True when the may-set overflowed — the state is unknown and must never
    /// drive a warning.
    overflowed: bool,
    /// Earliest site that committed an intrep, for "first converted here"
    /// related info.
    first_span: Option<Span>,
}

impl CommitState {
    /// Reconcile replayed commitment with the actual captured physical read.
    /// A current native representation supersedes a version's earlier use;
    /// equal bytes and an unchanged SSA version do not preserve its intrep.
    /// Closed container possibilities remain cost-only May facts. Missing
    /// physical evidence cannot recover a stale container commitment.
    ///
    /// `alternatives`, when present, answers whether the closed container
    /// alternatives include a representation.
    #[must_use]
    pub fn at_captured_representation_with(
        mut self,
        representation: Option<ValueRepresentation>,
        alternatives: Option<impl Fn(ValueRepresentation) -> bool>,
        already_numeric: bool,
    ) -> Self {
        let current = match representation {
            Some(ValueRepresentation::List) => Some(TclType::List),
            Some(ValueRepresentation::Dict) => Some(TclType::Dict),
            Some(ValueRepresentation::String) => return Self::pure(),
            None | Some(ValueRepresentation::Unknown) => None,
        };
        if let Some(current) = current {
            let first_span = (self.single_committed() == Some(current))
                .then_some(self.first_span)
                .flatten();
            return Self::committed(current, first_span);
        }
        if let Some(alternatives) = alternatives {
            let may: Vec<TclType> = [
                (ValueRepresentation::List, TclType::List),
                (ValueRepresentation::Dict, TclType::Dict),
            ]
            .into_iter()
            .filter_map(|(representation, ty)| alternatives(representation).then_some(ty))
            .collect();
            // Every path converted the value, and the captured alternatives
            // are the types those conversions chose: each path still pays.
            let all_committed = self.all_committed
                && !self.overflowed
                && !alternatives(ValueRepresentation::String)
                && self.may.len() == may.len()
                && may.iter().all(|ty| self.may.contains(ty));
            return Self {
                may,
                all_committed,
                overflowed: false,
                first_span: None,
            };
        }
        if self
            .may
            .iter()
            .any(|ty| matches!(ty, TclType::List | TclType::Dict))
        {
            self.all_committed = false;
            self.may
                .retain(|ty| !matches!(ty, TclType::List | TclType::Dict));
            self.first_span = None;
        }
        if !already_numeric
            && self.may.iter().any(|ty| {
                matches!(
                    ty,
                    TclType::Int | TclType::Double | TclType::Numeric | TclType::Boolean
                )
            })
        {
            self.all_committed = false;
            self.may.retain(|ty| {
                !matches!(
                    ty,
                    TclType::Int | TclType::Double | TclType::Numeric | TclType::Boolean
                )
            });
            self.first_span = None;
        }
        self
    }

    /// The pure (uncommitted-on-every-path) state.
    #[must_use]
    pub fn pure() -> Self {
        Self::default()
    }

    /// The unknown state: any representation may have been installed, so it
    /// never drives a warning (an exceptional edge partway through a
    /// command's reads, for example).
    #[must_use]
    pub fn unknown() -> Self {
        Self {
            overflowed: true,
            ..Self::default()
        }
    }

    /// A state committed to `t` on every path.
    #[must_use]
    pub fn committed(t: TclType, span: Option<Span>) -> Self {
        Self {
            may: vec![t],
            all_committed: true,
            overflowed: false,
            first_span: span,
        }
    }

    /// Record a read of this value at a position requiring intrep `t`: the
    /// runtime converts (or the command errors and execution stops), so the
    /// post-state is committed to exactly `t` on the paths through here.
    ///
    /// **Unless the value already satisfies the read.** A numeric-family
    /// intrep is read in place by the whole `Tcl_Get*FromObj` family, so a
    /// compatible read installs nothing and the cached representation
    /// survives it — verified on tclsh 8.6.16: after
    /// `set d [expr {1.0 + 1.5}]`, `expr {$d && 1}` leaves `d` holding the
    /// very same `tclDoubleType` intrep, and a later `incr d` therefore still
    /// raises `expected integer but got "2.5"`. Overwriting the state with
    /// the *expectation* rather than keeping the *representation* lost that:
    /// the pair was recorded as Boolean, which `must_pay(Int)` then found
    /// integer-compatible, and the genuine `Double` → `Int` mismatch went
    /// unreported.
    pub fn commit(&mut self, t: TclType, span: Span) {
        if self.first_span.is_none() {
            self.first_span = Some(span);
        }
        if self.satisfies(t) {
            return;
        }
        self.may.clear();
        self.may.push(t);
        self.all_committed = true;
        self.overflowed = false;
    }

    /// Whether every intrep this value may hold already answers a read
    /// requiring `t` without converting — the condition under which
    /// [`Self::commit`] leaves the state alone. The inverse of
    /// [`Self::must_pay`] over the *whole* may-set rather than its negation:
    /// `must_pay` asks "does every path pay?", this asks "does no path pay?",
    /// and a mixed state answers neither.
    fn satisfies(&self, t: TclType) -> bool {
        self.all_committed
            && !self.overflowed
            && !self.may.is_empty()
            && self
                .may
                .iter()
                .all(|&c| c == t || is_numeric_compatible(c, t))
    }

    /// Whether **every** executable path to this point pays a conversion for a
    /// read requiring `expected` — committed on all paths, and no possible
    /// committed intrep satisfies the requirement (numeric-family intreps are
    /// interchangeable, mirroring the detectors' compatibility rule).
    #[must_use]
    pub fn must_pay(&self, expected: TclType) -> bool {
        self.all_committed
            && !self.overflowed
            && !self.may.is_empty()
            && !self
                .may
                .iter()
                .any(|&t| t == expected || is_numeric_compatible(t, expected))
    }

    /// The single committed intrep when exactly one is possible — the precise
    /// `from_type` for a fired warning.
    #[must_use]
    pub fn single_committed(&self) -> Option<TclType> {
        (self.all_committed && !self.overflowed && self.may.len() == 1).then(|| self.may[0])
    }

    /// The single intrep the value *may* have committed, even when some path
    /// is still pure — the steady-state rep of a loop-carried value whose
    /// entry re-joins the pure preheader each iteration (`llength $l` /
    /// `dict size $l` alternating: at the `llength`, `may = {Dict}` from the
    /// back edge though the first iteration arrives pure).
    #[must_use]
    pub fn single_may(&self) -> Option<TclType> {
        (!self.overflowed && self.may.len() == 1).then(|| self.may[0])
    }

    /// The committed intreps possibly held here, for the path-dependent
    /// wording of a merge-of-different-commitments warning.
    #[must_use]
    pub fn may_types(&self) -> &[TclType] {
        if self.overflowed { &[] } else { &self.may }
    }

    /// The site that first committed an intrep, when known.
    #[must_use]
    pub fn first_span(&self) -> Option<Span> {
        self.first_span
    }

    /// Join with another predecessor's exit state (control-flow merge): the
    /// may-sets union (bounded), and the value is all-paths-committed only when
    /// both sides are.
    pub fn join(&mut self, other: &Self) {
        self.all_committed &= other.all_committed;
        self.overflowed |= other.overflowed;
        for &t in &other.may {
            if !self.may.contains(&t) {
                if self.may.len() >= MAX_MAY_TYPES {
                    self.overflowed = true;
                    break;
                }
                self.may.push(t);
            }
        }
        self.first_span = match (self.first_span, other.first_span) {
            (Some(a), Some(b)) => Some(if b.start() < a.start() { b } else { a }),
            (a, b) => a.or(b),
        };
    }
}

/// Return `true` when the two types are numerically compatible — i.e. a
/// value of type `current` used in a context expecting `expected` would
/// not cause a shimmer.
///
/// Tcl's runtime treats `Int`, `Double`, `Boolean`, and `Numeric` as
/// interchangeable in arithmetic and boolean contexts; no intrep conversion
/// is needed. `Tcl_GetNumberFromObj` and `Tcl_GetBooleanFromObj` both read a
/// cached `tclDoubleType` intrep in place, and `Tcl_GetDoubleFromObj` widens
/// a cached int / boolean intrep without replacing it (tclsh 8.6 / 9.0
/// verified: `set u [expr {1.0 + 1.5}]; expr {$u * 2}` and `expr {$u && 1}`
/// both leave `u` a double; `set n [expr {1 + 2}]; expr {$n * 1.5}` leaves
/// `n` an int).
///
/// The one direction left out is `Double` → `Int`. Tcl never accepts a
/// double where an integer is required, so the read either errors (`incr`,
/// `string index`) or genuinely re-represents on the way to the error
/// (`lindex {a b c d} $d` with `$d` = 2.0 replaces the double intrep) — in
/// neither case is it a free numeric read.
#[must_use]
pub fn is_numeric_compatible(current: TclType, expected: TclType) -> bool {
    use TclType::{Boolean, Double, Int, Numeric};
    if current == expected {
        return true;
    }
    matches!(
        (current, expected),
        (Int | Double | Numeric, Boolean)
            | (Boolean | Numeric, Int)
            | (Int | Boolean | Double, Numeric)
            | (Int | Boolean | Numeric, Double)
    )
}
