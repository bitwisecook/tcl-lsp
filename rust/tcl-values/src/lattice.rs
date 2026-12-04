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
//! The SCCP constant-propagation lattice: what one variable read may hold.

use std::fmt;

use tcl_registry::value_transfer::{ExactValue, NumericValue};

/// Maximum number of values in a [`LatticeValue::ConstSet`] before widening to
/// [`LatticeValue::Overdefined`].
pub const MAX_CONSTSET_SIZE: usize = 32;

// SCCP constant propagation lattice

/// Kind of a constant-propagation lattice element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LatticeKind {
    /// Bottom — no information yet.
    Unknown,
    /// A single known constant value.
    Const,
    /// A small set of possible constant values.
    ConstSet,
    /// Top — value varies too much to track.
    Overdefined,
}

/// A Tcl value in the SCCP constant-propagation lattice.
///
/// Progression: `Unknown → Const(v) → ConstSet({v1, v2, …}) → Overdefined`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LatticeValue {
    /// No information.
    Unknown,
    /// A single known constant.
    Const(ConstValue),
    /// A small set of possible values (up to [`MAX_CONSTSET_SIZE`]).
    ConstSet(Vec<ConstValue>),
    /// Too many values to track.
    Overdefined,
}

/// A constant value in the SCCP lattice. Doubles compare by their bits,
/// since signed zero and NaN payloads are distinct lattice members.
#[derive(Clone)]
pub enum ConstValue {
    /// Numeric or boolean value whose text is materialised by the consumer.
    Number(NumericValue),
    /// String constant.
    String(LatticeText),
}

impl ConstValue {
    /// An integer constant.
    #[must_use]
    pub const fn int(value: i64) -> Self {
        Self::Number(NumericValue::Int(value))
    }

    /// A floating-point constant.
    #[must_use]
    pub const fn float(value: f64) -> Self {
        Self::Number(NumericValue::Float(value))
    }

    /// A boolean constant.
    #[must_use]
    pub const fn boolean(value: bool) -> Self {
        Self::Number(NumericValue::Bool(value))
    }
}

impl fmt::Debug for ConstValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(value) => fmt::Debug::fmt(value, formatter),
            Self::String(value) => formatter.debug_tuple("String").field(value).finish(),
        }
    }
}

impl PartialEq for ConstValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Number(NumericValue::Float(left)), Self::Number(NumericValue::Float(right))) => {
                left.to_bits() == right.to_bits()
            }
            (Self::Number(left), Self::Number(right)) => left == right,
            (Self::String(left), Self::String(right)) => left == right,
            _ => false,
        }
    }
}

impl Eq for ConstValue {}

/// Exact UTF-8 text in the contents lattice. Native representation and
/// release-dependent numeric readings require separate evidence at a read.
#[derive(Clone)]
pub struct LatticeText(ExactValue<String>);

impl LatticeText {
    /// The string's exact UTF-8 contents.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0.bytes
    }

    /// The exact value, for a consumer that reads it as bytes.
    #[must_use]
    pub fn into_exact(self) -> ExactValue<String> {
        self.0
    }
}

impl From<String> for LatticeText {
    fn from(text: String) -> Self {
        Self(ExactValue::utf8(text))
    }
}

impl From<&str> for LatticeText {
    fn from(text: &str) -> Self {
        Self::from(text.to_owned())
    }
}

impl fmt::Debug for LatticeText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.as_str(), formatter)
    }
}

impl PartialEq for LatticeText {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for LatticeText {}

impl LatticeValue {
    /// The bottom element.
    #[must_use]
    pub fn unknown() -> Self {
        Self::Unknown
    }

    /// The top element.
    #[must_use]
    pub fn overdefined() -> Self {
        Self::Overdefined
    }

    /// A single constant value.
    #[must_use]
    pub fn constant(value: ConstValue) -> Self {
        Self::Const(value)
    }

    /// A set of constant values (auto-widens if too large).
    #[must_use]
    pub fn constset(values: Vec<ConstValue>) -> Self {
        if values.len() > MAX_CONSTSET_SIZE {
            Self::Overdefined
        } else {
            Self::ConstSet(values)
        }
    }

    /// The lattice kind of this value.
    #[must_use]
    pub fn kind(&self) -> LatticeKind {
        match self {
            Self::Unknown => LatticeKind::Unknown,
            Self::Const(_) => LatticeKind::Const,
            Self::ConstSet(_) => LatticeKind::ConstSet,
            Self::Overdefined => LatticeKind::Overdefined,
        }
    }
}

/// Whether a value of lattice type `current` (with SCCP constant `const_value`,
/// if any) has an **uncommitted** intrep — a pure string with no cached typed
/// representation (`typePtr == NULL`).
///
/// `String` is always uncommitted (documented "pure string, no cached intrep").
/// A numeric type is uncommitted only when the value is a compile-time constant
/// (a constant-folded literal push); a runtime `expr` / `incr` result is a
/// committed numeric intrep. `List` / `Dict` / `Object` / `ByteArray` /
/// `Channel` are always committed. The shimmer pass's
/// `is_uncommitted_first_conversion` states the full contract.
#[must_use]
pub fn is_pure_intrep(current: tcl_registry::TclType, const_value: Option<&LatticeValue>) -> bool {
    match current {
        tcl_registry::TclType::String => true,
        tcl_registry::TclType::Int
        | tcl_registry::TclType::Double
        | tcl_registry::TclType::Boolean
        | tcl_registry::TclType::Numeric => const_value.and_then(const_string_forms).is_some(),
        tcl_registry::TclType::List
        | tcl_registry::TclType::Dict
        | tcl_registry::TclType::ByteArray
        | tcl_registry::TclType::Object
        | tcl_registry::TclType::Channel => false,
    }
}

/// The canonical Tcl string form(s) of an SCCP constant value, or `None` when it
/// is not known at compile time (unknown / top). A single [`Const`] yields one
/// form; a [`ConstSet`] — a small set of possible literals from a merge — yields
/// each, so a caller can require *all* of them to satisfy a predicate.
///
/// [`Const`]: LatticeValue::Const
/// [`ConstSet`]: LatticeValue::ConstSet
#[must_use]
pub fn const_string_forms(value: &LatticeValue) -> Option<Vec<std::borrow::Cow<'_, str>>> {
    match value {
        LatticeValue::Const(c) => Some(vec![const_value_string(c)]),
        LatticeValue::ConstSet(cs) => Some(cs.iter().map(const_value_string).collect()),
        LatticeValue::Unknown | LatticeValue::Overdefined => None,
    }
}

/// The canonical Tcl string form of one SCCP constant.
fn const_value_string(value: &ConstValue) -> std::borrow::Cow<'_, str> {
    match value {
        ConstValue::String(s) => std::borrow::Cow::Borrowed(s.as_str()),
        ConstValue::Number(NumericValue::Int(i)) => std::borrow::Cow::Owned(i.to_string()),
        ConstValue::Number(NumericValue::Bool(b)) => {
            std::borrow::Cow::Borrowed(if *b { "1" } else { "0" })
        }
        ConstValue::Number(NumericValue::Float(f)) => {
            std::borrow::Cow::Owned(tcl_syntax::number::format_double(*f))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lattice_value_kind() {
        assert_eq!(LatticeValue::unknown().kind(), LatticeKind::Unknown);
        assert_eq!(LatticeValue::overdefined().kind(), LatticeKind::Overdefined);
        assert_eq!(
            LatticeValue::constant(ConstValue::int(42)).kind(),
            LatticeKind::Const
        );
        assert_eq!(
            LatticeValue::constset(vec![ConstValue::int(1), ConstValue::int(2)]).kind(),
            LatticeKind::ConstSet
        );
    }

    #[test]
    fn constset_auto_widens() {
        let big: Vec<ConstValue> = (0..50).map(ConstValue::int).collect();
        assert_eq!(LatticeValue::constset(big).kind(), LatticeKind::Overdefined);
    }
}
