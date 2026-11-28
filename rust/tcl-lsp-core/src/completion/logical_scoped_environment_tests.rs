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

use super::*;

fn environment(
    source: &str,
    analysis: &AnalysisResult,
    cursor: usize,
) -> Option<&'static tcl_registry::scoped::ScopedCommandEnv> {
    let index = tcl_lexer::LineIndex::new_lsp(source);
    let position = index.position_at_utf16(u32::try_from(cursor).unwrap(), source);
    scoped_env_at(
        analysis,
        source,
        position.line,
        position.character.get(),
        &index,
    )
}
