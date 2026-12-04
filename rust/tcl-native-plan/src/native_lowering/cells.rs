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

//! Variable cells: the cell-storage lattice (plan §3.4) and the native
//! *shadow* of a cell's value that lets values stay native between the
//! statements that write and read them.
//!
//! A top-level script keeps every variable as a named runtime cell that is
//! written at the statement defining it (a hosted module must leave its
//! globals observable). What the native tier elides is the *read back*: when
//! no trace, no invocation, and no other observer can reach the cell between
//! its write and a later read, the later read reuses the NLIR value that was
//! written. That value is the cell's shadow.
//!
//! Shadows are tracked per block. They flow along an edge only when the
//! successor has exactly that one predecessor and is not a loop header, so a
//! join or a back edge never sees a shadow from just one of its paths.
//!
//! This module is also the **single owner** of "which cell does this statically
//! spelled name denote" for every backend ([`cell_place`]); a `$…` / `${…}`
//! word's cell is `tcl_values::references::variable_word_place`. Both are
//! built on the `tcl_syntax::naming` split rules, so no backend re-parses an
//! argument's compatibility text for itself.

use std::collections::BTreeMap;

use super::ir::NativeValueId;
use tcl_analysis::executable_ir::CellReference;
use tcl_values::references::{CellPlace, has_substitution};

/// Symbolic cell selected by a completed variable-name datum. It supplies no
/// current frame, physical cell, successful store or observer closure.
#[doc(hidden)]
#[must_use]
pub fn name_data_place(name: &str) -> Option<CellPlace> {
    if name.contains('\0') {
        return None;
    }
    Some(tcl_syntax::naming::split_element_ref(name).map_or_else(
        || CellPlace::Named {
            name: name.to_owned(),
        },
        |(root, key)| CellPlace::Element {
            name: root.to_owned(),
            key: key.to_owned(),
        },
    ))
}

/// The cell a statically spelled variable **name** denotes, or `None` when the
/// name is computed at run time.
///
/// `braced` is the source token's brace-literal flag: a braced name word
/// suppresses substitution, so `{a($k)}` names a literal element of `a`.
pub(crate) fn cell_place(name: &str, braced: bool) -> Option<CellPlace> {
    match CellReference::from_name(name, braced) {
        CellReference::Named {
            name: base,
            element,
        } => {
            if !element {
                return Some(CellPlace::Named { name: base });
            }
            let (_, key) = tcl_syntax::naming::split_array_name_braced(name, braced);
            let key = key?;
            if !braced && has_substitution(key) {
                return None;
            }
            Some(CellPlace::Element {
                name: base,
                key: key.to_owned(),
            })
        }
        CellReference::Computed => None,
    }
}

/// Where a cell lives — the cell-storage lattice element decided for a
/// function's variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CellStorage {
    /// No runtime cell: the value lives only in NLIR values.
    Register,
    /// An indexed runtime slot whose name is bound lazily.
    Slot(u32),
    /// A named runtime cell; traces and introspection see it.
    Cell,
    /// A cell linked to another frame's cell (`upvar`/`global` target).
    Linked,
}

impl CellStorage {
    /// Stable Explorer spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Register => "register",
            Self::Slot(_) => "slot",
            Self::Cell => "cell",
            Self::Linked => "linked",
        }
    }
}

/// The native shadows live in one block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShadowState {
    shadows: BTreeMap<CellPlace, NativeValueId>,
    // Candidates cannot answer `read`: only the synchronous runtime operation
    // can validate their current object, cache, frame and observer premises.
    cached_increments: BTreeMap<CellPlace, (NativeValueId, NativeValueId)>,
}

impl ShadowState {
    /// The value a read of `place` may reuse instead of reading the cell.
    #[must_use]
    pub fn read(&self, place: &CellPlace) -> Option<NativeValueId> {
        self.shadows.get(place).copied()
    }

    /// Record that `place` now holds `value`.
    ///
    /// A whole-variable write invalidates every element shadow of the same
    /// base name, and an element write invalidates the whole-variable shadow.
    pub fn write(&mut self, place: CellPlace, value: NativeValueId) {
        let base = place.base().to_owned();
        self.shadows
            .retain(|shadowed, _| shadowed.base() != base || shadowed == &place);
        self.cached_increments
            .retain(|other, _| other.base() != base);
        self.shadows.insert(place, value);
    }

    /// Forget every shadow of `base` and its elements.
    pub fn forget_base(&mut self, base: &str) {
        self.shadows.retain(|shadowed, _| shadowed.base() != base);
        self.cached_increments
            .retain(|place, _| place.base() != base);
    }

    /// Forget every shadow: an observer may have reached any cell.
    pub fn clobber(&mut self) {
        self.shadows.clear();
        self.cached_increments.clear();
    }

    /// Keep only the shadows this state and `other` agree on.
    ///
    /// The merge for a conditionally executed arm: an entry survives only when
    /// both paths reach it with the same value, so a shadow an arm established
    /// (whose defining operation the other path never runs) and one an arm
    /// invalidated are both dropped.
    pub fn intersect(&mut self, other: &Self) {
        self.shadows
            .retain(|place, value| other.shadows.get(place) == Some(value));
        self.cached_increments
            .retain(|place, value| other.cached_increments.get(place) == Some(value));
    }

    pub(super) fn cached_increment(
        &self,
        place: &CellPlace,
    ) -> Option<(NativeValueId, NativeValueId)> {
        self.cached_increments.get(place).copied()
    }

    pub(super) fn remember_cached_increment(
        &mut self,
        place: CellPlace,
        receiver: NativeValueId,
        integer: NativeValueId,
    ) {
        self.forget_base(place.base());
        self.cached_increments.insert(place, (receiver, integer));
    }

    pub(super) fn forget_cached_increments(&mut self) {
        self.cached_increments.clear();
    }

    /// Whether no shadow is held.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.shadows.is_empty() && self.cached_increments.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersect_keeps_only_shadows_both_paths_agree_on() {
        let place = |name: &str| CellPlace::Named {
            name: name.to_owned(),
        };
        let mut taken = ShadowState::default();
        taken.write(place("a"), NativeValueId(1));
        taken.write(place("b"), NativeValueId(2));
        taken.write(place("c"), NativeValueId(3));
        let mut other = ShadowState::default();
        other.write(place("a"), NativeValueId(1));
        other.write(place("b"), NativeValueId(9));
        taken.intersect(&other);
        assert_eq!(taken.read(&place("a")), Some(NativeValueId(1)));
        assert_eq!(taken.read(&place("b")), None, "values disagree");
        assert_eq!(taken.read(&place("c")), None, "only one path has it");
    }

    #[test]
    fn element_and_whole_shadows_invalidate_each_other() {
        let mut state = ShadowState::default();
        let whole = CellPlace::Named {
            name: "a".to_owned(),
        };
        let element = CellPlace::Element {
            name: "a".to_owned(),
            key: "k".to_owned(),
        };
        state.write(whole.clone(), NativeValueId(1));
        assert_eq!(state.read(&whole), Some(NativeValueId(1)));
        state.write(element.clone(), NativeValueId(2));
        assert_eq!(state.read(&whole), None);
        assert_eq!(state.read(&element), Some(NativeValueId(2)));
        state.write(whole.clone(), NativeValueId(3));
        assert_eq!(state.read(&element), None);
        state.forget_base("a");
        assert!(state.is_empty());
    }

    /// A braced name word is a literal, so `{a(b)}` is the element `a(b)` and
    /// `{a($k)}` its literal key — while the same text unbraced substitutes.
    #[test]
    fn name_words_split_elements_through_the_shared_rule() {
        assert_eq!(
            cell_place("a", false),
            Some(CellPlace::Named {
                name: "a".to_owned()
            })
        );
        assert_eq!(
            cell_place("a(b)", false),
            Some(CellPlace::Element {
                name: "a".to_owned(),
                key: "b".to_owned(),
            })
        );
        assert_eq!(
            cell_place("a($k)", true),
            Some(CellPlace::Element {
                name: "a".to_owned(),
                key: "$k".to_owned(),
            })
        );
        assert_eq!(cell_place("a($k)", false), None);
        assert_eq!(cell_place("", true), None);
    }

    #[test]
    fn completed_name_places_preserve_data_without_variable_word_grammar() {
        for value in ["", "$name", "[name]", "a(b)c"] {
            assert_eq!(
                name_data_place(value),
                Some(CellPlace::Named {
                    name: value.to_owned()
                })
            );
        }
        for (value, name, key) in [
            ("a($key)", "a", "$key"),
            ("($key)", "", "$key"),
            ("()", "", ""),
        ] {
            assert_eq!(
                name_data_place(value),
                Some(CellPlace::Element {
                    name: name.to_owned(),
                    key: key.to_owned()
                })
            );
        }
        assert_eq!(name_data_place("nul\0name"), None);
    }

    #[test]
    fn places_spell_themselves_as_tcl_does() {
        assert_eq!(
            CellPlace::Element {
                name: "a".to_owned(),
                key: "k".to_owned()
            }
            .spelling(),
            "a(k)"
        );
        assert_eq!(CellStorage::Slot(3).as_str(), "slot");
    }
}
