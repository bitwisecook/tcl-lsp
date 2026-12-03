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

//! Compatibility ingress for standalone iRules authoring queries.

use tcl_dialect::DialectProfile;
use tcl_ide_assist::irules_context::EventHandlerFacts as AnalysedEventHandlerFacts;

/// Standalone event authoring context retained from one document analysis.
pub struct EventHandlerFacts(AnalysedEventHandlerFacts);

impl EventHandlerFacts {
    /// Build resolved event-handler boundaries for one document.
    #[must_use]
    pub fn new(source: &str, profile: &'static DialectProfile) -> Self {
        Self::for_profile(source, profile)
    }

    /// Use the selected profile to obtain an event authoring context.
    #[must_use]
    pub fn for_profile(source: &str, profile: &'static DialectProfile) -> Self {
        let facts = if profile.is_irules() {
            let generation = tcl_registry::model::ingress::context_for_profile(profile);
            let input = tcl_model::input::ResolvedAnalysisInput::new(
                profile,
                profile,
                generation,
                tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
            );
            let analysis = tcl_compiler::analyser::Analyser::new()
                .with_resolved_input(input)
                .analyse(source, profile.name);
            AnalysedEventHandlerFacts::from_analysis(source, &analysis)
        } else {
            None
        };
        Self(facts.unwrap_or_else(|| AnalysedEventHandlerFacts::empty(source)))
    }

    /// The top-level event handler enclosing `line` (0-based), if any.
    #[must_use]
    pub fn enclosing_event(&self, line: u32) -> Option<String> {
        self.0.enclosing_event(line)
    }

    /// Every distinct resolved event name, uppercased and sorted.
    #[must_use]
    pub fn file_events(&self) -> Vec<String> {
        self.0.file_events()
    }
}

/// Find the enclosing `when EVENT { … }` event at `line` (0-based), or
/// `None` at the top level.
#[must_use]
pub fn find_enclosing_when_event(
    source: &str,
    line: u32,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Option<String> {
    EventHandlerFacts::new(source, dialect).enclosing_event(line)
}

/// Every distinct `when EVENT` name declared in `source` (uppercased,
/// sorted), at top level only.
#[must_use]
pub fn scan_file_events(
    source: &str,
    dialect: &'static tcl_dialect::DialectProfile,
) -> Vec<String> {
    EventHandlerFacts::new(source, dialect).file_events()
}
