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

use tcl_diagnostics::analyser::{Analyser, AnalysisResult};
use tcl_dialect::DialectProfile;
use tcl_ide_symbols::selection_range::SelectionRange;
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::model::ingress::{
    profile_for_dialect, registry_for_dialect_profile, static_context_for_profile,
};

pub(super) fn selection_range(
    source: &str,
    line: u32,
    character: u32,
    analysis: Option<&AnalysisResult>,
) -> Vec<SelectionRange> {
    selection_range_for_dialect(
        source,
        line,
        character,
        analysis,
        analysis
            .and_then(AnalysisResult::resolved_profile)
            .unwrap_or_else(|| profile_for_dialect("tcl9.0")),
    )
}

pub(super) fn selection_range_for_dialect(
    source: &str,
    line: u32,
    character: u32,
    analysis: Option<&AnalysisResult>,
    dialect: &'static DialectProfile,
) -> Vec<SelectionRange> {
    let owned_analysis = analysis.is_none().then(|| {
        let registry = registry_for_dialect_profile(dialect);
        let generation = static_context_for_profile(dialect);
        let context = std::sync::Arc::new(
            generation.with_command_store(registry.facts().snapshot().shared_registry()),
        );
        let input = ResolvedAnalysisInput::new(
            dialect,
            dialect,
            context,
            LexerConfig::for_profile(Some(dialect)),
        );
        Analyser::new()
            .with_resolved_input(input)
            .analyse(source, dialect.name)
    });
    tcl_ide_symbols::selection_range::selection_range_for_dialect(
        source,
        line,
        character,
        analysis.or(owned_analysis.as_ref()),
        dialect,
    )
}
