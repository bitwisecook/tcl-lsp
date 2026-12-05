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

//! Original definition-member reference syntax used solely for rename hazards.

use std::collections::{BTreeSet, VecDeque};
use tcl_binding::declarations::ClassDef;
use tcl_binding::registry_invocation::{OriginalSourceScriptBody, source_structure};
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::dispatch_regions::MAX_DISPATCH_SCAN_DEPTH;
use tcl_lexer::{LexerConfig, SourceImage, Span};
use tcl_registry::model::ContextRegistry;

struct MemberReferenceScan<'a> {
    source: &'a str,
    analysis: &'a AnalysisResult,
    class: &'a ClassDef,
    method: &'a str,
    context: std::sync::Arc<ContextRegistry>,
}

/// Readonly original definition metadata operands naming this source class's
/// method. Genuine class-factory/configuration correspondence and retained
/// vocabulary locate hazards; native worker/allocation receipts authorise edits.
#[must_use]
pub fn member_reference_spans(
    source: &str,
    analysis: &AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    class: &ClassDef,
    method: &str,
) -> Vec<Span> {
    inventory(source, analysis, dialect, class, method).map_or_default(|(spans, _)| spans)
}

/// Complete readonly source hazard inventory. `None` retains unavailable
/// class/body/selector coverage; it cannot license a rename through emptiness.
#[must_use]
pub fn member_reference_inventory(
    source: &str,
    analysis: &AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    class: &ClassDef,
    method: &str,
) -> Option<Vec<Span>> {
    let (spans, complete) = inventory(source, analysis, dialect, class, method)?;
    complete.then_some(spans)
}

fn inventory(
    source: &str,
    analysis: &AnalysisResult,
    dialect: &'static tcl_dialect::DialectProfile,
    class: &ClassDef,
    method: &str,
) -> Option<(Vec<Span>, bool)> {
    // naming.core.original-member-reference-hazard
    // docs/design/analysis/name-resolution-proofs/core-original-member-reference-hazard.md
    let input = analysis.resolved_input.as_ref()?;
    let config = input.lexer_config();
    if analysis
        .resolved_profile()
        .is_none_or(|profile| profile.name != dialect.name)
        || analysis.body_lexer_config != Some(config)
        || !analysis.matches_original_source_image(&SourceImage::document(source), config)
        || analysis
            .retained_command_realm()
            .is_none_or(|realm| !realm.matches_resolved_analysis_input(input))
    {
        return None;
    }
    let scan = MemberReferenceScan {
        source,
        analysis,
        class,
        method,
        context: input.context_registry(),
    };
    Some(scan.collect(config))
}

impl MemberReferenceScan<'_> {
    fn class_matches(
        &self,
        declaration: &tcl_binding::command_binding::OriginalSourceClassDeclaration,
    ) -> bool {
        if self.analysis.allows_retained_logical_declaration_advice() {
            declaration.logical_source_class(self.analysis) == Some(self.class)
        } else {
            declaration
                .source_class(self.analysis)
                .is_some_and(|record| record.metadata() == self.class)
        }
    }

    fn names_class(&self, offset: u32) -> Option<bool> {
        if let Some(class) =
            source_structure::source_class_declaration_at(self.source, self.analysis, offset)
        {
            return Some(self.class_matches(&class));
        }
        source_structure::source_configured_class_at(self.source, self.analysis, offset)
            .map(|target| self.class_matches(target.class_declaration()))
    }

    fn collect(&self, config: LexerConfig) -> (Vec<Span>, bool) {
        let Some(structure) = tcl_ide_model::source_structure::SourceStructure::capture(
            self.source,
            Some(self.analysis),
            config,
        ) else {
            return (Vec::new(), false);
        };
        let mut pending = VecDeque::new();
        let mut complete = true;
        let mut selected_root = false;
        for command in structure.root_commands() {
            let Some(head) = command.argv.first() else {
                continue;
            };
            let Some(words) = command
                .argv
                .first()
                .and_then(|head| {
                    source_structure::source_configured_class_words_at(
                        self.source,
                        self.analysis,
                        head.span.start(),
                    )
                })
                .or_else(|| {
                    source_structure::source_registry_words(self.source, self.analysis, command)
                })
            else {
                complete = false;
                continue;
            };
            let target = self.names_class(head.span.start());
            if words
                .source_script_bodies_for_syntax_coverage(&self.context)
                .is_none()
            {
                complete = false;
            }
            for body in words.source_script_bodies(&self.context) {
                if let Some(parent) = body.definition_parent_for(&self.context, None) {
                    match target {
                        Some(true) => {
                            selected_root = true;
                            pending.push_back((parent, body.content_span(), 0));
                        }
                        Some(false) => {}
                        None => complete = false,
                    }
                } else if target == Some(true) {
                    complete = false;
                }
            }
        }
        let mut visited = BTreeSet::new();
        let mut spans = BTreeSet::new();
        while let Some((parent, region, depth)) = pending.pop_front() {
            if MAX_DISPATCH_SCAN_DEPTH.exceeded(depth) {
                complete = false;
                continue;
            }
            if !visited.insert((region.start(), region.end())) {
                continue;
            }
            complete &= self.collect_region(&parent, region, depth, &mut pending, &mut spans);
        }
        (
            spans
                .into_iter()
                .map(|(start, end)| Span::new(start, end))
                .collect(),
            complete && selected_root,
        )
    }

    fn collect_region(
        &self,
        parent: &OriginalSourceScriptBody,
        region: Span,
        depth: u32,
        pending: &mut VecDeque<(OriginalSourceScriptBody, Span, u32)>,
        spans: &mut BTreeSet<(u32, u32)>,
    ) -> bool {
        let Some(members) = parent.definition_member_region(&self.context, region) else {
            return false;
        };
        // Preserve partial positive spans below, but only the genuine whole
        // parent lexical plan can close omitted or malformed source regions.
        let mut complete = members.complete_original_commands().is_some();
        for command in members.original_commands() {
            for reference in members.references(command).into_iter().flatten() {
                if reference.kind() == tcl_registry::definer::MemberRefKind::Method
                    && reference.matches_reported_name(self.method)
                    && let Ok(span) = reference.original_word().content_span()
                {
                    spans.insert((span.start(), span.end()));
                }
            }
            if members.member_keyword(command).is_some()
                && members.checked_references(command).is_none()
            {
                complete = false;
            }
            if let Some(scripts) = members.script_bodies(command) {
                if members.checked_script_bodies(command).is_none() {
                    complete = false;
                }
                for body in scripts {
                    if let Some(parent) = body.definition_parent() {
                        pending.push_back((parent.clone(), body.content_span(), depth + 1));
                    }
                }
            } else if let Some(offset) = command.first().map(|head| head.span().start())
                && let Some(words) = source_structure::source_registry_words_in_definition_body_at(
                    self.source,
                    self.analysis,
                    offset,
                    parent,
                )
            {
                if words
                    .source_script_bodies_for_syntax_coverage(&self.context)
                    .is_none()
                {
                    complete = false;
                }
                for body in words.source_script_bodies(&self.context) {
                    if let Some(parent) = body.definition_parent_for(&self.context, Some(parent)) {
                        pending.push_back((parent, body.content_span(), depth + 1));
                    } else {
                        complete = false;
                    }
                }
            } else {
                complete = false;
            }
        }
        complete
    }
}
