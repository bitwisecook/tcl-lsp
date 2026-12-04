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

//! Tcl list values: a literal list split into its elements' values.

/// Split a list like the compiler's raw `split_list_simple`, but return each
/// element's decoded *value*: braced words are kept verbatim while quoted and bare words are run
/// through backslash substitution. This is what the runtime `list` command sees
/// as its arguments, so constant-folding `[list …]` must decode the same way
/// (e.g. `"\x00"` → a NUL byte) before re-quoting each element.
///
/// Thin wrapper over the shared grammar
/// [`tcl_syntax::list::split_list_lenient`], whose literal/decoded policy (brace
/// verbatim, else `backslash_subst`) is exactly this.
///
/// Shared with SCCP's `foreach`/`lmap` constant-folding: iterating a literal
/// list must split it with Tcl list semantics — `{a {b c} d}` is three
/// elements (`a`, `b c`, `d`), not four whitespace runs — so the loop variable
/// folds to the right CONSTSET.
#[must_use]
pub fn split_list_values(text: &str, rules: tcl_syntax::word_rules::WordValueRules) -> Vec<String> {
    rules
        .split_list_tolerant(text)
        .into_iter()
        .map(std::borrow::Cow::into_owned)
        .collect()
}
