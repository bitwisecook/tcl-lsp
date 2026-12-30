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

//! Method rename by name, for a program whose member proof is incomplete.
//!
//! The proved plan (`original_member_rename`) needs every receiver and every
//! class of the override family closed. This one runs the name-based hazard
//! gate and family edits instead, and keeps the refusal when the method's name
//! is written anywhere those edits do not explain.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_ide_names::receiver_identity::{
    WorkspaceCommands, WorkspaceMethodWord, class_object_calls, method_at_command,
    object_method_rename_at, object_method_sites_at, workspace_method_words,
};
use tower_lsp_server::ls_types::Location;

use super::advised::{refusal_code, whole_words};
use super::{
    AnalysisResult, Backend, DocumentSourceResult, DocumentState, Position, PrepareRenameResponse,
    TextEdit, Uri, WorkspaceEdit, core_rename, core_rename_safety, jsonrpc, lift_lsp_range,
    line_col_to_byte_offset, rename_refusal_error,
};
use crate::method_families::{
    ConsumerCoverage, ConsumerTarget, MethodFamilyClasses, instances_run_class_method,
};

/// Codes with which the proved member plan says it could not see enough.
const COVERAGE_REFUSALS: [&str; 4] = [
    "unknown-current-source-member-roster",
    "unclosed-original-member-family",
    "incomplete-original-member-coverage",
    "unclosed-original-member-name-links",
];

pub(super) fn refused_for_member_coverage(refusal: &jsonrpc::Error) -> bool {
    refusal_code(refusal).is_some_and(|code| COVERAGE_REFUSALS.contains(&code))
}

/// What tells a word that names the renamed method from one that names another
/// method spelled the same.
struct OtherMethods {
    /// Words of the edited document already matched to another object.
    spans: Vec<tcl_lexer::Span>,
    /// The classes whose instances reach the renamed method, and the commands
    /// of the workspace.
    classes: Option<(Vec<String>, Arc<WorkspaceCommands>)>,
    /// The renamed method is one of the class object itself.
    on_class_object: bool,
    /// The classes whose instances do not run that class method.
    instances_apart: HashSet<String>,
}

impl OtherMethods {
    fn words_in(
        &self,
        source: &str,
        analysis: &AnalysisResult,
        method: &str,
    ) -> Vec<tcl_lexer::Span> {
        self.classes.as_ref().map_or_default(|(family, commands)| {
            let words = workspace_method_words(analysis, source, method, commands);
            if self.on_class_object {
                return class_object_calls(analysis, source, method, commands)
                    .iter()
                    .filter(|call| !family.contains(&call.class))
                    .chain(
                        (words.named.iter())
                            .filter(|word| self.instances_apart.contains(&word.class)),
                    )
                    .map(WorkspaceMethodWord::span)
                    .chain(words.unrelated)
                    .collect();
            }
            words
                .named
                .iter()
                .filter(|word| {
                    !family.contains(&word.class) && commands.classes.contains(&word.class)
                })
                .chain(&class_object_calls(analysis, source, method, commands))
                .map(WorkspaceMethodWord::span)
                .chain(words.unrelated)
                .collect()
        })
    }
}

/// Whether `source` writes `method` at a place that neither the edits nor a
/// record of some other symbol explains.
fn has_an_unexplained_word(
    source: &str,
    analysis: &AnalysisResult,
    method: &str,
    edited: &HashSet<u32>,
    others: &[tcl_lexer::Span],
) -> bool {
    let mut open: Vec<(usize, usize)> = whole_words(source, method)
        .filter(|&(start, _)| !u32::try_from(start).is_ok_and(|start| edited.contains(&start)))
        .collect();
    if open.is_empty() {
        return false;
    }
    let mut explain = |span: tcl_lexer::Span| {
        open.retain(|&(start, end)| {
            !(span.start() as usize <= start && end <= span.end() as usize)
        });
    };
    for other in others {
        explain(*other);
    }
    for class in analysis.all_classes.values() {
        explain(class.name_span);
        for method in class.methods.values().chain(class.class_methods.values()) {
            explain(method.name_span);
        }
    }
    for (_, span) in &analysis.proc_declaration_sites {
        explain(*span);
    }
    for invocation in &analysis.command_invocations {
        explain(invocation.range);
    }
    tcl_ide_model::executable_regions::visit_analysis_executable_commands(
        source,
        analysis,
        &mut |command, _, _| {
            if let Some(call) = method_at_command(analysis, source, command)
                && !edited.contains(&call.method().name_span.start())
            {
                explain(call.selector());
            }
            false
        },
    );
    !open.is_empty()
}

/// Where the cursor's method is declared, when `pos` is a word inside the
/// class body that only the method's name connects to it.
fn declaration_of_enclosing_member(
    doc: &DocumentState,
    view: &AnalysisResult,
    pos: Position,
) -> Option<Position> {
    let word = core_rename::original_word_prepare_at(&doc.text, pos.line, pos.character, view)?
        .placeholder;
    let cursor = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
        .and_then(|offset| u32::try_from(offset).ok())?;
    let (class, method, is_classmethod) =
        core_rename::untargeted_member_rename_target(view, &word, cursor)?;
    let class = view.all_classes.get(&class)?;
    let members = if is_classmethod {
        &class.class_methods
    } else {
        &class.methods
    };
    let range = tcl_ide_model::positions::span_to_range(
        &doc.text,
        &doc.line_index,
        members.get(&method)?.name_span,
    );
    Some(lift_lsp_range(range).start)
}

impl Backend {
    /// The method rename the names support, a refusal that says which call is
    /// in the way, or `None` to keep the proved plan's refusal.
    pub(super) async fn advised_method_rename(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        new_name: &str,
    ) -> DocumentSourceResult<Option<jsonrpc::Result<WorkspaceEdit>>> {
        let view = analysis.for_name_advice();
        if let Some(edit) = self
            .advised_object_method_rename(uri, doc, &view, pos, new_name)
            .await?
        {
            return Ok(Some(edit));
        }
        let mut pos = pos;
        let mut target = self
            .resolve_method_rename_target(uri, doc, &view, pos)
            .await?;
        if target.is_none()
            && let Some(declaration) = declaration_of_enclosing_member(doc, &view, pos)
        {
            pos = declaration;
            target = self
                .resolve_method_rename_target(uri, doc, &view, pos)
                .await?;
        }
        let listed = self
            .reference_locations(uri, doc, analysis, pos, true)
            .await?;
        if target.is_none()
            && let Some(declaration) = listed.iter().find(|site| {
                site.uri == *uri
                    && view.all_classes.values().any(|class| {
                        class
                            .methods
                            .values()
                            .chain(class.class_methods.values())
                            .any(|method| {
                                lift_lsp_range(tcl_ide_model::positions::span_to_range(
                                    &doc.text,
                                    &doc.line_index,
                                    method.name_span,
                                )) == site.range
                            })
                    })
            })
        {
            pos = declaration.range.start;
            target = self
                .resolve_method_rename_target(uri, doc, &view, pos)
                .await?;
        }
        let Some((class, method, is_classmethod)) = target else {
            return Ok(None);
        };
        if let Some(refusal) = self
            .method_rename_refusal(uri, doc, &view, pos, new_name)
            .await?
        {
            return Ok(Some(Err(rename_refusal_error(&refusal))));
        }
        let Some(mut changes) = self
            .method_family_rename_tier(uri, doc, &view, pos, new_name)
            .await?
        else {
            return Ok(None);
        };
        self.add_listed_calls(uri, &method, listed, new_name, &mut changes)
            .await?;
        let classes = self
            .method_family_classes(
                tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
                ConsumerTarget {
                    seed_class: &class,
                    method: &method,
                    is_classmethod,
                    coverage: ConsumerCoverage::ConstructorSites,
                },
            )
            .await
            .map(|classes| (classes.reaching, classes.commands));
        let instances_apart = match &classes {
            Some((_, commands)) if is_classmethod => {
                let index = self.session.workspace.workspace_index.read().await;
                (commands.classes.iter())
                    .filter(|class| !instances_run_class_method(&index, class, &method))
                    .cloned()
                    .collect()
            }
            _ => HashSet::new(),
        };
        let others = OtherMethods {
            spans: Vec::new(),
            classes,
            on_class_object: is_classmethod,
            instances_apart,
        };
        Ok(self
            .edits_explain_every_word(uri, &method, &changes, &others)
            .await?
            .then_some(Ok(WorkspaceEdit {
                changes: Some(changes),
                document_changes: None,
                change_annotations: None,
            })))
    }

    /// `edit` without the `[CLS new] m` calls whose `CLS` is another file's
    /// class or command, which a plan over one document's own names includes.
    /// `None` where a procedure of the workspace may return either, or the plan
    /// is for another class.
    pub(super) async fn method_edit_in_workspace(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        mut edit: WorkspaceEdit,
    ) -> DocumentSourceResult<Option<WorkspaceEdit>> {
        let view = analysis.for_name_advice();
        let Some((class, method, false)) = self
            .resolve_method_rename_target(uri, doc, &view, pos)
            .await?
        else {
            return Ok(Some(edit));
        };
        let Some(changes) = edit.changes.as_mut() else {
            return Ok(Some(edit));
        };
        let Some(MethodFamilyClasses {
            family, commands, ..
        }) = self
            .method_family_classes(
                tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
                ConsumerTarget {
                    seed_class: &class,
                    method: &method,
                    is_classmethod: false,
                    coverage: ConsumerCoverage::ConstructorSites,
                },
            )
            .await
        else {
            return Ok(Some(edit));
        };
        for (owner, source, analysis) in &self.original_declaration_documents(uri).await? {
            let Some((_, edits)) = changes
                .iter_mut()
                .find(|(edited, _)| edited.as_str() == owner)
            else {
                continue;
            };
            let words =
                workspace_method_words(&analysis.for_name_advice(), source, &method, &commands);
            let covers = |edit: &TextEdit, span: tcl_lexer::Span| {
                let start = edit.range.start;
                line_col_to_byte_offset(source, start.line, start.character)
                    == Some(span.start() as usize)
            };
            // The plan took this file's class for the one the cursor means.
            if analysis
                .all_classes
                .iter()
                .filter(|(name, _)| !family.contains(name))
                .filter_map(|(_, class)| class.methods.get(&method))
                .any(|declared| edits.iter().any(|edit| covers(edit, declared.name_span)))
            {
                return Ok(None);
            }
            let unsettled = words
                .elsewhere
                .iter()
                .filter(|span| !words.unrelated.contains(span));
            if unsettled
                .into_iter()
                .any(|span| edits.iter().any(|edit| covers(edit, *span)))
            {
                return Ok(None);
            }
            let other: Vec<_> = words
                .named
                .iter()
                .filter(|word| {
                    !family.contains(&word.class) && commands.classes.contains(&word.class)
                })
                .map(tcl_ide_names::receiver_identity::WorkspaceMethodWord::span)
                .chain(words.unrelated)
                .collect();
            edits.retain(|edit| !other.iter().any(|span| covers(edit, *span)));
        }
        changes.retain(|_, edits| !edits.is_empty());
        Ok(Some(edit))
    }

    /// Adds the calls that Find References lists and the override family's own
    /// scan does not follow, such as `[self class] make` or `[list $o tick]`.
    /// A listed `next` does not spell the name and stays.
    async fn add_listed_calls(
        &self,
        uri: &Uri,
        method: &str,
        listed: Vec<Location>,
        new_name: &str,
        changes: &mut HashMap<Uri, Vec<TextEdit>>,
    ) -> DocumentSourceResult<()> {
        let documents = self.original_declaration_documents(uri).await?;
        for site in listed {
            let Some((_, source, _)) = documents
                .iter()
                .find(|(owner, _, _)| owner == site.uri.as_str())
            else {
                continue;
            };
            let offset = |position: Position| {
                line_col_to_byte_offset(source, position.line, position.character)
            };
            let word = offset(site.range.start)
                .zip(offset(site.range.end))
                .and_then(|(start, end)| source.get(start..end));
            if word != Some(method) {
                continue;
            }
            let edits = changes.entry(site.uri).or_default();
            if edits.iter().all(|edit| edit.range != site.range) {
                edits.push(TextEdit {
                    range: site.range,
                    new_text: new_name.to_owned(),
                });
            }
        }
        Ok(())
    }

    /// The rename of a method installed on one object or why it is refused,
    /// and `None` when the cursor names no such method.
    async fn advised_object_method_rename(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        view: &AnalysisResult,
        pos: Position,
        new_name: &str,
    ) -> DocumentSourceResult<Option<jsonrpc::Result<WorkspaceEdit>>> {
        let refuse = |reason: String| {
            Ok(Some(Err(rename_refusal_error(
                &core_rename_safety::RenameRefusal {
                    reason: format!("cannot rename to `{new_name}`: {reason}"),
                    range: None,
                },
            ))))
        };
        let planned = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok())
            .and_then(|cursor| object_method_rename_at(view, &doc.text, cursor, new_name));
        let rename = match planned {
            None => return Ok(None),
            Some(Ok(rename)) => rename,
            Some(Err(reason)) => return refuse(reason),
        };
        if !core_rename::is_safe_symbol_name(new_name) {
            return refuse("it is not a name every call can write".to_owned());
        }
        let mut edits = Vec::new();
        super::merge_span_edits(
            &mut edits,
            rename.sites,
            &doc.line_index,
            &doc.text,
            new_name,
        );
        let changes = HashMap::from([(uri.clone(), edits)]);
        let others = OtherMethods {
            spans: rename.others,
            classes: None,
            on_class_object: false,
            instances_apart: HashSet::new(),
        };
        if !self
            .edits_explain_every_word(uri, &rename.name, &changes, &others)
            .await?
        {
            return refuse(format!(
                "some mention of `{}` cannot be matched to an object",
                rename.name
            ));
        }
        Ok(Some(Ok(WorkspaceEdit {
            changes: Some(changes),
            document_changes: None,
            change_annotations: None,
        })))
    }

    async fn edits_explain_every_word(
        &self,
        uri: &Uri,
        method: &str,
        changes: &HashMap<Uri, Vec<TextEdit>>,
        others: &OtherMethods,
    ) -> DocumentSourceResult<bool> {
        let documents = self.original_declaration_documents(uri).await?;
        for (owner, source, analysis) in &documents {
            let edited: HashSet<u32> = changes
                .iter()
                .filter(|(changed, _)| changed.as_str() == owner)
                .flat_map(|(_, edits)| edits)
                .filter_map(|edit| {
                    line_col_to_byte_offset(
                        source,
                        edit.range.start.line,
                        edit.range.start.character,
                    )
                })
                .filter_map(|offset| u32::try_from(offset).ok())
                .collect();
            let view = analysis.for_name_advice();
            let explained: &[_] = if owner == uri.as_str() {
                &others.spans
            } else {
                &[]
            };
            let words = others.words_in(source, &view, method);
            let elsewhere: Vec<_> = explained.iter().copied().chain(words).collect();
            if has_an_unexplained_word(source, &view, method, &edited, &elsewhere) {
                return Ok(false);
            }
        }
        // An edit in a document this census does not hold cannot be checked.
        Ok(changes.keys().all(|changed| {
            documents
                .iter()
                .any(|(owner, _, _)| owner == changed.as_str())
        }))
    }

    /// The method word at `pos`, when the names identify its method.
    pub(super) async fn advised_method_prepare(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> DocumentSourceResult<Option<PrepareRenameResponse>> {
        let view = analysis.for_name_advice();
        let Some(cursor) = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok())
        else {
            return Ok(None);
        };
        let covers = |span: &tcl_lexer::Span| span.start() <= cursor && cursor <= span.end();
        let target = self
            .resolve_method_rename_target(uri, doc, &view, pos)
            .await?;
        // The document alone may not say which class the receiver is.
        let word = match target {
            Some((_, method, _)) => {
                if let Some(word) = core_rename::prepare_rename_in_program(
                    &doc.text,
                    pos.line,
                    pos.character,
                    &view,
                    tcl_ide_names::call_resolution::CallResolution::document_only(),
                ) {
                    return Ok(Some(PrepareRenameResponse::RangeWithPlaceholder {
                        range: lift_lsp_range(word.range),
                        placeholder: word.placeholder,
                    }));
                }
                whole_words(&doc.text, &method)
                    .filter_map(|(start, end)| {
                        let span = (u32::try_from(start).ok()?, u32::try_from(end).ok()?);
                        Some(tcl_lexer::Span::new(span.0, span.1))
                    })
                    .find(covers)
            }
            None => object_method_sites_at(&view, &doc.text, cursor).and_then(|sites| {
                let mut words = sites.declarations.into_iter().chain(sites.calls);
                words.find(covers)
            }),
        };
        Ok(word.and_then(|span| {
            Some(PrepareRenameResponse::RangeWithPlaceholder {
                range: lift_lsp_range(tcl_ide_model::positions::span_to_range(
                    &doc.text,
                    &doc.line_index,
                    span,
                )),
                placeholder: doc.text.get(span.as_range())?.to_owned(),
            })
        }))
    }
}
