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

use std::sync::Arc;

use tcl_diagnostics::analyser::Analyser;
use tcl_dialect::DialectProfile;
use tcl_ide_symbols::folding::{FoldingRange, folding_ranges_with_analysis};
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;
use tcl_registry::model::ingress::static_context_for_profile;

pub(super) fn folding_ranges(
    source: &str,
    dialect: &'static DialectProfile,
    registry: FactView<'_>,
) -> Vec<FoldingRange> {
    if source.is_empty() {
        return Vec::new();
    }
    let generation = static_context_for_profile(dialect);
    let context = Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(
        dialect,
        dialect,
        context,
        LexerConfig::for_profile(Some(dialect)),
    );
    let analysis = Analyser::new()
        .with_resolved_input(input)
        .analyse(source, dialect.name);
    folding_ranges_with_analysis(source, &analysis)
}
