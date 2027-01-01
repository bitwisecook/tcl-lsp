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

//! Where scripts and literal words are written (TIP 280).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

use tcl_syntax::folded_lines::FoldedLines;

/// The lines ahead of a script, and the ones it folds itself. `info frame`
/// counts a folded line, and an error's line does not.
#[derive(Clone, Default)]
pub(crate) struct ScriptPlace {
    /// The lines ahead of the script, without the folded ones.
    pub(crate) line_base: u32,
    /// The folded lines ahead of the script.
    pub(crate) folded: u32,
    /// The lines the script folds.
    pub(crate) folds: Option<FoldedLines>,
}

impl ScriptPlace {
    /// The folded lines ahead of `offset` in the script.
    pub(crate) fn folded_before(&self, offset: usize) -> u32 {
        let inside = self.folds.as_ref().map_or(0, |folds| folds.before(offset));
        self.folded + inside as u32
    }

    /// The place of the script at `range`, `lines` below the start of this one.
    pub(crate) fn within(&self, lines: u32, range: Range<usize>) -> Self {
        Self {
            line_base: self.line_base + lines,
            folded: self.folded_before(range.start),
            folds: self.folds.as_ref().and_then(|folds| folds.within(range)),
        }
    }
}

/// Where a script or a literal word is written.
#[derive(Clone, Default)]
pub(crate) struct ScriptOrigin {
    pub(crate) file: Option<Rc<[u8]>>,
    pub(crate) place: ScriptPlace,
    /// Whether it counts the lines of a procedure's body that no file holds.
    pub(crate) in_procedure: bool,
}

impl ScriptOrigin {
    /// The origin of a script that counts its own lines.
    pub(crate) fn relative(folds: Option<FoldedLines>) -> Self {
        Self {
            place: ScriptPlace {
                folds,
                ..ScriptPlace::default()
            },
            ..Self::default()
        }
    }

    /// Where the element `index` of the list `text`, which starts here, does.
    /// `None` for an element that is no literal.
    pub(crate) fn list_element(&self, text: &[u8], index: usize) -> Option<Self> {
        let text = core::str::from_utf8(text).ok()?;
        let mut element = tcl_syntax::list::find_element(text, 0).ok()??;
        for _ in 0..index {
            element = tcl_syntax::list::find_element(text, element.next).ok()??;
        }
        if !element.literal {
            return None;
        }
        let ahead = &text.as_bytes()[..element.value.start];
        let lines = ahead.iter().filter(|&&byte| byte == b'\n').count();
        Some(Self {
            place: self.place.within(lines as u32, element.value),
            ..self.clone()
        })
    }
}

/// How many literals keep their folded lines.
const NOTED_LITERALS: usize = 4096;

/// The folded lines of literal words, by the word's text: C keeps them with
/// the value, so they follow it into a variable and the `eval` of that
/// variable.
#[derive(Default)]
pub(crate) struct FoldedLiterals {
    noted: Cell<bool>,
    lines: RefCell<HashMap<(u64, usize), FoldedLines>>,
}

impl FoldedLiterals {
    fn key(text: &[u8]) -> (u64, usize) {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        (hasher.finish(), text.len())
    }

    pub(crate) fn note(&self, text: &[u8], folds: &FoldedLines) {
        self.noted.set(true);
        let mut lines = self.lines.borrow_mut();
        if lines.len() >= NOTED_LITERALS {
            lines.clear();
        }
        lines.insert(Self::key(text), folds.clone());
    }

    pub(crate) fn get(&self, text: &[u8]) -> Option<FoldedLines> {
        if !self.noted.get() {
            return None;
        }
        self.lines.borrow().get(&Self::key(text)).cloned()
    }
}
