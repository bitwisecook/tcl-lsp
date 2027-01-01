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

//! The lines a braced word loses to its collapsed `\<newline>`s.

use std::ops::Range;
use std::rc::Rc;

/// Where a script's collapsed line continuations stood (C's `ContLineLoc`).
/// `info frame` counts the lines they took from the script; an error line
/// does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoldedLines(Rc<[usize]>);

impl FoldedLines {
    /// The continuations of the braced word `raw`, where it has any and the
    /// `rule` folds them.
    #[must_use]
    pub fn of_braced_word(raw: &[u8], rule: tcl_dialect::BraceBackslashNewline) -> Option<Self> {
        if !rule.folds() {
            return None;
        }
        Self::some(crate::backslash::collapse_brace_continuations_at(raw).1)
    }

    /// The lines folded ahead of `offset` in the collapsed text.
    #[must_use]
    pub fn before(&self, offset: usize) -> usize {
        self.0.partition_point(|&at| at < offset)
    }

    /// The continuations of the script at `range` in the collapsed text.
    #[must_use]
    pub fn within(&self, range: Range<usize>) -> Option<Self> {
        let start = range.start;
        Self::some(
            self.0[self.before(start)..self.before(range.end)]
                .iter()
                .map(|at| at - start)
                .collect(),
        )
    }

    fn some(at: Vec<usize>) -> Option<Self> {
        (!at.is_empty()).then(|| Self(at.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::BraceBackslashNewline;

    #[test]
    fn folded_lines_follow_the_collapsed_text() {
        let rule = BraceBackslashNewline::Folds;
        // `a  {b c}\nd`
        let folds = FoldedLines::of_braced_word(b"a \\\n  {b\\\n c}\nd", rule).unwrap();
        assert_eq!([0, 2, 3, 5, 6].map(|at| folds.before(at)), [0, 0, 1, 1, 2]);
        let nested = folds.within(4..7).unwrap();
        assert_eq!([1, 2].map(|at| nested.before(at)), [0, 1]);
        assert_eq!(folds.within(6..9), None);
        assert_eq!(FoldedLines::of_braced_word(b"a\nb", rule), None);
        assert_eq!(FoldedLines::of_braced_word(b"a\\\\\nb", rule), None);
    }
}
