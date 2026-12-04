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

//! Source analysis for standalone Tk previews.

use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;

pub use tcl_ide_views::tk_preview::TK_UI_SCHEMA_VERSION;
use tcl_ide_views::tk_preview::{TkUiModel, analyse_tk_ui_with_analysis};

/// Analyse `source` into a conservative, static Tk UI model.
///
/// The caller supplies the resolved document `dialect` and its `registry` so
/// this function never guesses a command surface.  The returned root is
/// implicit; the model includes only constructor facts whose registry spec has
/// both `creates_instance_at` and `required_package == "Tk"`. One retained
/// source analysis uses the exact supplied profile, frozen command store and
/// its document grammar. These UI facts grant no runtime names, cells or edits.
#[must_use]
pub fn analyse_tk_ui(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
) -> TkUiModel {
    let generation = tcl_registry::model::context_for_profile(dialect);
    let context =
        std::sync::Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context,
        LexerConfig::for_file_grammar(dialect.grammar),
    );
    let analysis = crate::environment::analyse_with_input(source, &input);
    analyse_tk_ui_with_analysis(source, &analysis)
}
