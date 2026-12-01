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

mod callback_replay;
mod command_heads;
mod destructive_files;
mod irules_sinks;
mod lattice;
mod numeric_coercion;
mod propagation;
mod source_reads;
mod word_taint;

use super::*;

/// Shared substitution inventories preserve name and lexical boundaries.
mod arg_var_names_vs_vars_in_word {
    use super::*;

    /// FP fixed, doubled escape: `\\$foo` is an escaped backslash
    /// (literal `\`) followed by a live, unescaped `$foo` — the
    /// variable reference still must be found.
    #[test]
    fn double_backslash_then_live_var_is_still_found() {
        assert_eq!(
            arg_var_names("\\\\$foo", tcl_dialect::BracedVarStyle::default()),
            HashSet::from(["foo".to_owned()])
        );
    }

    /// TN: plain literal text with no `$` sigil at all.
    #[test]
    fn no_dollar_sigil_is_empty() {
        assert_eq!(
            arg_var_names("hello world", tcl_dialect::BracedVarStyle::default()).len(),
            0
        );
    }
}
