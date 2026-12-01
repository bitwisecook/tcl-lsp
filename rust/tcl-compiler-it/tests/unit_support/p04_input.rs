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

//! Package P04 helper: a resolved analysis input with an edited lexer
//! configuration, through the public constructor and accessors (the in-crate
//! tests wrote the private `config` field).

use tcl_compiler::analyser::ResolvedAnalysisInput;

/// `input` with the same profiles and context and a lexer configuration
/// changed by `edit`.
pub fn with_config(
    input: &ResolvedAnalysisInput,
    edit: impl FnOnce(&mut tcl_lexer::LexerConfig),
) -> ResolvedAnalysisInput {
    let mut config = input.lexer_config();
    edit(&mut config);
    ResolvedAnalysisInput::new(
        input.analyser_profile(),
        input.unit_profile(),
        input.context_registry(),
        config,
    )
}
