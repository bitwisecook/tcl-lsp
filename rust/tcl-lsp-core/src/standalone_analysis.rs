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

//! Compatibility analysis of documents and Tcl loader indexes.

use std::sync::Arc;

use tcl_compiler::analyser::{Analyser, AnalysisResult};
use tcl_lexer::LexerConfig;
use tcl_model::input::ResolvedAnalysisInput;
use tcl_registry::facts::FactView;

/// Explicit compatibility ingress retains the supplied store and full grammar
/// before the analyser sees a presentation label. Existing analyses bypass it.
pub(crate) fn analyse_document(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    config: LexerConfig,
) -> AnalysisResult {
    document_analyser(profile, registry, config).analyse(source, profile.name)
}

/// A loader index analysed inside the procedure frame its C Tcl loader
/// evaluates it in, when the caller supplies one.
#[must_use]
pub(crate) fn analyse_loader_index(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    config: LexerConfig,
    frame: Option<Arc<tcl_model::input::EntryProcedureFrame>>,
    structure_only: bool,
) -> AnalysisResult {
    let generation = crate::context_for_dialect_profile(profile);
    let context = Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(profile, profile, context, config);
    let input = match frame {
        Some(frame) => input.with_entry_procedure_frame(frame),
        None => input,
    };
    let analyser = Analyser::new().with_resolved_input(input);
    let mut analyser = if structure_only {
        analyser.structure_only()
    } else {
        analyser
    };
    analyser.analyse(source, profile.name)
}

fn document_analyser(
    profile: &'static tcl_dialect::DialectProfile,
    registry: FactView<'_>,
    config: LexerConfig,
) -> Analyser {
    let generation = crate::context_for_dialect_profile(profile);
    let context = Arc::new(generation.with_command_store(registry.snapshot().shared_registry()));
    let input = ResolvedAnalysisInput::new(profile, profile, context, config);
    Analyser::new().with_resolved_input(input)
}
