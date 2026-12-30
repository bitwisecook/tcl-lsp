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

//! The operations of the `superclass`, `mixin`, `filter` and `variable` slots
//! of a `TclOO` definition, which both runtimes keep in lists of their own.

use tcl_dialect::TclVersion;

use crate::CmdError;

/// A slot of `oo::define` or `oo::objdefine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// `superclass ?className …?`
    Superclass,
    /// `mixin ?className …?`
    Mixin,
    /// `filter ?methodName …?`
    Filter,
    /// `variable ?name …?`
    Variable,
}

/// What a slot command does to the slot's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotOp {
    /// `-append`
    Append,
    /// `-appendifnew` (9.0)
    AppendIfNew,
    /// `-clear`
    Clear,
    /// `-prepend` (9.0)
    Prepend,
    /// `-remove` (9.0)
    Remove,
    /// `-set`
    Set,
}

/// Why a slot command's words are refused.
#[derive(Debug)]
pub enum SlotError {
    /// `-clear` was given words, so its usage is the command so far.
    ClearWords,
    /// Any other error.
    Failed(CmdError),
}

impl From<CmdError> for SlotError {
    fn from(error: CmdError) -> Self {
        Self::Failed(error)
    }
}

const OPERATIONS: [(&str, SlotOp); 6] = [
    ("-append", SlotOp::Append),
    ("-appendifnew", SlotOp::AppendIfNew),
    ("-clear", SlotOp::Clear),
    ("-prepend", SlotOp::Prepend),
    ("-remove", SlotOp::Remove),
    ("-set", SlotOp::Set),
];

impl SlotOp {
    fn is_in(self, release: TclVersion) -> bool {
        release >= TclVersion::V9_0 || matches!(self, Self::Append | Self::Clear | Self::Set)
    }

    /// Whether the operation puts its values in the list, which must then be
    /// valid ones.
    #[must_use]
    pub const fn adds(self) -> bool {
        !matches!(self, Self::Clear | Self::Remove)
    }

    /// The list that the operation makes of `current` with `values`.
    #[must_use]
    pub fn apply<T: Clone + PartialEq>(self, current: &[T], values: &[T]) -> Vec<T> {
        let (first, second): (&[T], &[T]) = match self {
            Self::Set => (values, &[]),
            Self::Clear => (&[], &[]),
            Self::Append | Self::AppendIfNew => (current, values),
            Self::Prepend => (values, current),
            Self::Remove => (current, &[]),
        };
        let mut list = first.to_vec();
        match self {
            Self::Remove => list.retain(|item| !values.contains(item)),
            Self::AppendIfNew => {
                for item in second {
                    if !list.contains(item) {
                        list.push(item.clone());
                    }
                }
            }
            _ => list.extend_from_slice(second),
        }
        list
    }
}

impl Slot {
    /// The operation that `words` ask for and its values: the slot's own where
    /// the first word names none.
    ///
    /// # Errors
    /// An unknown operation, or words after `-clear`.
    pub fn operation<W: AsRef<[u8]>>(
        self,
        words: &[W],
        release: TclVersion,
    ) -> Result<(SlotOp, &[W]), SlotError> {
        let default = match self {
            Self::Superclass | Self::Mixin => SlotOp::Set,
            Self::Filter | Self::Variable => SlotOp::Append,
        };
        let Some((word, values)) = words.split_first() else {
            return Ok((default, words));
        };
        let word = word.as_ref();
        if !word.starts_with(b"-") {
            return Ok((default, words));
        }
        let known = OPERATIONS.iter().filter(|(_, op)| op.is_in(release));
        match known.clone().find(|(name, _)| name.as_bytes() == word) {
            Some((_, SlotOp::Clear)) if !values.is_empty() => Err(SlotError::ClearWords),
            Some((_, op)) => Ok((*op, values)),
            None => {
                let names: Vec<&str> = known.map(|(name, _)| *name).collect();
                let choices = crate::prefix::tcloo_choice_list_bytes(&names);
                let word = String::from_utf8_lossy(word);
                let choices = String::from_utf8_lossy(&choices);
                Err(SlotError::Failed(CmdError::with_error_code(
                    format!("unknown method \"{word}\": must be {choices}"),
                    tcl_syntax::list::join_list(["TCL", "LOOKUP", "METHOD", &word]),
                )))
            }
        }
    }

    /// Check that `list`, the new value of a class slot, names no class twice.
    ///
    /// # Errors
    /// The slot's own report of a repeated class.
    pub fn check_unique<T: PartialEq>(
        self,
        list: &[T],
        release: TclVersion,
    ) -> Result<(), CmdError> {
        let what = match self {
            Self::Superclass => "superclass",
            Self::Mixin if release >= TclVersion::V9_0 => "mixin",
            _ => return Ok(()),
        };
        let mut items = list.iter().enumerate();
        if items.any(|(index, item)| list[..index].contains(item)) {
            return Err(CmdError::with_error_code(
                format!("class should only be a direct {what} once"),
                "TCL OO REPETITIOUS",
            ));
        }
        Ok(())
    }
}

/// Check a name that a `variable` slot is to declare.
///
/// # Errors
/// The report of a qualified name, or of an array element.
pub fn check_declared_variable(name: &[u8]) -> Result<(), CmdError> {
    let what = if name.windows(2).any(|pair| pair == b"::") {
        "contain namespace separators"
    } else if name.contains(&b'(') && name.ends_with(b")") {
        "refer to an array element"
    } else {
        return Ok(());
    };
    let name = String::from_utf8_lossy(name);
    Err(CmdError::with_error_code(
        format!("invalid declared variable name \"{name}\": must not {what}"),
        "TCL OO BAD_DECLVAR",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operations_follow_the_release() {
        let words = ["-prepend", "A"];
        let slot = Slot::Mixin.operation(&words, TclVersion::V9_0);
        assert!(matches!(slot, Ok((SlotOp::Prepend, ["A"]))));
        let Err(SlotError::Failed(error)) = Slot::Mixin.operation(&words, TclVersion::V8_6) else {
            panic!("8.6 has no -prepend");
        };
        assert_eq!(
            error.message(),
            "unknown method \"-prepend\": must be -append, -clear or -set"
        );
    }

    #[test]
    fn plain_words_use_the_slots_own_operation() {
        let release = TclVersion::V9_0;
        let default = |slot: Slot| slot.operation(&["x"], release).expect("plain word").0;
        assert_eq!(default(Slot::Superclass), SlotOp::Set);
        assert_eq!(default(Slot::Variable), SlotOp::Append);
    }

    #[test]
    fn each_operation_edits_the_list() {
        let edit = |op: SlotOp| op.apply(&["a", "b"], &["b", "c"]);
        assert_eq!(edit(SlotOp::Set), ["b", "c"]);
        assert_eq!(edit(SlotOp::Append), ["a", "b", "b", "c"]);
        assert_eq!(edit(SlotOp::AppendIfNew), ["a", "b", "c"]);
        assert_eq!(edit(SlotOp::Prepend), ["b", "c", "a", "b"]);
        assert_eq!(edit(SlotOp::Remove), ["a"]);
        assert!(edit(SlotOp::Clear).is_empty());
    }
}
