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

mod partial_redundancies;
mod statement_occurrences;
mod value_table;

/// The default document's `${…}` close rule — these unit tests build no
/// dialect profile, so they exercise the same style the lexer would use.
fn fixture_config(release: &str) -> tcl_lexer::LexerConfig {
    tcl_lexer::LexerConfig::for_profile(Some(tcl_dialect::DialectProfile::find(release).unwrap()))
}

use super::*;

fn entry(key: &[&str], block: &str, idx: usize) -> ValueEntry {
    let key_owned: ExprKey = key.iter().map(|s| (*s).into()).collect();
    ValueEntry {
        key: key_owned.clone(),
        block: block.into(),
        statement_index: idx,
        span: Span::new(0, 0),
        expression_text: key_owned.join(" "),
    }
}

// Canonicalisation + messages.

/// A bare SSA shell (no blocks) for tests that only need the variable
/// interner to resolve canonicalisation names.
fn bare_ssa() -> SsaFunction {
    SsaFunction::trivial("::top", BlockId(0), vec!["entry".into()])
}

// find_redundancies driver.

use tcl_binding::command_binding::cfg::Function;
