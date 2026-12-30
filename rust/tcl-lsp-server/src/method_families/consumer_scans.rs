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

//! Call sites in documents that only consume a class.

use super::super::Backend;
use super::super::documents::DocumentSourceResult;
use super::{ConsumerScan, ConsumerTarget};
use std::collections::{BTreeSet, HashSet};
use std::str::FromStr;
use std::sync::Arc;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_names::receiver_identity::{
    ConstructedReceiver, MadeInstances, WorkspaceCommands, WorkspaceMethodWord, class_object_calls,
    constructed_receiver, constructor_call_at, made_instances, selector_at, workspace_method_words,
};
use tcl_ide_nav::references as core_references;
use tcl_ide_workspace::workspace_index::{MethodAccess, WorkspaceIndex};
use tower_lsp_server::ls_types::{Position, Range, Uri};

/// How wide a document set a pure-consumer method scan covers.
///
/// The narrow set is "documents that invoke a family constructor", which is
/// what the index can answer cheaply — and it is a real ceiling: a consumer
/// that *receives* an instance without constructing one (through a global, a
/// dict entry, a callback registered elsewhere, a proc parameter fed from
/// another file) invokes no constructor, so it appears in no index table and
/// is invisible to both the scan and the gate.
///
/// A **rename** cannot live with that ceiling: an unseen `$who speak` is a
/// call left naming a member that no longer exists, and a gate that never
/// scans the document cannot refuse either.  So rename widens to every
/// indexed document — the gate then sees the untracked receiver and refuses,
/// or the collector types it through the workspace class oracle and rewrites
/// it.  Find All References keeps the narrow set: it is an interactive query
/// whose worst outcome is a missing result, and widening it would re-analyse
/// the whole workspace on every invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum ConsumerCoverage {
    /// Documents invoking a family constructor, plus the request's own.
    ConstructorSites,
    /// Every indexed document.
    WholeWorkspace,
}

/// One document a consumer scan visits, with the text and index needed to
/// lift its spans to LSP ranges.
struct ConsumerDoc {
    pub(in super::super) uri: Uri,
    /// Shares the document snapshot's text handle rather than copying the
    /// buffer per candidate document.
    pub(in super::super) text: Arc<str>,
    pub(in super::super) dialect: String,
    pub(in super::super) line_index: tcl_lexer::LineIndex,
}

/// What the documents of a method scan say about the method's name.
#[derive(Default)]
pub(in super::super) struct ConsumerSites {
    /// Call sites of the method, per document.
    pub(in super::super) calls: Vec<(Uri, Vec<Range>)>,
    /// Words that spell the name and reach another command or class. A scan
    /// that knows only its own document may list them.
    pub(in super::super) foreign: Vec<(Uri, Vec<Range>)>,
    /// The `calls` in a callback on the object's own command that run another
    /// declaration of the family. A rename still edits them.
    pub(in super::super) other_callbacks: Vec<(Uri, Vec<Range>)>,
}

/// The sites of one document, as [`ConsumerSites`] lists them.
#[derive(Default)]
struct DocumentSites {
    calls: Vec<Range>,
    foreign: Vec<Range>,
    other_callbacks: Vec<Range>,
}

impl ConsumerSites {
    pub(in super::super) fn is_foreign(&self, uri: &Uri, range: &Range) -> bool {
        lists(&self.foreign, uri, range)
    }

    /// Whether the word is a callback that runs another member of the family.
    pub(in super::super) fn is_other_callback(&self, uri: &Uri, range: &Range) -> bool {
        lists(&self.other_callbacks, uri, range)
    }
}

fn lists(sites: &[(Uri, Vec<Range>)], uri: &Uri, range: &Range) -> bool {
    sites
        .iter()
        .any(|(owner, ranges)| owner == uri && ranges.contains(range))
}

fn lift_spans(doc: &ConsumerDoc, spans: Vec<tcl_lexer::Span>) -> Vec<Range> {
    let position = |offset: u32| {
        let at = doc.line_index.position_at_utf16(offset, &doc.text);
        Position {
            line: at.line,
            character: at.character.get(),
        }
    };
    let mut ranges: Vec<Range> = spans
        .into_iter()
        .map(|span| Range {
            start: position(span.start()),
            end: position(span.end()),
        })
        .collect();
    // Stable order regardless of which family class matched a site first,
    // so a rename's edit list and the reference peek's location list are
    // reproducible across runs.
    ranges.sort_by_key(|r| (r.start.line, r.start.character, r.end.line, r.end.character));
    ranges.dedup();
    ranges
}

/// The classes of one method's override family.
pub(crate) struct MethodFamilyClasses {
    pub(crate) family: Vec<String>,
    /// Those whose instances, or for a class method whose own commands, reach
    /// the method: a later `classmethod` of the name takes the instances away.
    pub(crate) reaching: Vec<String>,
    pub(crate) commands: Arc<WorkspaceCommands>,
}

/// Whether an instance of `class` runs a class method for `method`.
pub(crate) fn instances_run_class_method(
    index: &WorkspaceIndex,
    class: &str,
    method: &str,
) -> bool {
    index
        .method_dispatch_chain(class, method, MethodAccess::Internal)
        .first()
        .is_some_and(|provider| provider.class_method_of_instances(method).is_some())
}

impl Backend {
    /// The method and the receiver of a `[CLS new] m` call at `pos`, resolved
    /// against the commands of the whole workspace.
    pub(in super::super) async fn constructed_receiver_at(
        &self,
        doc: (&str, &'static tcl_dialect::DialectProfile),
        analysis: &AnalysisResult,
        pos: Position,
    ) -> Option<(String, ConstructedReceiver)> {
        let (source, dialect) = doc;
        let cursor =
            tcl_lsp_session::positions::line_col_to_byte_offset(source, pos.line, pos.character)
                .and_then(|offset| u32::try_from(offset).ok())?;
        let view = analysis.for_name_advice();
        let call = constructor_call_at(&view, source, cursor)?;
        let registry = crate::registry_for_dialect(&self.session.packs, dialect.name).await;
        let index = self.session.workspace.workspace_index.read().await;
        let commands = index.commands(registry.facts());
        drop(index);
        let receiver = constructed_receiver(&view, source, &call, &commands);
        Some((call.texts.get(1)?.clone(), receiver))
    }

    /// The method at `pos` where only the text says which workspace class its
    /// object is of: no receiver is typed after a call the analysis cannot
    /// follow, such as `puts [info script]`.
    pub(in super::super) async fn workspace_method_at(
        &self,
        (source, dialect): (&str, &'static tcl_dialect::DialectProfile),
        analysis: &AnalysisResult,
        pos: Position,
    ) -> Option<(String, String, bool, MethodAccess)> {
        let cursor =
            tcl_lsp_session::positions::line_col_to_byte_offset(source, pos.line, pos.character)
                .and_then(|offset| u32::try_from(offset).ok())?;
        let view = analysis.for_name_advice();
        let method = selector_at(&view, source, cursor)?;
        let registry = crate::registry_for_dialect(&self.session.packs, dialect.name).await;
        let index = self.session.workspace.workspace_index.read().await;
        let commands = index.commands(registry.facts());
        drop(index);
        if !commands.methods.contains(&method) {
            return None;
        }
        let at_cursor = |word: &WorkspaceMethodWord| word.start <= cursor && cursor <= word.end;
        let Some(word) = workspace_method_words(&view, source, &method, &commands)
            .named
            .into_iter()
            .find(at_cursor)
        else {
            let call = class_object_calls(&view, source, &method, &commands)
                .into_iter()
                .find(at_cursor)?;
            return Some((call.class, method, true, MethodAccess::External));
        };
        let access = if word.internal {
            MethodAccess::Internal
        } else {
            MethodAccess::External
        };
        Some((word.class, method, false, access))
    }

    /// Cross-file references from **pure-consumer** documents: `$obj method`
    /// sites where `$obj` is an instance of a class in `(seed_class, method)`'s
    /// override family / inheritor set, in a document that only *uses* the class
    /// (defines no part of it) and so is invisible to
    /// [`Self::cross_file_method_references`].
    ///
    /// Bounds the scan to documents that construct a family instance (via the
    /// index's invocation records) plus the current document — whose consumer
    /// sites the single-document provider also missed — and re-analyses each
    /// with the workspace class oracle so `instance_classes` resolves the
    /// cross-file constructor.  Declarations are never here (a consumer declares
    /// none), so this is independent of `include_declaration`.
    pub(in super::super) async fn cross_file_consumer_method_references(
        &self,
        current_uri: &Uri,
        current_source: &str,
        current_dialect: &'static tcl_dialect::DialectProfile,
        seed_class: &str,
        method: &str,
        is_classmethod: bool,
    ) -> DocumentSourceResult<ConsumerSites> {
        self.consumer_method_site_ranges(
            current_uri,
            current_source,
            current_dialect,
            ConsumerTarget {
                seed_class,
                method,
                is_classmethod,
                coverage: ConsumerCoverage::ConstructorSites,
            },
        )
        .await
    }

    /// The pure-consumer `$obj method` / bare classmethod-dispatch sites of
    /// `(seed_class, method)`, grouped per document as LSP ranges.
    ///
    /// The one resolver behind **both** the consumer leg of Find All
    /// References ([`Self::cross_file_consumer_method_references`]) and the
    /// consumer leg of rename ([`Self::cross_file_method_rename`]).  They
    /// must agree site-for-site: a site references sees but rename misses is
    /// a call left bound to a name that no longer exists, so the two never
    /// re-derive the set independently.
    pub(in super::super) async fn consumer_method_site_ranges(
        &self,
        current_uri: &Uri,
        current_source: &str,
        current_dialect: &'static tcl_dialect::DialectProfile,
        target: ConsumerTarget<'_>,
    ) -> DocumentSourceResult<ConsumerSites> {
        let (method, is_classmethod) = (target.method, target.is_classmethod);
        let Some(plan) = self.consumer_scan_plan(current_dialect, target).await else {
            return Ok(ConsumerSites::default());
        };
        let mut out = ConsumerSites::default();
        let mut scanned: HashSet<String> = HashSet::new();
        let current = current_uri.as_str().to_owned();
        let callers: HashSet<&String> = plan.consumer_uris.iter().chain([&current]).collect();
        for u in plan
            .consumer_uris
            .iter()
            .chain([&current])
            .chain(&plan.family_uris)
            .cloned()
        {
            if !scanned.insert(u.clone()) {
                continue;
            }
            let doc = if u == current_uri.as_str() {
                ConsumerDoc {
                    uri: current_uri.clone(),
                    text: Arc::from(current_source),
                    dialect: current_dialect.name.to_owned(),
                    // The LSP EOL model, matching the `line_index` the sibling
                    // branch takes straight off the stored `DocumentState`.
                    line_index: tcl_lexer::LineIndex::new_lsp(current_source),
                }
            } else {
                let Ok(parsed) = Uri::from_str(&u) else {
                    continue;
                };
                let Some(state) = self.read_document(&parsed).await? else {
                    continue;
                };
                ConsumerDoc {
                    uri: parsed,
                    text: state.text.clone(),
                    dialect: state.dialect.clone(),
                    line_index: state.line_index.clone(),
                }
            };
            let sites = self
                .consumer_ranges_in_document(&doc, &plan, method, is_classmethod)
                .await?;
            if !sites.foreign.is_empty() {
                out.foreign.push((doc.uri.clone(), sites.foreign));
            }
            if !sites.other_callbacks.is_empty() {
                out.other_callbacks
                    .push((doc.uri.clone(), sites.other_callbacks));
            }
            if !sites.calls.is_empty() && callers.contains(&u) {
                out.calls.push((doc.uri, sites.calls));
            }
        }
        Ok(out)
    }

    /// The classes that `target`'s method belongs to, and the commands of the
    /// workspace.
    pub(in super::super) async fn method_family_classes(
        &self,
        dialect: &'static tcl_dialect::DialectProfile,
        target: ConsumerTarget<'_>,
    ) -> Option<MethodFamilyClasses> {
        let plan = self.consumer_scan_plan(dialect, target).await?;
        let reaching = if target.is_classmethod {
            plan.classmethod_cmd_names
        } else {
            let through_class = &plan.through_class;
            (plan.family.iter())
                .filter(|class| !through_class.contains(*class))
                .cloned()
                .collect()
        };
        Some(MethodFamilyClasses {
            family: plan.family,
            reaching,
            commands: plan.commands,
        })
    }

    /// What the procedures and methods of `files` make, once every one of them
    /// has been read.
    async fn instances_made_in(
        &self,
        files: &BTreeSet<String>,
        commands: &WorkspaceCommands,
    ) -> Option<MadeInstances> {
        let mut made = MadeInstances::default();
        for file in files {
            let uri = Uri::from_str(file).ok()?;
            let state = self.read_document(&uri).await.ok()??;
            let profile = tcl_registry::model::ingress::profile_for_dialect(&state.dialect);
            let analysis = self
                .analyse_with_workspace_classes(&uri, &state.text, profile)
                .await
                .ok()?;
            let own = made_instances(&analysis.for_name_advice(), &state.text, commands);
            made.procedures.extend(own.procedures);
            made.methods.extend(own.methods);
        }
        Some(made)
    }

    /// The family classes, candidate consumer documents, and classmethod
    /// dispatch heads for `(seed_class, method)` — one index read.  `None`
    /// when the family is empty (the class isn't indexed yet), which means
    /// there is nothing for a consumer scan to match against.
    ///
    /// `classmethod_cmd_names` carries the workspace-wide answer to "given
    /// `is_classmethod` is true, which class names bare-dispatch it" — a
    /// pure-consumer document (e.g. one that only calls `Factory make`) has
    /// no local `ClassDef` for `Factory`, so
    /// `core_references::obj_method_call_sites` cannot derive this itself the
    /// way the same-document path does.
    pub(super) async fn consumer_scan_plan(
        &self,
        dialect: &'static tcl_dialect::DialectProfile,
        target: ConsumerTarget<'_>,
    ) -> Option<ConsumerScan> {
        let ConsumerTarget {
            seed_class,
            method,
            is_classmethod,
            coverage,
        } = target;
        let dialect_registry = crate::registry_for_dialect(&self.session.packs, dialect.name).await;
        let index = self.session.workspace.workspace_index.read().await;
        let definers = index.method_override_family(seed_class, method);
        let inheritors = index.method_inheritor_classes(seed_class, method);
        let classmethod_cmd_names = Self::classmethod_dispatch_names(
            &definers,
            &inheritors,
            method,
            is_classmethod,
            dialect,
        );
        let mut family: Vec<String> = definers
            .iter()
            .map(|wc| wc.qualified_name.clone())
            .collect();
        family.extend(inheritors.iter().map(|wc| wc.qualified_name.clone()));
        if family.is_empty() {
            return None;
        }
        family.sort();
        family.dedup();
        let mut family_uris: Vec<String> = definers
            .iter()
            .chain(inheritors.iter())
            .map(|wc| wc.uri.clone())
            .collect();
        family_uris.sort();
        family_uris.dedup();
        let family_norm: HashSet<&str> = family
            .iter()
            .map(|s| tcl_syntax::naming::unroot_rooted_key(s).unwrap_or(s))
            .collect();
        // The index answers with a `HashSet`; sort so the per-document scan
        // order (and so the emitted edit / location order) does not ride on
        // hash iteration order.
        let mut consumer_uris: Vec<String> = match coverage {
            ConsumerCoverage::ConstructorSites => index
                .documents_invoking_classes(&family_norm)
                .into_iter()
                .collect(),
            // A document that receives an instance without constructing one
            // invokes no family constructor, so it is in no index table at
            // all — the only set that provably contains it is every document.
            ConsumerCoverage::WholeWorkspace => index.document_uris(),
        };
        consumer_uris.sort();
        consumer_uris.dedup();
        let answered_elsewhere = if is_classmethod {
            HashSet::new()
        } else {
            let provider = |class: &str, access| {
                let chain = index.method_dispatch_chain(class, method, access);
                chain.first().map(|class| class.qualified_name.clone())
            };
            let seed = provider(seed_class, MethodAccess::Internal);
            family
                .iter()
                .filter(|class| provider(class, MethodAccess::External) != seed)
                .cloned()
                .collect()
        };
        let through_class = family
            .iter()
            .filter(|class| instances_run_class_method(&index, class, method))
            .cloned()
            .collect();
        let mut commands = index.commands(dialect_registry.facts());
        let maker_files = index.maker_files(&commands.replaced);
        drop(index);
        if !maker_files.is_empty()
            && let Some(made) = self.instances_made_in(&maker_files, &commands).await
        {
            let index = self.session.workspace.workspace_index.read().await;
            commands.unrelated =
                index.commands_unrelated_to(&family_norm, &commands.replaced, &made, |word| {
                    dialect_registry.is_manufacturer_method(word)
                });
        }
        let commands = Arc::new(commands);
        Some(ConsumerScan {
            family,
            family_uris,
            consumer_uris,
            classmethod_cmd_names,
            commands,
            answered_elsewhere,
            through_class,
        })
    }

    /// The call-site ranges of `method` within one document, and those of its
    /// name that reach something else, scanned
    /// against an analysis carrying the workspace class oracle so a
    /// constructor whose class lives in another file still types `$obj`.
    async fn consumer_ranges_in_document(
        &self,
        doc: &ConsumerDoc,
        plan: &ConsumerScan,
        method: &str,
        is_classmethod: bool,
    ) -> DocumentSourceResult<DocumentSites> {
        let analysis = self
            .analyse_with_workspace_classes(
                &doc.uri,
                &doc.text,
                tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
            )
            .await?
            .for_name_advice();
        let source = doc.text.clone();
        let dialect = doc.dialect.clone();
        let family = plan.family.clone();
        let commands = Arc::clone(&plan.commands);
        let method_owned = method.to_owned();
        let classmethod_cmd_names = plan.classmethod_cmd_names.clone();
        let answered_elsewhere = plan.answered_elsewhere.clone();
        let through_class = plan.through_class.clone();
        let (calls, foreign, other_callbacks) = crate::rt::spawn_blocking(move || {
            // Resolved once for the whole closure rather than per class in the
            // family — the profile is a pure function of `dialect`.
            let profile = tcl_registry::model::ingress::profile_for_dialect(&dialect);
            let mut all: Vec<tcl_lexer::Span> = Vec::new();
            for cq in &family {
                all.extend(core_references::obj_method_call_sites(
                    &source,
                    profile,
                    &analysis,
                    cq,
                    &method_owned,
                    is_classmethod,
                    &classmethod_cmd_names,
                ));
            }
            let mut foreign = Vec::new();
            let mut other_callbacks = Vec::new();
            let words = workspace_method_words(&analysis, &source, &method_owned, &commands);
            if is_classmethod {
                all.extend(
                    (words.named.iter())
                        .filter(|word| through_class.contains(&word.class))
                        .map(WorkspaceMethodWord::span),
                );
                let (ours, others): (Vec<_>, Vec<_>) =
                    class_object_calls(&analysis, &source, &method_owned, &commands)
                        .into_iter()
                        .partition(|call| classmethod_cmd_names.contains(&call.class));
                all.extend(ours.iter().map(WorkspaceMethodWord::span));
                // A class of another file can shadow the one this file declares.
                foreign.extend(
                    others
                        .iter()
                        .filter(|call| !family.contains(&call.class))
                        .map(WorkspaceMethodWord::span),
                );
                all.retain(|site| !foreign.contains(site));
            } else {
                let (ours, others): (Vec<_>, Vec<_>) = words.named.into_iter().partition(|word| {
                    family.contains(&word.class) && !through_class.contains(&word.class)
                });
                foreign = words.elsewhere;
                foreign.extend(
                    others
                        .iter()
                        .map(tcl_ide_names::receiver_identity::WorkspaceMethodWord::span),
                );
                all.retain(|site| !foreign.contains(site));
                all.extend(ours.iter().map(WorkspaceMethodWord::span));
                other_callbacks.extend(
                    ours.iter()
                        .filter(|word| {
                            word.self_callback && answered_elsewhere.contains(&word.class)
                        })
                        .map(WorkspaceMethodWord::span),
                );
            }
            (all, foreign, other_callbacks)
        })
        .await
        .unwrap_or_default();
        Ok(DocumentSites {
            calls: lift_spans(doc, calls),
            foreign: lift_spans(doc, foreign),
            other_callbacks: lift_spans(doc, other_callbacks),
        })
    }
}
