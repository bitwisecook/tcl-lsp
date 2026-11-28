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

//! Shared iRules `when`-context detection.
//!
//! [`EventHandlerFacts`] feeds the context-aware snippet templates:
//! `enclosing_event` supplies the `current_event` top-level guard (event
//! templates only offer outside any `when` block) and `file_events` supplies
//! `file_events` (event templates decline when their event is already
//! declared). The compatibility helpers below each construct a short-lived
//! inventory, while callers that need both facts reuse one inventory.
//!
//! Two deliberate design choices, both documented here:
//!
//! * The conf-wrapped `embedded_rules` mode (scoping the search to the
//!   rule body containing the cursor in a BIG-IP `.conf` wrapper) is not
//!   modelled — the raw iRule body is analysed directly.
//! * Discovery uses the registry's top-level script-boundary walker rather
//!   than a `\bwhen\s+([A-Z_]…)` regex (the project never parses Tcl with
//!   regex). It accepts only an offset-resolved command whose active dialect
//!   registry marks it as an event handler, so a user Tcl proc named `when`
//!   is never misclassified.

use tcl_lexer::LineIndex;

/// One request-local inventory of current source event-handler boundaries.
///
/// Compatibility constructors create one complete analysis; retained-analysis
/// callers reuse its source cards and script regions. These facts supply
/// authoring context, independently of event execution or reachability.
pub struct EventHandlerFacts {
    handlers: Vec<(String, tcl_lexer::Span)>,
    line_index: LineIndex,
}

fn event_is_top_level(
    structure: &crate::source_structure::SourceStructure,
    span: tcl_lexer::Span,
) -> bool {
    structure
        .scripts
        .iter()
        .filter(|(region, _)| region.start() <= span.start() && span.end() <= region.end())
        .min_by_key(|(region, _)| region.end() - region.start())
        .is_some_and(|(_, depth)| *depth == 0)
}

fn lexical_event_handlers(
    source: &str,
    config: tcl_lexer::LexerConfig,
    registry: &tcl_registry::CommandRegistry,
    generation: &tcl_registry::model::ContextRegistry,
    realm: &tcl_compiler::realm::CommandBindingRealm,
    events: &tcl_registry::events::EventRegistry,
) -> Vec<(String, tcl_lexer::Span)> {
    tcl_syntax::event_handler::event_handlers_with_head_predicate(source, config, |head, offset| {
        generation
            .context()
            .resolve_spec(registry, realm.resolve(head, offset).spec_name())
            .is_some_and(|spec| spec.traits.contains(tcl_registry::Traits::IS_EVENT_HANDLER))
    })
    .into_iter()
    .filter(|handler| {
        let arguments = handler
            .arguments
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        tcl_registry::events::IrulesDeclarationArguments::new(
            &arguments,
            &handler.argument_tokens,
            &handler.argument_single_tokens,
            &handler.argument_closed_braced_tokens,
        )
        .and_then(|arguments| registry.irules_event_declaration(arguments, events))
        .is_some()
    })
    .map(|handler| (handler.event, handler.span))
    .collect()
}

impl EventHandlerFacts {
    /// Build resolved event-handler boundaries for one request/document and
    /// canonical profile.
    #[must_use]
    pub fn for_profile(source: &str, profile: &'static tcl_dialect::DialectProfile) -> Self {
        let handlers = if profile.is_irules() {
            build_event_handlers(source, profile)
        } else {
            Vec::new()
        };
        Self {
            handlers,
            line_index: LineIndex::new(source),
        }
    }

    /// Retain current source event cards and their genuine source-script placement.
    /// This view supplies authoring context only, without event reachability.
    pub(crate) fn from_analysis(
        source: &str,
        analysis: &tcl_compiler::analyser::AnalysisResult,
    ) -> Option<Self> {
        let config = analysis.body_lexer_config?;
        let image = tcl_lexer::SourceImage::document(source);
        analysis
            .matches_original_source_image(&image, config)
            .then_some(())?;
        let registry = analysis.resolved_registry()?;
        let generation = analysis.resolved_input.as_ref()?.context_registry();
        let structure =
            crate::source_structure::SourceStructure::capture(source, Some(analysis), config)?;
        let top_level = |span| event_is_top_level(&structure, span);
        let events = tcl_registry::events::EventRegistry::build();
        if analysis.allows_lexical_declaration_advice() {
            let realm = analysis.retained_command_realm()?;
            let handlers =
                lexical_event_handlers(source, config, registry, &generation, realm, &events);
            return Some(Self {
                handlers,
                line_index: LineIndex::new(source),
            });
        }
        let mut handlers = Vec::new();
        for declaration in analysis.original_vendor_symbol_declarations() {
            let metadata = declaration.metadata();
            let input = declaration.name_input();
            if metadata.kind != tcl_registry::DefinedSymbolKind::Event
                || !input.matches_source(&image, config)
                || !top_level(metadata.name_span)
            {
                continue;
            }
            let Some(command) = structure.commands.iter().find(|command| {
                command.argv.first().is_some_and(|head| {
                    head.span.start() == declaration.original_occurrence().site().offset
                })
            }) else {
                continue;
            };
            let Some(words) =
                crate::original_invocation::source_registry_words(source, analysis, command)
            else {
                continue;
            };
            if !words
                .with_source_schema(&generation, |schema| {
                    schema
                        .semantics
                        .traits
                        .contains(tcl_registry::Traits::IS_EVENT_HANDLER)
                })
                .unwrap_or(false)
                || !words
                    .operands
                    .iter()
                    .filter_map(Option::as_ref)
                    .any(|operand| operand.word.as_ref() == Some(input.original_word()))
            {
                continue;
            }
            let Some(units) = input.literal_units(declaration.purpose()) else {
                continue;
            };
            let Ok(event) = std::str::from_utf8(units) else {
                continue;
            };
            let event = event.to_ascii_uppercase();
            if events.is_known(&event) {
                handlers.push((event, metadata.full_span));
            }
        }
        for declaration in analysis.original_symbol_declarations() {
            let metadata = declaration.metadata();
            if metadata.kind != tcl_registry::DefinedSymbolKind::Event
                || !declaration.matches_source(&image, config)
                || !declaration.matches_registry(registry)
                || !top_level(declaration.span())
            {
                continue;
            }
            let Ok(event) = std::str::from_utf8(declaration.name_input().bytes()) else {
                continue;
            };
            let event = event.to_ascii_uppercase();
            if events.is_known(&event) {
                handlers.push((event, metadata.full_span));
            }
        }
        handlers.sort_by_key(|(_, span)| (span.start(), span.end()));
        handlers.dedup();
        Some(Self {
            handlers,
            line_index: LineIndex::new(source),
        })
    }

    /// Build resolved event-handler boundaries for one request/document.
    ///
    /// This name-based convenience entry point canonicalises once, then
    /// delegates all policy to [`DialectProfile::is_irules`].
    #[must_use]
    pub fn new(source: &str, dialect: &'static tcl_dialect::DialectProfile) -> Self {
        Self::for_profile(source, dialect)
    }

    /// The top-level event handler enclosing `line` (0-based), if any.
    #[must_use]
    pub fn enclosing_event(&self, line: u32) -> Option<String> {
        self.handlers
            .iter()
            .filter(|(_, span)| {
                let start = self.line_index.line_at(span.start());
                let end = self.line_index.line_at(span.end());
                start <= line && line <= end
            })
            .min_by_key(|(_, span)| span.end() - span.start())
            .map(|(event, _)| event.clone())
    }

    /// Every distinct resolved event name, uppercased and sorted.
    #[must_use]
    pub fn file_events(&self) -> Vec<String> {
        let mut events: Vec<String> = self
            .handlers
            .iter()
            .map(|(event, _)| event.clone())
            .collect();
        events.sort();
        events.dedup();
        events
    }
}

/// One fresh current analysis for the profile compatibility entry point.
fn build_event_handlers(
    source: &str,
    profile: &'static tcl_dialect::DialectProfile,
) -> Vec<(String, tcl_lexer::Span)> {
    #[cfg(test)]
    EXPENSIVE_BUILD_COUNT.with(|count| count.set(count.get() + 1));

    let generation = tcl_registry::model::ingress::context_for_profile(profile);
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        generation,
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let analysis = tcl_compiler::analyser::Analyser::new()
        .with_resolved_input(input)
        .analyse(source, profile.name);
    EventHandlerFacts::from_analysis(source, &analysis)
        .map_or_else(Vec::new, |facts| facts.handlers)
}

#[cfg(test)]
thread_local! {
    static EXPENSIVE_BUILD_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn expensive_build_count() -> usize {
    EXPENSIVE_BUILD_COUNT.with(std::cell::Cell::get)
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
