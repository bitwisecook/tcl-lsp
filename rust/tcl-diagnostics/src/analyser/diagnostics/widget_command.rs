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

//! Widget/registered-instance diagnostics from exact original factory receipts.
//! Human-readable class maps remain reporting data and never select a schema.

use super::super::state::Analyser;
use super::super::types::{Diagnostic, Severity};
use super::super::{
    DiagnosticSubject, RegisteredInstanceSourceDiagnosticKind as Kind,
    RegisteredInstanceSourceDiagnosticSubject,
};
use super::validity::{
    ScannedInvocation, SeenOption, SeenPositional, arity_verdict, option_relation_diagnostics,
};
use std::sync::Arc;
use tcl_binding::command_binding::OriginalSourceRegisteredInstanceWords;
use tcl_core_types::DiagCode;
use tcl_lexer::{Span, Token};
use tcl_registry::facts::FactView;

/// An original occurrence to join to the completed immutable source owner.
/// This offset is never sufficient without the whole source/tape correspondence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetDispatchSite {
    /// Original whole command extent, without reconstructed argv or class labels.
    pub cmd_span: Span,
}

fn subject(words: &Arc<OriginalSourceRegisteredInstanceWords>, kind: Kind) -> DiagnosticSubject {
    DiagnosticSubject::RegisteredInstanceSource(Arc::new(
        RegisteredInstanceSourceDiagnosticSubject::new(Arc::clone(words), kind),
    ))
}

fn source_text(words: &OriginalSourceRegisteredInstanceWords, ordinal: usize) -> Option<String> {
    std::str::from_utf8(words.argument_bytes(ordinal)?)
        .ok()
        .map(str::to_owned)
}

fn method_relations(
    words: &Arc<OriginalSourceRegisteredInstanceWords>,
    schema: &tcl_registry::ResolvedInvocation<'_, '_>,
    display: &str,
    extent: Span,
) -> Vec<Diagnostic> {
    let Some(relations) = schema.authored_source_option_relationships() else {
        return Vec::new();
    };
    let options = relations
        .scan
        .options
        .iter()
        .filter_map(|option| {
            let span = words.argument_word(option.argument)?.span();
            let value = option
                .values
                .as_ref()
                .and_then(|values| source_text(words, values.start));
            Some(SeenOption {
                name: option.option.name,
                span,
                value,
            })
        })
        .collect();
    let positionals = relations
        .positionals
        .iter()
        .filter_map(|&ordinal| {
            Some(SeenPositional {
                value: source_text(words, ordinal),
                span: words.argument_word(ordinal)?.span(),
            })
        })
        .collect();
    let call = ScannedInvocation {
        options,
        positionals,
        complete: relations.complete,
    };
    option_relation_diagnostics(
        display,
        &relations.relations,
        relations.constraints,
        &call,
        extent,
    )
    .into_iter()
    .map(|(_, diagnostic)| diagnostic.with_subject(subject(words, Kind::OptionRelation)))
    .collect()
}

fn source_method_diagnostics(
    words: &Arc<OriginalSourceRegisteredInstanceWords>,
    context: &tcl_registry::model::ContextRegistry,
) -> Vec<Diagnostic> {
    let Some(method) = words.argument_word(0) else {
        return Vec::new();
    };
    let Some(spelling) = source_text(words, 0) else {
        return Vec::new();
    };
    let Some(factory) = words.instance().descriptor(context) else {
        return Vec::new();
    };
    let extent = Span::new(
        words.original_words()[0].span().start(),
        words.original_words().last().unwrap().span().end(),
    );
    match words.method_selection_status(context) {
        Ok(Some(tcl_registry::abbrev::KeywordMatch::Unknown))
            if !factory.object_class.unwrap().allow_unknown_methods =>
        {
            let (code, message) = if factory.manufacturer_methods.is_empty() {
                (
                    DiagCode::W001,
                    format!(
                        "Unknown subcommand '{spelling}' for widget '{}'",
                        factory.name
                    ),
                )
            } else {
                (
                    DiagCode::W308,
                    format!("Unknown method '{spelling}' on class '{}'", factory.name),
                )
            };
            return vec![
                Diagnostic::new(code, method.span(), message, Severity::Warning)
                    .with_subject(subject(words, Kind::MethodName)),
            ];
        }
        Ok(Some(tcl_registry::abbrev::KeywordMatch::Unique(_))) => {}
        _ => return Vec::new(),
    }
    words
        .with_source_schema_status(context, |schema| {
            let display = format!("{} {spelling}", factory.name);
            let mut diagnostics = method_relations(words, schema, &display, extent);
            if let Some(selected) = schema.authored_source_arity() {
                // The selected inherited provider retains its own package axis;
                // receiver factory and option fallback cannot donate that floor.
                let Some((_, availability)) = schema.authored_source_instance_method_provider()
                else {
                    return diagnostics;
                };
                let floor = availability.package_version;
                let arity = tcl_registry::arity::ArityWindow::select(selected.windows, floor)
                    .map_or(selected.arity, |window| window.arity);
                if let Some(count) = schema.authored_source_count_for_arity(arity)
                    && let Some(diagnostic) = arity_verdict(
                        &display,
                        arity,
                        usize::from(count.minimum),
                        count.indeterminate,
                        extent,
                        None,
                        selected.synopsis,
                    )
                {
                    diagnostics.push(diagnostic.with_subject(subject(words, Kind::Arity)));
                }
            }
            diagnostics
        })
        // Typed unavailable is an abstention, never an unknown-method verdict.
        .ok()
        .flatten()
        .unwrap_or_default()
}

impl Analyser {
    /// Buffer only an occurrence; the retained source owner supplies all words.
    pub(in crate::analyser) fn record_widget_dispatch_candidate(
        &mut self,
        _cmd_name: &str,
        args: &[String],
        cmd_tok: Token,
        _arg_tokens: &[Token],
        _arg_expand_in: &[bool],
    ) {
        if !args.is_empty() {
            self.widget_dispatch_sites.push(WidgetDispatchSite {
                cmd_span: cmd_tok.span,
            });
        }
    }

    /// Query genuine source-order factory/handle receipts under the actual
    /// `ContextRegistry`, preserving known shadow, deletion and alias barriers.
    pub(in crate::analyser) fn flush_widget_dispatch_diagnostics(
        &mut self,
        registry: FactView<'_>,
    ) {
        // naming.source.original-registered-instance-words
        // docs/design/analysis/name-resolution-proofs/source-original-registered-instance-words.md
        let sites = std::mem::take(&mut self.widget_dispatch_sites);
        let Some(input) = &self.result.resolved_input else {
            return;
        };
        let context = input.context_registry();
        if context.commands().facts().snapshot().semantic_key()
            != registry.snapshot().semantic_key()
        {
            return;
        }
        let extends_package_objects = self.extends_package_objects();
        for site in sites {
            let Some(words) =
                tcl_binding::registry_invocation::source_structure::source_registered_instance_words_at(
                    &self.source,
                    &self.result,
                    site.cmd_span.start(),
                )
            else {
                continue;
            };
            if extends_package_objects
                && words
                    .instance()
                    .descriptor(&context)
                    .is_some_and(|factory| !factory.manufacturer_methods.is_empty())
            {
                continue;
            }
            self.result
                .diagnostics
                .extend(source_method_diagnostics(&Arc::new(words), &context));
        }
    }
}
