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

//! Readonly call edges from independently current original source declarations.

use crate::call_hierarchy::{CallHierarchyItem, IncomingCall, OutgoingCall};
use std::ops::ControlFlow;
use tcl_binding::command_binding::ir_facts::CommandTokensBinding;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::original_context::{CurrentSourceContext, CurrentSourcePosition};
use tcl_ide_model::positions::span_to_range;
use tcl_ide_model::source_declaration::{OriginalDeclarationIdentity, OriginalDeclarationRole};
use tcl_ide_model::source_structure::SourceSyntaxStructure;
use tcl_ide_model::source_walk::FrameWalk;
use tcl_ide_names::declarations::{self, original_declarations};
use tcl_ide_names::variable_queries::original_variable_cursor_retained;
use tcl_ide_names::{math_function_symbol, method_symbol};
use tcl_ide_workspace::workspace_index::{CallSite, WorkspaceIndex};
use tcl_lexer::{LineIndex, Span};

/// Shared independently owned document carrier for readonly call advice.
pub type OriginalCallDocument<'a> = declarations::OriginalDeclarationDocument<'a>;

/// Render one current readonly source declaration as a hierarchy item.
#[must_use]
pub fn item(
    identity: &OriginalDeclarationIdentity,
    document: &OriginalCallDocument<'_>,
) -> Option<CallHierarchyItem> {
    if !identity.is_current(document.uri, document.source, document.analysis) {
        return None;
    }
    let body = body_span(identity, document.analysis).unwrap_or(identity.span());
    let index = LineIndex::new_lsp(document.source);
    Some(CallHierarchyItem {
        name: if matches!(identity.role(), OriginalDeclarationRole::Method(_)) {
            // The selected declaration retains its side independently. Internal
            // member keys include that side for identity; CALL presentation has
            // always shown the actual class spelling followed by the member.
            identity.class_metadata(document.analysis).map_or_else(
                || identity.label(),
                |class| {
                    let owner = tcl_syntax::native_string::resident_name_label(
                        &tcl_syntax::naming::native_command_full_name_bytes(class.name().slot()),
                    );
                    tcl_syntax::naming::rooted_member_key(&owner, &identity.label())
                },
            )
        } else {
            identity.label()
        },
        detail: original_item_detail(identity, document.analysis),
        range: span_to_range(
            document.source,
            &index,
            Span::new(
                identity.span().start(),
                body.end().max(identity.span().end()),
            ),
        ),
        selection_range: span_to_range(document.source, &index, identity.span()),
        identity: Some(identity.clone()),
    })
}

/// The item detail the lexical provider renders for the same declaration:
/// `(N params)` for a procedure with parameters (none without), and
/// `KIND of CLASS (N params)` for a class member. A declaration whose
/// current metadata is unavailable keeps the generic source label.
fn original_item_detail(
    identity: &OriginalDeclarationIdentity,
    analysis: &tcl_diagnostics::analyser::AnalysisResult,
) -> Option<String> {
    if let Some(procedure) = identity.procedure_metadata(analysis) {
        let params = procedure.metadata().params.len();
        return (params > 0).then(|| format!("({params} params)"));
    }
    if let (Some(method), Some(class)) = (
        identity.method_metadata(analysis),
        identity.class_metadata(analysis),
    ) {
        let method = method.metadata();
        return Some(format!(
            "{} of {} ({} params)",
            method.kind,
            class.metadata().qualified_name,
            method.params.len(),
        ));
    }
    Some("Source declaration".to_owned())
}

/// Prepare a readonly source item using independent current document owners.
/// Original method and procedure lookup obligations are reselected centrally.
#[must_use]
pub fn prepare(
    uri: &str,
    line: u32,
    character: u32,
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
) -> Vec<CallHierarchyItem> {
    let Some(document) = documents.iter().find(|doc| doc.uri == uri) else {
        return Vec::new();
    };
    let Some(position) =
        CurrentSourcePosition::capture(document.source, document.analysis, line, character)
    else {
        return Vec::new();
    };
    let offset = position.offset();
    if original_variable_cursor_retained(document.source, document.analysis, line, character) {
        return Vec::new();
    }
    let Some(rows) = original_declarations(uri, document.source, document.analysis) else {
        return Vec::new();
    };
    let mut declarations = rows
        .iter()
        .filter(|row| row.span().start() <= offset && offset < row.span().end());
    if let Some(first) = declarations.next() {
        return declarations
            .next()
            .is_none()
            .then(|| item(first, document))
            .flatten()
            .into_iter()
            .collect();
    }
    if let ControlFlow::Break(items) =
        prepare_method_item(uri, document, (line, character), documents, workspace)
    {
        return items;
    }
    if original_variable_cursor_retained(document.source, document.analysis, line, character) {
        return Vec::new();
    }
    if let ControlFlow::Break(selected) =
        math_function_symbol::select_at_offset(document.source, document.analysis, offset)
    {
        let Some(target) =
            selected.and_then(|selected| math_target(documents, document, selected.occurrence()))
        else {
            return Vec::new();
        };
        return documents
            .iter()
            .find(|owner| owner.uri == target.uri())
            .and_then(|owner| item(&target, owner))
            .into_iter()
            .collect();
    }
    let Some(calls) = OriginalProcedureCalls::capture(*document) else {
        return Vec::new();
    };
    let Some(command) = calls.at_cursor(offset) else {
        return Vec::new();
    };
    let Some(head) = command.argv.first() else {
        return Vec::new();
    };
    let mut invocations = document
        .analysis
        .command_invocations
        .iter()
        .filter(|invocation| invocation.range == head.span);
    let Some(invocation) = invocations.next() else {
        return Vec::new();
    };
    if invocations.next().is_some() {
        return Vec::new();
    }
    let Some(target) = procedure_target(documents, &calls, invocation)
        .or_else(|| imported_procedure_target(documents, document, invocation, workspace?))
    else {
        return Vec::new();
    };
    documents
        .iter()
        .find(|owner| owner.uri == target.uri())
        .and_then(|owner| item(&target, owner))
        .into_iter()
        .collect()
}

fn prepare_method_item(
    uri: &str,
    document: &OriginalCallDocument<'_>,
    position: (u32, u32),
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
) -> ControlFlow<Vec<CallHierarchyItem>> {
    let (line, character) = position;
    let ControlFlow::Break(query) =
        method_symbol::select(document.source, document.analysis, line, character)
    else {
        return ControlFlow::Continue(());
    };

    let Some(query) = query else {
        return ControlFlow::Break(Vec::new());
    };
    let selected = if let Some(index) = workspace {
        method_symbol::candidate(index, uri, &query)
    } else {
        method_symbol::local_candidate(document.source, document.analysis, line, character)
    };
    let ControlFlow::Break(Some(candidate)) = selected else {
        return ControlFlow::Break(Vec::new());
    };
    let mut targets = documents
        .iter()
        .filter(|owner| candidate.uri().is_empty() || owner.uri == candidate.uri())
        .filter_map(|owner| {
            declarations::member_candidate_identity(
                owner.uri,
                owner.source,
                owner.analysis,
                &candidate,
            )
        });
    let Some(target) = targets.next() else {
        return ControlFlow::Break(Vec::new());
    };
    if targets.next().is_some() {
        return ControlFlow::Break(Vec::new());
    }
    ControlFlow::Break(
        documents
            .iter()
            .find(|owner| owner.uri == target.uri())
            .and_then(|owner| item(&target, owner))
            .into_iter()
            .collect(),
    )
}

fn body_span(identity: &OriginalDeclarationIdentity, analysis: &AnalysisResult) -> Option<Span> {
    match identity.role() {
        OriginalDeclarationRole::Procedure => {
            Some(identity.procedure_metadata(analysis)?.metadata().body_span)
        }
        OriginalDeclarationRole::Method(_) => {
            Some(identity.method_metadata(analysis)?.metadata().body_span)
        }
        OriginalDeclarationRole::Special(_, _) => {
            Some(identity.special_metadata(analysis)?.body_word().span())
        }
        OriginalDeclarationRole::Document => {
            Some(Span::new(0, u32::try_from(identity.image().len()).ok()?))
        }
        OriginalDeclarationRole::Class | OriginalDeclarationRole::Property(_) => None,
    }
}

fn enclosing(
    document: &OriginalCallDocument<'_>,
    span: Span,
) -> Option<OriginalDeclarationIdentity> {
    let rows = original_declarations(document.uri, document.source, document.analysis)?;
    rows.into_iter()
        .filter_map(|identity| {
            let body = body_span(&identity, document.analysis)?;
            (body.start() <= span.start() && span.end() <= body.end())
                .then_some((body.len(), identity))
        })
        .min_by_key(|(length, _)| *length)
        .map(|(_, identity)| identity)
        .or_else(|| {
            OriginalDeclarationIdentity::for_document(
                document.uri,
                document.source,
                document.analysis,
            )
        })
}

struct OriginalProcedureCalls<'a> {
    document: OriginalCallDocument<'a>,
    walk: FrameWalk<'a>,
    commands: Vec<tcl_source::segment::SegmentedCommand>,
}
impl<'a> OriginalProcedureCalls<'a> {
    fn capture(document: OriginalCallDocument<'a>) -> Option<Self> {
        let walk = FrameWalk::new(document.source, document.analysis)?;
        let commands = SourceSyntaxStructure::capture_commands(document.source, document.analysis)?;
        Some(Self {
            document,
            walk,
            commands,
        })
    }
    fn at_cursor(&self, cursor: u32) -> Option<&tcl_source::segment::SegmentedCommand> {
        let mut selected = self.commands.iter().filter(|command| {
            FrameWalk::native_words(&self.walk, self.document.source, command)
                .and_then(|words| words.first().map(tcl_lexer::NativeWord::span))
                .is_some_and(|span| span.start() <= cursor && cursor < span.end())
        });
        let command = selected.next()?;
        selected.all(|other| other == command).then_some(command)
    }
    fn tokens(
        &self,
        invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> Option<tcl_binding::command_binding::ir::CommandTokens> {
        let lookup = invocation.original_lookup.as_ref()?;
        let mut commands = self.commands.iter().filter(|command| {
            command.argv.first().is_some_and(|head| {
                head.span == invocation.range && head.span.start() == lookup.site().offset
            })
        });
        let command = commands.next()?;
        commands.all(|other| other == command).then_some(())?;
        Some(FrameWalk::tokens(&self.walk, self.document.source, command))
    }
}

fn procedure_target(
    documents: &[OriginalCallDocument<'_>],
    calls: &OriginalProcedureCalls<'_>,
    invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
) -> Option<OriginalDeclarationIdentity> {
    let consumer = &calls.document;
    let tokens = calls.tokens(invocation)?;
    let binding = tokens.source_binding()?;
    let actual_input = binding.original_head_name_input(&tokens)?;
    let actual_lookup = binding.original_command_lookup(&tokens, &actual_input)?;
    if invocation.original_name_input.as_ref() != Some(&actual_input)
        || invocation.original_lookup.as_ref() != Some(&actual_lookup)
        || invocation.resolved_command_reference != binding.original_command_reference(&tokens)
    {
        return None;
    }
    for document in documents {
        CurrentSourceContext::capture(document.source, document.analysis)?;
    }
    let (Some(input), Some(lookup)) =
        (&invocation.original_name_input, &invocation.original_lookup)
    else {
        return None;
    };
    if lookup.name_input() != input
        || lookup.site().source.source_image() != &tcl_lexer::SourceImage::document(consumer.source)
    {
        return None;
    }
    if invocation.resolved_command_reference.is_some() {
        return resolved_procedure_target(documents, consumer, invocation);
    }
    // Positioned source advice preserves occupants and unknown observations.
    // Header coordinates alone cannot supply the missing reference.
    let registry = consumer.analysis.resolved_registry()?;
    let headers = documents
        .iter()
        .flat_map(|document| {
            document
                .analysis
                .original_procedure_declarations()
                .filter_map(move |row| {
                    OriginalDeclarationIdentity::for_procedure(
                        document.uri,
                        document.source,
                        document.analysis,
                        row,
                    )
                    .map(|identity| (row.name(), row.declaration_site(), identity))
                })
                .chain(
                    document
                        .analysis
                        .original_class_declarations()
                        .filter_map(move |row| {
                            OriginalDeclarationIdentity::for_class(
                                document.uri,
                                document.source,
                                document.analysis,
                                row,
                            )
                            .map(|identity| (row.name(), row.declaration_site(), identity))
                        }),
                )
        })
        .collect::<Vec<_>>();
    let selected = lookup.matching_source_advice_publications(
        registry,
        headers
            .iter()
            .map(|(name, site, identity)| (*name, *site, identity.clone())),
    )?;
    let selected = if selected.is_empty() {
        lookup.matching_external_source_advice_publications(
            registry,
            headers
                .into_iter()
                .filter(|(_, _, identity)| identity.image() != lookup.site().source.source_image())
                .map(|(name, _, identity)| (name, identity)),
        )?
    } else {
        selected
    };
    match selected.as_slice() {
        [one] if one.role() == OriginalDeclarationRole::Procedure => Some(one.clone()),
        _ => None,
    }
}

/// A call no lookup of its own document settles may still reach a sibling
/// document's procedure through a live `namespace import`, under the
/// workspace's own import, export, `-force` and `forget` ordering.
fn imported_procedure_target(
    documents: &[OriginalCallDocument<'_>],
    consumer: &OriginalCallDocument<'_>,
    invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    workspace: &WorkspaceIndex,
) -> Option<OriginalDeclarationIdentity> {
    if invocation.resolved_command_reference.is_some() {
        return None;
    }
    let row = workspace
        .invocations()
        .find(|row| row.uri == consumer.uri && row.range == invocation.range)?;
    let target = workspace.resolve_wildcard_import(
        &invocation.name,
        &invocation.resolution_candidates,
        CallSite {
            uri: consumer.uri,
            at: invocation.range.start(),
            enclosing_body: row.enclosing_body,
        },
    )?;
    let target = tcl_syntax::naming::unroot_rooted_key(&target).unwrap_or(&target);
    let mut matches = documents.iter().flat_map(|document| {
        document
            .analysis
            .original_procedure_declarations()
            .filter(move |row| {
                row.name().source_spelling().as_deref().map(|spelling| {
                    tcl_syntax::naming::unroot_rooted_key(spelling).unwrap_or(spelling)
                }) == Some(target)
            })
            .filter_map(move |row| {
                OriginalDeclarationIdentity::for_procedure(
                    document.uri,
                    document.source,
                    document.analysis,
                    row,
                )
            })
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn resolved_procedure_target(
    documents: &[OriginalCallDocument<'_>],
    consumer: &OriginalCallDocument<'_>,
    invocation: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
) -> Option<OriginalDeclarationIdentity> {
    let mut matches = documents.iter().flat_map(|document| {
        document
            .analysis
            .original_procedure_declarations()
            .filter_map(move |row| {
                declarations::invocation_targets_declaration_in(
                    consumer.source,
                    consumer.analysis,
                    document.source,
                    document.analysis,
                    invocation,
                    row,
                    true,
                )
                .then(|| {
                    OriginalDeclarationIdentity::for_procedure(
                        document.uri,
                        document.source,
                        document.analysis,
                        row,
                    )
                })
                .flatten()
            })
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn math_target(
    documents: &[OriginalCallDocument<'_>],
    consumer: &OriginalCallDocument<'_>,
    occurrence: &tcl_binding::command_binding::OriginalMathFunctionOccurrence,
) -> Option<OriginalDeclarationIdentity> {
    let mut selected = documents.iter().flat_map(|owner| {
        owner
            .analysis
            .original_procedure_declarations()
            .filter_map(move |declaration| {
                declarations::math_function_targets_declaration_in(
                    consumer.source,
                    consumer.analysis,
                    owner.source,
                    owner.analysis,
                    occurrence,
                    declaration,
                    true,
                )
                .then(|| {
                    OriginalDeclarationIdentity::for_procedure(
                        owner.uri,
                        owner.source,
                        owner.analysis,
                        declaration,
                    )
                })
                .flatten()
            })
    });
    let first = selected.next()?;
    selected.next().is_none().then_some(first)
}

// Conditional source relations are issued at the original call horizon.
// They do not renew the independent Native execution-site branch.
fn source_procedure_edges(
    document: &OriginalCallDocument<'_>,
) -> Vec<(
    OriginalDeclarationIdentity,
    OriginalDeclarationIdentity,
    Span,
)> {
    let mut edges = Vec::new();
    for call in tcl_binding::registry_invocation::source_structure::source_original_procedure_calls(
        document.source,
        document.analysis,
    )
    .into_iter()
    .flatten()
    {
        // Earlier unknown mutations and pre-lookup operand effects are
        // retained debts of this conditional relation; they may delete or
        // replace the header, so they cannot issue a call edge.
        if !call.uncertain_operations().is_empty() || call.has_lookup_operand_effects() {
            continue;
        }
        let Some((caller_record, target_record)) = call
            .caller_declaration(document.analysis)
            .zip(call.declaration(document.analysis))
        else {
            continue;
        };
        let Some((caller, target)) = OriginalDeclarationIdentity::for_procedure(
            document.uri,
            document.source,
            document.analysis,
            caller_record,
        )
        .zip(OriginalDeclarationIdentity::for_procedure(
            document.uri,
            document.source,
            document.analysis,
            target_record,
        )) else {
            continue;
        };
        let Some(head) = call.original_words().first() else {
            continue;
        };
        let edge = (caller, target, head.span());
        if !edges.contains(&edge) {
            edges.push(edge);
        }
    }
    edges
}

// Direct `my` selectors inside authentic member bodies are conditional source
// relations retained by the compiler's member-body catalogue. Body entry,
// receiver, lookup and inheritance obligations stay with that relation.
fn source_self_method_edges(
    document: &OriginalCallDocument<'_>,
) -> Vec<(
    OriginalDeclarationIdentity,
    OriginalDeclarationIdentity,
    Span,
)> {
    let mut edges = Vec::new();
    for reference in
        tcl_diagnostics::analyser::class_hierarchy::original_metadata::original_source_self_method_references(
            document.source,
            document.analysis,
        )
        .into_iter()
        .flatten()
    {
        let Some((caller, target)) = OriginalDeclarationIdentity::for_method(
            document.uri,
            document.source,
            document.analysis,
            reference.body_class(),
            reference.body_method(),
        )
        .zip(OriginalDeclarationIdentity::for_method(
            document.uri,
            document.source,
            document.analysis,
            reference.declaring_class(),
            reference.method(),
        )) else {
            continue;
        };
        let edge = (caller, target, reference.selector_span());
        if !edges.contains(&edge) {
            edges.push(edge);
        }
    }
    edges
}

fn edges(
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
) -> Vec<(
    OriginalDeclarationIdentity,
    OriginalDeclarationIdentity,
    Span,
)> {
    let mut edges = Vec::new();
    for document in documents {
        if original_declarations(document.uri, document.source, document.analysis).is_none() {
            continue;
        }
        let calls = OriginalProcedureCalls::capture(*document);
        for invocation in &document.analysis.command_invocations {
            let Some(calls) = calls.as_ref() else {
                continue;
            };
            if !invocation.lookup.is_execution_site() {
                continue;
            }
            let Some(target) = procedure_target(documents, calls, invocation) else {
                continue;
            };
            let Some(caller) = enclosing(document, invocation.range) else {
                continue;
            };
            let edge = (caller, target, invocation.range);
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
        for edge in source_procedure_edges(document) {
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
        for occurrence in math_function_symbol::occurrences(document.source, document.analysis)
            .into_iter()
            .flatten()
        {
            let Some(target) = math_target(documents, document, &occurrence) else {
                continue;
            };
            let Some(caller) = enclosing(document, occurrence.span()) else {
                continue;
            };
            let edge = (caller, target, occurrence.span());
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
        for query in method_symbol::source_queries(document.analysis) {
            if query.is_declaration() {
                continue;
            }
            let selected = if let Some(index) = workspace {
                method_symbol::candidate(index, document.uri, &query)
            } else {
                method_symbol::candidate_for_analysis(document.analysis, &query)
            };
            let ControlFlow::Break(Some(candidate)) = selected else {
                continue;
            };
            let mut targets = documents
                .iter()
                .filter(|owner| candidate.uri().is_empty() || owner.uri == candidate.uri())
                .filter_map(|owner| {
                    declarations::member_candidate_identity(
                        owner.uri,
                        owner.source,
                        owner.analysis,
                        &candidate,
                    )
                });
            let Some(target) = targets.next() else {
                continue;
            };
            if targets.next().is_some() {
                continue;
            }
            let Some(caller) = enclosing(document, query.span()) else {
                continue;
            };
            let edge = (caller, target, query.span());
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
    }
    edges
}

// Call-hierarchy edges add direct `my` selector relations. Member reference
// inventories stay with the readonly member report, so `references` keeps the
// plain edge set.
fn hierarchy_edges(
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
) -> Vec<(
    OriginalDeclarationIdentity,
    OriginalDeclarationIdentity,
    Span,
)> {
    let mut edges = edges(documents, workspace);
    for document in documents {
        for edge in source_self_method_edges(document) {
            if !edges.contains(&edge) {
                edges.push(edge);
            }
        }
    }
    edges
}

/// One call: the declaration whose body holds it, the declaration it runs, and
/// the word that names that declaration.
pub type CallEdge = (
    OriginalDeclarationIdentity,
    OriginalDeclarationIdentity,
    Span,
);

/// The proved edges, and each of `named` whose word has no proved one.
fn joined_edges(
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
    named: &[CallEdge],
) -> Vec<CallEdge> {
    let mut edges = hierarchy_edges(documents, workspace);
    for edge in named {
        let proved = edges
            .iter()
            .any(|(caller, _, span)| caller.uri() == edge.0.uri() && *span == edge.2);
        if !proved {
            edges.push(edge.clone());
        }
    }
    edges
}

/// The declaration whose body holds the call at `span`: the document for a
/// call at the top level, `None` for a word of a class definition.
#[must_use]
pub fn caller_at(
    document: &OriginalCallDocument<'_>,
    span: Span,
) -> Option<OriginalDeclarationIdentity> {
    let caller = enclosing(document, span)?;
    let defines_class = matches!(caller.role(), OriginalDeclarationRole::Document)
        && document
            .analysis
            .original_class_declarations()
            .any(|class| {
                let body = class.metadata().body_span;
                body.start() <= span.start() && span.end() <= body.end()
            });
    (!defines_class).then_some(caller)
}

/// Each command word in the body of `caller` that may name a declaration: its
/// span, its text, and whether it is the first word of its command.
#[must_use]
pub fn called_words(
    caller: &OriginalDeclarationIdentity,
    document: &OriginalCallDocument<'_>,
) -> Vec<(Span, String, bool)> {
    let commands = SourceSyntaxStructure::capture_commands(document.source, document.analysis);
    let body = body_span(caller, document.analysis);
    let mut words = Vec::new();
    for command in commands.into_iter().flatten() {
        for (index, (token, text)) in command.argv.iter().zip(&command.texts).take(2).enumerate() {
            let inside = body.is_some_and(|body| {
                body.start() <= token.span.start() && token.span.end() <= body.end()
            });
            if inside && caller_at(document, token.span).as_ref() == Some(caller) {
                words.push((token.span, text.clone(), index == 0));
            }
        }
    }
    words
}

/// Incoming readonly source call edges, grouped by actual owning declaration.
/// Every supplied document must independently retain complete source currency.
/// `named` adds the calls that are known by name only.
#[must_use]
pub fn incoming(
    target: &OriginalDeclarationIdentity,
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
    named: &[CallEdge],
) -> Vec<(String, IncomingCall)> {
    if !documents
        .iter()
        .any(|doc| target.is_current(doc.uri, doc.source, doc.analysis))
    {
        return Vec::new();
    }
    let mut groups: Vec<(OriginalDeclarationIdentity, Vec<Span>)> = Vec::new();
    for (caller, callee, span) in joined_edges(documents, workspace, named) {
        if &callee != target {
            continue;
        }
        if let Some((_, spans)) = groups.iter_mut().find(|(previous, _)| previous == &caller) {
            spans.push(span);
        } else {
            groups.push((caller, vec![span]));
        }
    }
    groups
        .into_iter()
        .filter_map(|(caller, mut spans)| {
            let document = documents.iter().find(|doc| doc.uri == caller.uri())?;
            spans.sort_by_key(|span| (span.start(), span.end()));
            spans.dedup();
            let index = LineIndex::new_lsp(document.source);
            Some((
                caller.uri().to_owned(),
                IncomingCall {
                    from: item(&caller, document)?,
                    from_ranges: spans
                        .into_iter()
                        .map(|span| span_to_range(document.source, &index, span))
                        .collect(),
                },
            ))
        })
        .collect()
}

/// Outgoing readonly source call edges with independent target document owners.
/// `named` adds the calls that are known by name only.
#[must_use]
pub fn outgoing(
    caller: &OriginalDeclarationIdentity,
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
    named: &[CallEdge],
) -> Vec<(String, OutgoingCall)> {
    let Some(consumer) = documents
        .iter()
        .find(|doc| caller.is_current(doc.uri, doc.source, doc.analysis))
    else {
        return Vec::new();
    };
    let mut groups: Vec<(OriginalDeclarationIdentity, Vec<Span>)> = Vec::new();
    for (from, target, span) in joined_edges(documents, workspace, named) {
        if &from != caller {
            continue;
        }
        if let Some((_, spans)) = groups.iter_mut().find(|(previous, _)| previous == &target) {
            spans.push(span);
        } else {
            groups.push((target, vec![span]));
        }
    }
    groups
        .into_iter()
        .filter_map(|(target, mut spans)| {
            let document = documents.iter().find(|doc| doc.uri == target.uri())?;
            spans.sort_by_key(|span| (span.start(), span.end()));
            spans.dedup();
            let index = LineIndex::new_lsp(consumer.source);
            Some((
                target.uri().to_owned(),
                OutgoingCall {
                    to: item(&target, document)?,
                    from_ranges: spans
                        .into_iter()
                        .map(|span| span_to_range(consumer.source, &index, span))
                        .collect(),
                },
            ))
        })
        .collect()
}

/// Reference locations for one independently current source declaration.
/// Every consuming document retains its own lookup and complete source.
#[must_use]
pub fn references(
    identity: &OriginalDeclarationIdentity,
    documents: &[OriginalCallDocument<'_>],
    workspace: Option<&WorkspaceIndex>,
) -> Vec<(String, Span)> {
    let Some(owner) = documents
        .iter()
        .find(|doc| identity.is_current(doc.uri, doc.source, doc.analysis))
    else {
        return Vec::new();
    };
    let duplicate_owner = documents
        .iter()
        .filter(|document| {
            let Some(rows) =
                original_declarations(document.uri, document.source, document.analysis)
            else {
                return false;
            };
            rows.iter().any(|row| {
                row.role() == identity.role()
                    && row.site() == identity.site()
                    && row.image() == identity.image()
                    && row.config() == identity.config()
            })
        })
        .count()
        != 1;
    if duplicate_owner {
        return Vec::new();
    }
    let mut locations = Vec::new();
    match identity.role() {
        OriginalDeclarationRole::Procedure => {
            if identity.procedure_metadata(owner.analysis).is_none() {
                return Vec::new();
            }
            for document in documents {
                let calls = OriginalProcedureCalls::capture(*document);
                for invocation in &document.analysis.command_invocations {
                    let Some(calls) = calls.as_ref() else {
                        continue;
                    };
                    if procedure_target(documents, calls, invocation).as_ref() == Some(identity) {
                        locations.push((document.uri.to_owned(), invocation.range));
                    }
                }
                for occurrence in
                    math_function_symbol::occurrences(document.source, document.analysis)
                        .into_iter()
                        .flatten()
                {
                    if math_target(documents, document, &occurrence).as_ref() == Some(identity) {
                        locations.push((document.uri.to_owned(), occurrence.span()));
                    }
                }
            }
        }
        OriginalDeclarationRole::Class => {
            let Some(declaration) = identity.class_metadata(owner.analysis) else {
                return Vec::new();
            };
            for document in documents {
                for invocation in &document.analysis.command_invocations {
                    if declarations::invocation_targets_declaration_in(
                        document.source,
                        document.analysis,
                        owner.source,
                        owner.analysis,
                        invocation,
                        declaration,
                        true,
                    ) {
                        locations.push((document.uri.to_owned(), invocation.range));
                    }
                }
            }
        }
        OriginalDeclarationRole::Method(_) => {
            for (caller, target, span) in edges(documents, workspace) {
                if target == *identity {
                    locations.push((caller.uri().to_owned(), span));
                }
            }
        }
        OriginalDeclarationRole::Property(_)
        | OriginalDeclarationRole::Special(_, _)
        | OriginalDeclarationRole::Document => {}
    }
    locations.sort_by(|a, b| (&a.0, a.1.start(), a.1.end()).cmp(&(&b.0, b.1.start(), b.1.end())));
    locations.dedup();
    locations
}
