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

//! Version windows over argument count constraints. [`Arity`] and
//! [`ArityCount`] are owned by `tcl-native-model` and re-exported here.

pub use tcl_native_model::arity::{Arity, ArityCount};

/// One version window of a signature that changed across its owning package's
/// releases.
///
/// A command whose signature grew an argument in 3.0 has two shapes, and which
/// one applies is a fact about the *resolved package floor*, not about the call
/// site. Before this existed the registry could hold only one [`Arity`], so a
/// library with a versioned signature either warned wrongly on old-pinned code
/// or stayed silent on new-pinned code.
///
/// Windows live beside the single `arity` field rather than replacing it: an
/// empty window list means "this signature never changed", which is the case
/// for almost every shipped spec, and the single `arity` remains the unbounded
/// default. See [`select`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArityWindow {
    /// The releases of the owning package this shape applies to.
    pub lifecycle: crate::lifecycle::Lifecycle,
    /// The signature shape in that window — the whole shape, including
    /// [`Arity::step`] and [`Arity::also_exact`], not just `min`/`max`.
    pub arity: Arity,
}

impl ArityWindow {
    /// Select the window that applies at `target`, or `None` when no window
    /// covers it — including the common case of an empty `windows` list.
    ///
    /// Deliberately the *first* covering window in declaration order rather
    /// than the narrowest or the newest: overlapping windows are a declaration
    /// error the loader notices and the shipped-spec sweep rejects outright, so
    /// by the time selection runs at most one window can legitimately cover any
    /// release. Taking the first keeps the behaviour of a malformed pack
    /// predictable (it degrades to whichever shape the author wrote first)
    /// instead of depending on a comparison between shapes that were never
    /// meant to overlap.
    ///
    /// An unresolved `target` selects nothing: with no floor there is no basis
    /// to prefer one shape over another, and the caller falls back to the
    /// unversioned `arity` — the same "no version known ⇒ do not gate" rule the
    /// rest of the lifecycle machinery follows.
    #[must_use]
    pub fn select(windows: &[Self], target: Option<&str>) -> Option<Self> {
        target?;
        windows
            .iter()
            .find(|window| window.lifecycle.available_at(target))
            .copied()
    }

    /// Whether two windows can both apply to some release.
    ///
    /// Used by the loader notice and the shipped-spec sweep. Two windows
    /// overlap when neither is wholly retired before the other is introduced;
    /// a window with no declared bounds overlaps everything, which is why a
    /// second unbounded window is always an error.
    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.lifecycle.overlaps(other.lifecycle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a window introduced at `from`, retired at `to` (exclusive).
    fn window(from: Option<&'static str>, to: Option<&'static str>, arity: Arity) -> ArityWindow {
        ArityWindow {
            lifecycle: crate::lifecycle::Lifecycle {
                introduced: from,
                deprecated: None,
                retired: to,
                deprecation_fix: None,
            },
            arity,
        }
    }

    #[test]
    fn no_windows_selects_nothing() {
        assert_eq!(ArityWindow::select(&[], Some("3.0")), None);
    }

    #[test]
    fn an_unresolved_floor_selects_nothing() {
        // No floor means no basis to prefer a shape; the caller falls back to
        // the unversioned `arity` rather than guessing a window.
        let windows = [window(None, None, Arity::exact(2))];
        assert_eq!(ArityWindow::select(&windows, None), None);
    }

    #[test]
    fn the_window_covering_the_floor_is_selected() {
        let windows = [
            window(None, Some("3.0"), Arity::exact(2)),
            window(Some("3.0"), None, Arity::exact(3)),
        ];
        // Below the change: the old shape.
        assert_eq!(
            ArityWindow::select(&windows, Some("2.4")).map(|w| w.arity),
            Some(Arity::exact(2))
        );
        // At the change: retirement is exclusive, so 3.0 is the new shape.
        assert_eq!(
            ArityWindow::select(&windows, Some("3.0")).map(|w| w.arity),
            Some(Arity::exact(3))
        );
        // Above: still the new shape.
        assert_eq!(
            ArityWindow::select(&windows, Some("4.1")).map(|w| w.arity),
            Some(Arity::exact(3))
        );
    }

    #[test]
    fn a_deprecated_window_still_applies() {
        // Deprecated is available — a signature can be discouraged without
        // having changed yet, and gating on it would report the wrong shape.
        let mut w = window(Some("1.0"), None, Arity::exact(2));
        w.lifecycle.deprecated = Some("2.0");
        assert_eq!(
            ArityWindow::select(&[w], Some("2.5")).map(|w| w.arity),
            Some(Arity::exact(2))
        );
    }

    #[test]
    fn a_floor_below_every_window_selects_nothing() {
        let windows = [window(Some("3.0"), None, Arity::exact(3))];
        assert_eq!(ArityWindow::select(&windows, Some("1.0")), None);
    }

    #[test]
    fn adjacent_windows_do_not_overlap_but_straddling_ones_do() {
        let old = window(None, Some("3.0"), Arity::exact(2));
        let new = window(Some("3.0"), None, Arity::exact(3));
        assert!(
            !old.overlaps(new),
            "retirement is exclusive, so [.., 3.0) and [3.0, ..) are adjacent"
        );
        assert!(!new.overlaps(old), "overlap is symmetric");

        let straddling = window(Some("2.0"), None, Arity::exact(4));
        assert!(
            old.overlaps(straddling),
            "2.0 falls inside [.., 3.0), so both windows claim it"
        );

        // Two unbounded windows always overlap — the shape a pack hits by
        // declaring a second `arity` row and forgetting its lifecycle.
        let a = window(None, None, Arity::exact(1));
        let b = window(None, None, Arity::exact(2));
        assert!(a.overlaps(b));
    }
}
