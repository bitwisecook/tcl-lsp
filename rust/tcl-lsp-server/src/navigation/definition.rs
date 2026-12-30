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

//! Go-to-definition: the local provider and its workspace and autoload fallbacks.

use std::collections::HashSet;
use std::sync::Arc;
use tcl_model::input::ResolvedAnalysisInput;

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_ide_model::source_declaration::OriginalDeclarationRole;
use tcl_ide_names::declarations as original_declaration;
use tcl_ide_names::object_dispatch::ExternalObjectDispatchMask;
use tcl_ide_names::original_indexed_location::OriginalIndexedSourceLocation;
use tcl_ide_names::receiver_identity::{ConstructedReceiver, calls_unexported_method};
use tcl_ide_workspace::workspace_index::{self as core_workspace_index, is_displaced_procedure};
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::{Location, Position, Uri};

use crate::documents::{DocumentSourceResult, canonical_file_uri};
use crate::{Backend, DocumentState, readonly_reference_reports};
use tcl_lsp_session::positions::{lift_lsp_range, line_col_to_byte_offset};

use super::{
    LogicalNamespaceLocationsPurpose, LogicalVariableLocationsPurpose, ReadonlyDeclarationLocation,
    ReadonlyDeclarationTarget, position_is_command_head,
};

/// Observations that can require reissuing a failed readonly autoload query.
/// They confer no header, lookup, completion or source-currentness authority.
struct AutoloadQueryObservation {
    request: tcl_ide_workspace::package_resolver::OriginalAutoloadRequest,
    pub(in super::super) inputs_epoch: u64,
    pub(in super::super) factory_generation: u64,
    sidecar: Arc<tcl_lsp_session::db_state::SidecarRevision>,
    sidecar_published: bool,
    pub(in super::super) resolver_revision: u64,
    pub(in super::super) providers: Vec<(String, Option<u64>)>,
}

/// Whether the object hides the method that the call at `pos` names, as
/// `oo::objdefine $o unexport m` does.
fn calls_hidden_method(analysis: &AnalysisResult, source: &str, pos: Position) -> bool {
    matches!(
        tcl_ide_names::object_dispatch::object_dispatch_mask(
            analysis,
            source,
            pos.line,
            pos.character,
        ),
        ExternalObjectDispatchMask::Native | ExternalObjectDispatchMask::ConditionalSource
    )
}

/// Whether the top-level call at `pos` runs before any other file can export
/// the method it names.
fn meets_unexported_method(analysis: &AnalysisResult, source: &str, pos: Position) -> bool {
    analysis.source_targets.is_empty()
        && line_col_to_byte_offset(source, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok())
            .is_some_and(|offset| {
                tcl_ide_names::variable_queries::source_frame_extent(analysis, offset).is_none()
                    && calls_unexported_method(analysis, source, offset)
            })
}

impl Backend {
    fn original_autoload_head_eligible(
        source: &str,
        analysis: &AnalysisResult,
        position: Position,
    ) -> bool {
        !analysis.allows_lexical_declaration_advice()
            && tcl_ide_workspace::package_resolver::original_autoload_request_at(
                source,
                analysis,
                position.line,
                position.character,
            )
            .is_some()
    }

    /// Cross-file `TclOO` method definition: a `$obj method` / `my method`
    /// call (or a method-name cursor in a class body) whose defining class
    /// lives in another file — e.g. an inherited method declared in the
    /// base class's own document.  A method call's head is `$obj`, not the
    /// method token, so this is not gated on `on_command_head`.  Resolved
    /// oracle-aware so a pure-consumer receiver (class defined elsewhere)
    /// still identifies the method, and access-context-aware so an
    /// external call resolves the exported dispatch entry only.
    async fn appliance_method_definition(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
    ) -> jsonrpc::Result<Vec<Location>> {
        use tcl_dialect::model::bigip_execution_context::BigIpExecutionContext;

        let is_appliance = analysis.resolved_input.as_ref().is_some_and(|input| {
            BigIpExecutionContext::for_environment(
                &input.borrowed_context_registry().context().environment.id,
            )
            .is_some_and(BigIpExecutionContext::is_appliance_hosted)
        });
        if is_appliance
            && let Some((class, method, is_classmethod, access)) = self
                .resolve_method_target(
                    uri,
                    &doc.text,
                    tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
                    analysis,
                    pos,
                )
                .await?
        {
            return Ok(self
                .cross_file_method_definition(uri, &class, &method, access, is_classmethod)
                .await?);
        }
        Ok(Vec::new())
    }

    pub(in super::super) async fn definition_workspace_fallback(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        (source_epoch, source_generation): (u64, u64),
        on_command_head: bool,
    ) -> jsonrpc::Result<Vec<Location>> {
        // A per-object visibility mask (`oo::objdefine $o { unexport m }`, or
        // an unexported per-object member) makes `$obj m` answer `unknown
        // method` regardless of the class chain.  The
        // in-document provider answers such a call with a *definitive* empty
        // result, which is indistinguishable from "no local answer" here —
        // without this gate the cross-file method tier below would resolve
        // the class's own member right past the mask.
        if tcl_ide_names::object_dispatch::object_dispatch_mask(
            analysis,
            &doc.text,
            pos.line,
            pos.character,
        )
        .withholds_workspace_fallback()
        {
            return Ok(Vec::new());
        }
        let logical = (analysis.resolved_input.as_ref())
            .is_some_and(ResolvedAnalysisInput::has_logical_source_name_context);
        if logical
            && let Some(locations) = Box::pin(self.logical_class_member_locations_for_snapshot(
                (uri.clone(), doc.clone(), source_generation),
                analysis,
                pos,
                source_epoch,
            ))
            .await?
        {
            return Ok(locations);
        }
        let method_defs = self
            .appliance_method_definition(uri, doc, analysis, pos)
            .await?;
        if !method_defs.is_empty() {
            return Ok(method_defs);
        }
        // Cross-file namespace variable: `$::NS::var` whose declaring
        // `namespace eval NS { variable var }` is in another document.
        // Not gated on `on_command_head` — a `$var`
        // site never is one — and safe without that gate because the cell is
        // named exactly, not matched by simple name.
        let cross_var = if logical {
            self.logical_variable_locations_for_snapshot(
                (uri.clone(), doc.clone(), source_generation),
                analysis,
                pos,
                source_epoch,
                LogicalVariableLocationsPurpose::Definitions,
            )
            .await?
        } else {
            self.cross_document_variable_definition(uri, &doc.text, pos, analysis)
                .await?
        };
        if !cross_var.is_empty() {
            return Ok(cross_var);
        }
        if !analysis.allows_lexical_declaration_advice() {
            let relation = self
                .cross_document_class_relation_definition(uri, &doc.text, pos, analysis)
                .await?;
            if !relation.is_empty() {
                return Ok(relation);
            }
        }
        if !on_command_head && !Self::original_autoload_head_eligible(&doc.text, analysis, pos) {
            return Ok(Vec::new());
        }
        // Cross-document fallback: resolve a proc / class
        // defined in a sibling document via the workspace index.
        if !analysis.allows_lexical_declaration_advice() {
            return Ok(self
                .original_definition_locations_for_snapshot(
                    (uri.clone(), doc.clone(), source_generation),
                    analysis,
                    pos,
                    source_epoch,
                )
                .await?);
        }
        if analysis
            .resolved_input
            .as_ref()
            .is_some_and(tcl_model::input::ResolvedAnalysisInput::has_logical_source_name_context)
        {
            return Ok(self
                .logical_definition_locations_for_snapshot(
                    (uri.clone(), doc.clone(), source_generation),
                    analysis,
                    pos,
                    source_epoch,
                )
                .await?);
        }
        let cross = self
            .cross_document_definition(uri, &doc.text, pos, analysis)
            .await?;
        if !cross.is_empty() {
            return Ok(cross);
        }
        // Autoload tier: the command is defined nowhere in the open
        // workspace, but the package / auto-load database may know which
        // library file (`tclIndex` / `pkgIndex.tcl` on the configured
        // `libraryPaths` / `TCLLIBPATH`) defines it.  Resolve that file, analyse
        // it on demand (memoised by `analysis_for`), and jump to the proc.
        self.autoload_definition(uri, &doc.text, pos, analysis)
            .await
    }

    /// The declaration of a method called on `[CLASS new]`, or no location
    /// when the call computes the class. `None` leaves the word to the other
    /// lookups.
    async fn constructed_method_definition(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        analysis: &Arc<AnalysisResult>,
        pos: Position,
    ) -> jsonrpc::Result<Option<Vec<Location>>> {
        let profile = tcl_registry::model::ingress::profile_for_dialect(&doc.dialect);
        match self
            .constructed_receiver_at((&doc.text, profile), analysis, pos)
            .await
        {
            Some((method, ConstructedReceiver::Instance(class))) => {
                let access = tcl_ide_workspace::workspace_index::MethodAccess::External;
                let declared = self
                    .cross_file_method_definition(uri, &class, &method, access, false)
                    .await?;
                Ok((!declared.is_empty()).then_some(declared))
            }
            Some((_, ConstructedReceiver::Computed)) => Ok(Some(Vec::new())),
            Some((_, ConstructedReceiver::Unknown)) | None => Ok(None),
        }
    }

    /// Shared helper for the goto-definition family — runs the
    /// pure-CPU `tcl_ide_nav::definition::definition` provider
    /// off the LSP event loop and returns the matched ranges.
    pub(in super::super) async fn compute_definition(
        &self,
        uri: &Uri,
        pos: Position,
    ) -> jsonrpc::Result<Vec<Location>> {
        for attempt in 0..readonly_reference_reports::READONLY_CURRENCY_ATTEMPTS {
            if attempt != 0 {
                let _ = crate::rt::timeout(
                    readonly_reference_reports::source_views::SOURCE_VIEW_CONTENTION_BACKOFF,
                    self.session.live_publication.subscribe_progress(),
                )
                .await;
            }
            let plan = self.capture_workspace_source_plan().await;
            let source_epoch = self.diag_inputs_epoch();
            let source_generation = self.live_publication_uri_generation(uri);
            let factory_generation = *self.session.workspace.class_factory_generation.read().await;
            let sidecar = self.session.sidecar_revision();
            let sidecar_published = sidecar.is_published_current();
            let Some(doc) = self.read_document(uri).await? else {
                return Ok(Vec::new());
            };
            if let Some(locations) = self.ilx_definition(uri, &doc, pos).await? {
                return Ok(locations);
            }
            let analysis = self
                .analysis_for(uri, doc.text.clone(), doc.dialect.clone())
                .await?;
            if let Some(locations) = self
                .constructed_method_definition(uri, &doc, &analysis, pos)
                .await?
            {
                return Ok(locations);
            }
            let observation = self
                .autoload_observation(
                    &doc,
                    &analysis,
                    pos,
                    (source_epoch, factory_generation),
                    (sidecar, sidecar_published),
                )
                .await;
            let locations = self
                .compute_definition_for_snapshot(
                    uri,
                    pos,
                    &doc,
                    &analysis,
                    (source_epoch, source_generation),
                )
                .await?;
            if calls_hidden_method(&analysis, &doc.text, pos)
                || meets_unexported_method(&analysis, &doc.text, pos)
            {
                return Ok(Vec::new());
            }
            if !locations.is_empty() {
                return Ok(locations);
            }
            let advised = Box::pin(self.advised_definition_locations(
                uri,
                pos,
                &doc,
                &analysis,
                (source_epoch, source_generation),
            ))
            .await?;
            if !advised.is_empty() {
                return Ok(advised);
            }
            if let Some(sourced) = self.sourced_declaration(&doc, &analysis, pos).await? {
                return Ok(vec![sourced]);
            }
            let Some(observation) = observation else {
                return Ok(locations);
            };
            // A library may still have been loading: an answer read from an
            // index that moved since says nothing about the current one.
            if !self
                .autoload_query_requires_recapture(uri, &doc, pos, source_generation, &observation)
                .await?
                && self.capture_workspace_source_plan().await == plan
            {
                return Ok(locations);
            }
        }
        Ok(Vec::new())
    }

    /// The autoload query for the word at `pos`, with the state it was made in.
    async fn autoload_observation(
        &self,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        pos: Position,
        (inputs_epoch, factory_generation): (u64, u64),
        (sidecar, sidecar_published): (Arc<tcl_lsp_session::db_state::SidecarRevision>, bool),
    ) -> Option<AutoloadQueryObservation> {
        if analysis.allows_lexical_declaration_advice() {
            return None;
        }
        let request = tcl_ide_workspace::package_resolver::original_autoload_request_at(
            &doc.text,
            analysis,
            pos.line,
            pos.character,
        )?;
        let resolver = self.session.workspace.package_resolver.read().await;
        let resolver_revision = resolver.revision();
        let candidates = request.files(&resolver);
        drop(resolver);
        let index = self.session.workspace.workspace_index.read().await;
        let providers = candidates
            .iter()
            .filter_map(canonical_file_uri)
            .map(|uri| {
                (
                    uri.as_str().to_owned(),
                    index.document_revision(uri.as_str()),
                )
            })
            .collect();
        drop(index);
        Some(AutoloadQueryObservation {
            request,
            inputs_epoch,
            factory_generation,
            sidecar,
            sidecar_published,
            resolver_revision,
            providers,
        })
    }

    /// The declaration the word at `pos` names, where a native profile's
    /// proof reached none.
    async fn advised_definition_locations(
        &self,
        uri: &Uri,
        pos: Position,
        doc: &DocumentState,
        analysis: &AnalysisResult,
        revisions: (u64, u64),
    ) -> jsonrpc::Result<Vec<Location>> {
        let cursor = line_col_to_byte_offset(&doc.text, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok());
        let missing = cursor.is_some_and(|offset| analysis.command_is_proved_missing_at(offset));
        if analysis.allows_lexical_declaration_advice()
            || tcl_ide_names::variable_queries::original_variable_cursor_retained(
                &doc.text,
                analysis,
                pos.line,
                pos.character,
            )
        {
            return Ok(Vec::new());
        }
        let advice = Arc::new(if missing {
            analysis.for_workspace_name_advice()
        } else {
            analysis.for_name_advice()
        });
        let mut locations = self
            .compute_definition_for_snapshot(uri, pos, doc, &advice, revisions)
            .await?;
        if missing {
            // Nothing this file declares is live at the call.
            locations.retain(|location| location.uri != *uri);
        }
        if locations.is_empty() {
            locations = self
                .called_name_definition(uri, &doc.text, pos, analysis)
                .await?;
        }
        if locations.is_empty() && !missing {
            locations = self
                .called_method_definition(uri, doc, &advice, pos)
                .await?;
        }
        if let Some(cursor) = cursor.filter(|_| locations.is_empty() && !missing) {
            locations = self
                .written_member_definition(uri, &doc.text, &advice, cursor)
                .await?;
        }
        Ok(locations)
    }

    /// The declaration that a method call at `pos` runs, by the classes of the
    /// whole workspace: the ones find-references starts from.
    async fn called_method_definition(
        &self,
        uri: &Uri,
        doc: &DocumentState,
        advice: &AnalysisResult,
        pos: Position,
    ) -> jsonrpc::Result<Vec<Location>> {
        let Some((class, method, is_classmethod, access)) = self
            .resolve_method_target(
                uri,
                &doc.text,
                tcl_registry::model::ingress::profile_for_dialect(&doc.dialect),
                advice,
                pos,
            )
            .await?
        else {
            return Ok(Vec::new());
        };
        // `my m` reaches a method that no other caller may name.
        let masked = access == core_workspace_index::MethodAccess::External
            && tcl_ide_names::object_dispatch::object_dispatch_mask(
                advice,
                &doc.text,
                pos.line,
                pos.character,
            )
            .withholds_workspace_fallback();
        if masked {
            return Ok(Vec::new());
        }
        Ok(self
            .cross_file_method_definition(uri, &class, &method, access, is_classmethod)
            .await?)
    }

    /// The declaration in another file of the very name the call at `pos`
    /// writes. The name view stops at a `source` it cannot follow, and at a
    /// name that another file renamed. An imported name is answered only while
    /// the import is in effect. A built-in name is not answered: another file
    /// may replace it for a time only.
    async fn called_name_definition(
        &self,
        uri: &Uri,
        source: &str,
        pos: Position,
        analysis: &AnalysisResult,
    ) -> DocumentSourceResult<Vec<Location>> {
        let Some(call) = line_col_to_byte_offset(source, pos.line, pos.character)
            .and_then(|offset| u32::try_from(offset).ok())
            .filter(|offset| !analysis.command_is_retired_at(source, *offset))
            .and_then(|offset| {
                analysis
                    .command_invocations
                    .iter()
                    .find(|call| call.range.start() <= offset && offset < call.range.end())
            })
        else {
            return Ok(Vec::new());
        };
        let (rehoming_guard, mut symbols) = self
            .resolved_symbol_index_snapshot(uri, source, analysis, pos)
            .await?;
        // Not the packs of the workspace: they describe commands that it defines.
        let shipped = tcl_registry::model::ingress::static_context_for(&analysis.dialect);
        let shipped = shipped.commands();
        let builtin = |name: &str| {
            let unrooted = tcl_syntax::naming::unroot_rooted_key(name).unwrap_or(name);
            tcl_ide_edit::rename::is_builtin_command_name(unrooted, shipped.facts())
        };
        symbols.retain(|name| {
            is_displaced_procedure(name)
                || call.resolution_candidates.contains(name) && !builtin(name)
        });
        if symbols.is_empty() {
            let imported = self.imported_name(uri, analysis, call).await;
            symbols.extend(imported.filter(|name| !builtin(name)));
        }
        let targets = self.indexed_definition_targets(&symbols).await;
        drop(rehoming_guard);
        let mut locations = self.resolve_target_locations(targets).await?;
        locations.retain(|location| location.uri != *uri);
        Ok(locations)
    }

    /// The command of another file that an import in effect at `call` names. A
    /// command of this file under the same name leaves the answer to the
    /// document's own rules, which know a forced import, and so does an exact
    /// import that runs only after the call.
    async fn imported_name(
        &self,
        uri: &Uri,
        analysis: &AnalysisResult,
        call: &tcl_binding::signature_scan::types::SignatureCommandInvocation,
    ) -> Option<String> {
        let candidates = &call.resolution_candidates;
        let local = candidates.iter().any(|name| {
            analysis.all_procs.contains_key(name) || analysis.all_classes.contains_key(name)
        });
        if local {
            return None;
        }
        let at = call.range.start();
        let index = self.session.workspace.workspace_index.read().await;
        let by_pattern = index.resolve_wildcard_import(
            &call.name,
            candidates,
            core_workspace_index::CallSite {
                uri: uri.as_str(),
                at,
                enclosing_body: analysis.innermost_definition_body_span(at),
            },
        );
        // Such an import that is not in effect here came too late, or a
        // `namespace forget` took it back.
        if by_pattern.is_some() || index.pattern_imports_cover(&call.name, candidates) {
            return by_pattern;
        }
        let tail = tcl_syntax::naming::key_tail(&call.name);
        let mut own = analysis.namespace_imports.iter().filter(|import| {
            import
                .source
                .as_ref()
                .is_some_and(|source| source.tail_pattern == tail)
        });
        let too_early = own.clone().next().is_some()
            && !own.any(|import| {
                tcl_diagnostics::analyser::indirection::in_effect(
                    analysis,
                    import.range.start(),
                    at,
                )
            });
        if too_early {
            return None;
        }
        let mut linked = index.linked_declaration_names_of_call(uri.as_str(), call.range);
        (linked.len() == 1).then(|| linked.remove(0))
    }

    async fn autoload_query_requires_recapture(
        &self,
        uri: &Uri,
        document: &DocumentState,
        position: Position,
        generation: u64,
        observation: &AutoloadQueryObservation,
    ) -> DocumentSourceResult<bool> {
        if self
            .class_type_source(uri, document.clone(), generation)
            .await
            .is_none()
        {
            return Ok(false);
        }
        let Some(current) = self.read_document(uri).await? else {
            return Ok(false);
        };
        if current.text != document.text
            || current.revision != document.revision
            || current.version != document.version
            || current.dialect != document.dialect
            || current.saved_source_bytes != document.saved_source_bytes
            || self.live_publication_uri_generation(uri) != generation
        {
            return Ok(false);
        }
        let analysis = self
            .analysis_for(uri, current.text.clone(), current.dialect)
            .await?;
        let Some(request) = tcl_ide_workspace::package_resolver::original_autoload_request_at(
            &current.text,
            &analysis,
            position.line,
            position.character,
        ) else {
            return Ok(false);
        };
        let sidecar_current = self
            .session
            .fresh_analysis_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_current(&observation.sidecar);
        let index = self.session.workspace.workspace_index.read().await;
        let providers_changed = observation
            .providers
            .iter()
            .any(|(uri, revision)| index.document_revision(uri) != *revision);
        drop(index);
        let inputs_epoch = self.diag_inputs_epoch();
        let factory_generation = *self.session.workspace.class_factory_generation.read().await;
        let resolver_revision = self
            .session
            .workspace
            .package_resolver
            .read()
            .await
            .revision();
        Ok(request != observation.request
            || inputs_epoch != observation.inputs_epoch
            || factory_generation != observation.factory_generation
            || !sidecar_current
            || observation.sidecar.is_published_current() != observation.sidecar_published
            || resolver_revision != observation.resolver_revision
            || providers_changed)
    }

    async fn compute_definition_for_snapshot(
        &self,
        uri: &Uri,
        pos: Position,
        doc: &DocumentState,
        analysis: &Arc<AnalysisResult>,
        (source_epoch, source_generation): (u64, u64),
    ) -> jsonrpc::Result<Vec<Location>> {
        // The cross-document fallback should only fire when the cursor
        // sits on a command head (a call site), matching what the
        // in-document provider resolves.  Compute that here, while
        // `analysis` is still in scope (it is moved into the worker
        // below).  Without this gate, an argument word that happens to
        // collide with a sibling proc/class name produces a
        // false-positive go-to-definition jump.
        let on_command_head = position_is_command_head(&doc.text, pos, analysis, &doc.line_index);
        // A namespace-name argument is answered here, in full, and never
        // reaches the tiers below.  Two reasons: the position is
        // *definitive* (a proc or class of the same
        // spelling is not what it names), and the answer is the union of the
        // local and workspace declaring blocks — reopening a namespace
        // extends the same namespace, so a local block does not make a
        // sibling document's block any less of a definition.
        if let Some(symbol) = Self::original_namespace_symbol(&doc.text, analysis, pos) {
            if analysis.resolved_input.as_ref().is_some_and(
                tcl_model::input::ResolvedAnalysisInput::has_logical_source_name_context,
            ) {
                return Ok(Box::pin(self.logical_namespace_locations_for_snapshot(
                    (uri.clone(), doc.clone(), source_generation),
                    analysis,
                    pos,
                    source_epoch,
                    LogicalNamespaceLocationsPurpose::Definitions,
                ))
                .await?);
            }
            return Ok(self
                .original_namespace_locations(uri, &doc.text, analysis, &symbol, true, true)
                .await?);
        }
        if Self::original_namespace_cursor_retained(&doc.text, analysis, pos) {
            return Ok(Vec::new());
        }
        if let Some(cell) = Self::namespace_cell(&doc.text, analysis, pos) {
            return Ok(self
                .namespace_declaration_locations(uri, &doc.text, analysis, &cell)
                .await?);
        }
        if let std::ops::ControlFlow::Break(locations) =
            Box::pin(self.original_method_locations_for_snapshot(
                (uri.clone(), doc.clone(), source_generation),
                analysis,
                pos,
                source_epoch,
            ))
            .await?
            && !(locations.is_empty() && analysis.is_name_advice())
        {
            return Ok(locations);
        }
        let text = doc.text.clone();
        let analysis_worker = Arc::clone(analysis);
        // The whole-program export view the in-document tier needs to decide
        // whether a `namespace import -force` really deleted this file's own
        // command of the name.  Snapshotted under the
        // index lock and moved into the worker, which runs with the lock
        // released.
        let exports = self.session.workspace.export_snapshot().await;
        let uri_key = uri.as_str().to_owned();
        let in_doc = crate::rt::spawn_blocking(move || {
            tcl_ide_nav::definition::definition_with(
                &text,
                pos.line,
                pos.character,
                &analysis_worker,
                Some(tcl_ide_names::call_resolution::ProgramExports {
                    uri: &uri_key,
                    oracle: exports.as_ref(),
                }),
            )
        })
        .await
        .map_err(|err| jsonrpc::Error {
            code: jsonrpc::ErrorCode::InternalError,
            message: format!("definition worker panicked: {err}").into(),
            data: None,
        })?;
        if !in_doc.is_empty() {
            // The document's own walk answers exactly: a sibling's
            // `oo::define C { self unexport m }` needs `C` to exist, so it can
            // only run after this document's own create, and nothing here
            // loads it before this call (a load it does perform is walked).
            return Ok(in_doc
                .into_iter()
                .map(|r| Location {
                    uri: uri.clone(),
                    range: lift_lsp_range(r),
                })
                .collect());
        }
        self.definition_workspace_fallback(
            uri,
            doc,
            analysis,
            pos,
            (source_epoch, source_generation),
            on_command_head,
        )
        .await
    }

    /// Cross-document go-to-definition for a `superclass` / `mixin` word whose
    /// class another document declares, selected by the word's own lookup.
    async fn cross_document_class_relation_definition(
        &self,
        uri: &Uri,
        source: &str,
        pos: Position,
        analysis: &AnalysisResult,
    ) -> DocumentSourceResult<Vec<Location>> {
        let cursor = tcl_lexer::LineIndex::new(source).offset_at_utf16(
            pos.line,
            tcl_lexer::Utf16Col::new(pos.character),
            source,
        );
        let rehoming_guard = self.rehomed_index_guard().await?;
        let targets = {
            let index = self.session.workspace.workspace_index.read().await;
            index.class_relation_targets_at(uri.as_str(), source, analysis, cursor)
        };
        drop(rehoming_guard);
        self.resolve_target_locations(targets).await
    }

    /// Cross-document go-to-definition for a namespace variable: the
    /// declaration sites the workspace index holds for the cell at `pos`, in
    /// *other* documents.
    ///
    /// Only ever consulted after the in-document provider came back empty, so
    /// a locally-declared cell always answers locally.  The index lookup is an
    /// exact qualified-name match over the index's variable table — no scan of
    /// other documents, no re-analysis.
    pub(in super::super) async fn cross_document_variable_definition(
        &self,
        uri: &Uri,
        source: &str,
        pos: Position,
        analysis: &AnalysisResult,
    ) -> DocumentSourceResult<Vec<Location>> {
        if let std::ops::ControlFlow::Break(Some(occurrence)) =
            tcl_ide_names::variable_symbol::select(source, analysis, pos.line, pos.character)
        {
            let rehoming_guard = self.rehomed_index_guard().await?;
            let targets = {
                let index = self.session.workspace.workspace_index.read().await;
                index
                    .original_variable_occurrences(occurrence.symbol(), uri.as_str())
                    .filter(|(_, occurrence)| occurrence.is_declaration())
                    .filter_map(|(owner, occurrence)| {
                        OriginalIndexedSourceLocation::from_variable(
                            owner,
                            index.diagnostic_source_context(owner)?,
                            occurrence,
                        )
                    })
                    .collect()
            };
            drop(rehoming_guard);
            return self.resolve_original_indexed_locations(targets).await;
        }
        let Some(cell) = Self::qualified_variable_cell(
            source,
            tcl_registry::model::ingress::profile_for_dialect(&analysis.dialect),
            analysis,
            pos,
        ) else {
            return Ok(Vec::new());
        };
        // The index answers under source-site namespaces too, so
        // reconcile before asking, exactly as the proc/class tier does.
        let rehoming_guard = self.rehomed_index_guard().await?;
        let targets: Vec<(String, tcl_lexer::Span)> = {
            let index = self.session.workspace.workspace_index.read().await;
            index
                .variable_definitions_qualified(&cell, uri.as_str())
                .into_iter()
                .map(|v| (v.uri.clone(), v.name_span))
                .collect()
        };
        drop(rehoming_guard);
        self.resolve_target_locations(targets).await
    }

    /// Autoload-tier go-to-definition: resolve a command head that the
    /// workspace index cannot place to the library file the auto-load / package
    /// database says defines it, then jump to that proc's declaration.
    ///
    /// The library file need not be open — [`Self::ensure_autoload_indexed`]
    /// reads it from disk, analyses it, and merges it into the workspace index,
    /// so the jump (and every later references / rename / definition query)
    /// answers from the shared index.  Only fires on a genuine miss, so it
    /// never overrides an in-workspace definition.
    pub(in super::super) async fn autoload_definition(
        &self,
        uri: &Uri,
        source: &str,
        pos: Position,
        analysis: &AnalysisResult,
    ) -> jsonrpc::Result<Vec<Location>> {
        if !analysis.allows_retained_logical_declaration_advice() {
            if tcl_ide_workspace::package_resolver::original_autoload_request_at(
                source,
                analysis,
                pos.line,
                pos.character,
            )
            .is_none()
            {
                return Ok(Vec::new());
            }
            return self
                .cross_document_definition(uri, source, pos, analysis)
                .await;
        }
        let epoch = self.diag_inputs_epoch();
        let generation = self.live_publication_uri_generation(uri);
        let Some(document) = self.read_document(uri).await? else {
            return Ok(Vec::new());
        };
        if document.text.as_ref() != source {
            return Ok(Vec::new());
        }
        self.logical_definition_locations_for_snapshot(
            (uri.clone(), document, generation),
            analysis,
            pos,
            epoch,
        )
        .await
        .map_err(Into::into)
    }

    /// Resolve the symbol at `pos` against the workspace index
    /// when the current document has no local definition.  Only
    /// fires on bare command words (not `$var` references), and
    /// returns `Location`s pointing into the *defining*
    /// documents.
    pub(in super::super) async fn cross_document_definition(
        &self,
        uri: &Uri,
        source: &str,
        pos: Position,
        analysis: &AnalysisResult,
    ) -> jsonrpc::Result<Vec<Location>> {
        if !analysis.allows_lexical_declaration_advice() {
            let Some(identity) = self
                .original_declaration_identity_at(uri, source, analysis, pos)
                .await?
            else {
                return Ok(Vec::new());
            };
            let Ok(owner) = identity.uri().parse::<Uri>() else {
                return Ok(Vec::new());
            };
            let Some(document) = self.read_document(&owner).await? else {
                return Ok(Vec::new());
            };
            let current = self
                .analysis_for(&owner, document.text.clone(), document.dialect)
                .await?;
            if !identity.is_current(owner.as_str(), &document.text, &current) {
                return Ok(Vec::new());
            }
            return Ok(vec![Location {
                uri: owner,
                range: lift_lsp_range(tcl_ide_model::positions::span_to_range(
                    &document.text,
                    &tcl_lexer::LineIndex::new(&document.text),
                    identity.span(),
                )),
            }]);
        }
        // Reconcile the index with the source graph first: sourced
        // documents answer under their source-site namespaces.
        let (rehoming_guard, symbols) = self
            .resolved_symbol_index_snapshot(uri, source, analysis, pos)
            .await?;
        // Resolve the call at the cursor to its qualified identity set
        // through the workspace oracle, then jump to *those* symbols'
        // definitions — never every same-simple-name proc/class across the
        // project, which a bare name lookup would surface as spurious extra
        // jump targets.  (A multi-seeded declaration cursor yields several
        // identities sharing one physical definition — the target set
        // dedupes to the physical site.)
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        let targets = self.indexed_definition_targets(&symbols).await;
        drop(rehoming_guard);
        Ok(self.resolve_target_locations(targets).await?)
    }

    /// Where the workspace declares each of `symbols`.
    async fn indexed_definition_targets(
        &self,
        symbols: &[String],
    ) -> Vec<(String, tcl_lexer::Span)> {
        let index = self.session.workspace.workspace_index.read().await;
        let mut targets: Vec<(String, tcl_lexer::Span)> = Vec::new();
        for qualified in symbols {
            let classes = index.class_definitions_qualified(qualified, "");
            // Prefer real `oo::class create` sites over cross-file
            // `oo::define` extension stubs; fall back to every site only
            // when no true creation site is indexed (the class is defined
            // solely by `oo::define`, e.g. on a built-in).
            let creation_sites: Vec<_> = classes.iter().filter(|c| !c.via_define).collect();
            let class_targets: Vec<(String, tcl_lexer::Span)> = if creation_sites.is_empty() {
                classes
                    .iter()
                    .map(|c| (c.uri.clone(), c.name_span))
                    .collect()
            } else {
                creation_sites
                    .iter()
                    .map(|c| (c.uri.clone(), c.name_span))
                    .collect()
            };
            targets.extend(
                index
                    .proc_definitions_in_effect(qualified, "")
                    .into_iter()
                    .chain(class_targets),
            );
        }
        targets.sort_by_key(|(u, s)| (u.clone(), s.start(), s.end()));
        targets.dedup();
        targets
    }

    /// The genuine original declaration producer retains the requesting
    /// document through all remote analysis before lifting its target span.
    /// Missing or stale ownership is terminal for this Native source route.
    pub(in super::super) async fn original_definition_locations_for_snapshot(
        &self,
        caller: (Uri, DocumentState, u64),
        analysis: &AnalysisResult,
        position: Position,
        epoch: u64,
    ) -> DocumentSourceResult<Vec<Location>> {
        if analysis.allows_lexical_declaration_advice() {
            return Ok(Vec::new());
        }
        let Some(identity) = self
            .original_declaration_identity_at(&caller.0, &caller.1.text, analysis, position)
            .await?
        else {
            return Box::pin(self.required_package_definition(caller, analysis, position, epoch))
                .await;
        };
        let Ok(owner) = identity.uri().parse::<Uri>() else {
            return Ok(Vec::new());
        };
        let generation = self.live_publication_uri_generation(&owner);
        let Some(document) = self.read_document(&owner).await? else {
            return Ok(Vec::new());
        };
        let current = self
            .analysis_for(&owner, document.text.clone(), document.dialect.clone())
            .await?;
        if !identity.is_current(owner.as_str(), &document.text, &current) {
            return Ok(Vec::new());
        }
        let Some(context) =
            core_workspace_index::WorkspaceDiagnosticSourceContext::for_analysis(&current)
        else {
            return Ok(Vec::new());
        };
        let Some(location) = OriginalIndexedSourceLocation::from_declaration(&context, &identity)
        else {
            return Ok(Vec::new());
        };
        self.resolve_current_original_class_type_location(
            caller,
            (owner, document, current, generation),
            location,
            epoch,
        )
        .await
    }

    /// A selected package can supply a uniquely matching source declaration
    /// even when its loader has no modeled runtime effect. Restrict the
    /// candidate inventory to this caller's version-selected package files.
    async fn required_package_definition(
        &self,
        caller: (Uri, DocumentState, u64),
        analysis: &AnalysisResult,
        position: Position,
        epoch: u64,
    ) -> DocumentSourceResult<Vec<Location>> {
        let Some(request) = tcl_ide_workspace::package_resolver::original_autoload_request_at(
            &caller.1.text,
            analysis,
            position.line,
            position.character,
        ) else {
            return Ok(Vec::new());
        };
        let Some(lookup) = request.unresolved_source_lookup() else {
            return Ok(Vec::new());
        };
        let (providers, resolver_revision) = self
            .required_library_files(&caller.0, &caller.1.text, analysis, request.head_offset())
            .await;
        let providers = providers
            .iter()
            .filter_map(canonical_file_uri)
            .map(|uri| uri.as_str().to_owned())
            .collect::<HashSet<_>>();
        if providers.is_empty() {
            return Ok(Vec::new());
        }
        let (owner, span, revision, input) = {
            let index = self.session.workspace.workspace_index.read().await;
            let Some((owner, span)) = package_declaration_site(&index, lookup, &providers) else {
                return Ok(Vec::new());
            };
            let Ok(uri) = owner.parse::<Uri>() else {
                return Ok(Vec::new());
            };
            (
                uri,
                span,
                index.document_revision(owner),
                index.source_analysis_input(owner).cloned(),
            )
        };
        let generation = self.live_publication_uri_generation(&owner);
        let Some(document) = self.read_document(&owner).await? else {
            return Ok(Vec::new());
        };
        let current = self
            .analysis_for(&owner, document.text.clone(), document.dialect.clone())
            .await?;
        if current.resolved_input != input {
            return Ok(Vec::new());
        }
        let Some(context) =
            core_workspace_index::WorkspaceDiagnosticSourceContext::for_analysis(&current)
        else {
            return Ok(Vec::new());
        };
        let identity =
            original_declaration::original_declarations(owner.as_str(), &document.text, &current)
                .and_then(|declarations| {
                    let mut matches = declarations.into_iter().filter(|declaration| {
                        declaration.span() == span
                            && matches!(
                                declaration.role(),
                                OriginalDeclarationRole::Procedure | OriginalDeclarationRole::Class
                            )
                    });
                    let first = matches.next()?;
                    matches.next().is_none().then_some(first)
                });
        let Some(location) = identity.as_ref().and_then(|identity| {
            OriginalIndexedSourceLocation::from_declaration(&context, identity)
        }) else {
            return Ok(Vec::new());
        };
        let targets = vec![ReadonlyDeclarationTarget {
            uri: owner,
            document,
            analysis: current,
            generation,
            location: ReadonlyDeclarationLocation::Original(Box::new(location)),
        }];
        self.with_current_declaration_sources(caller, targets, epoch, |uri, document, _, span| {
            let resolver = self.session.workspace.package_resolver.try_read().ok()?;
            let index = self.session.workspace.workspace_index.try_read().ok()?;
            if resolver.revision() != resolver_revision
                || index.document_revision(uri.as_str()) != revision
                || index.diagnostic_source_context(uri.as_str()) != Some(&context)
            {
                return None;
            }
            Some(Location {
                uri: uri.clone(),
                range: lift_lsp_range(tcl_ide_model::positions::span_to_range(
                    &document.text,
                    &document.line_index,
                    span,
                )),
            })
        })
        .await
    }
}

fn package_declaration_site<'a>(
    index: &'a core_workspace_index::WorkspaceIndex,
    lookup: &tcl_binding::command_binding::OriginalCommandLookup,
    providers: &HashSet<String>,
) -> Option<(&'a str, tcl_lexer::Span)> {
    let procedures =
        index
            .original_procedure_source_candidates()
            .map(|(owner, declaration, slot, policy)| {
                (slot, policy, (owner, declaration.name_input().span()))
            });
    let classes =
        index
            .original_class_source_candidates()
            .map(|(owner, declaration, slot, policy)| {
                (slot, policy, (owner, declaration.name_input().span()))
            });
    let selected = lookup.matching_slot_publications(
        procedures
            .chain(classes)
            .filter(|(_, _, (owner, _))| providers.contains(*owner)),
    )?;
    let [one] = selected.as_slice() else {
        return None;
    };
    Some(*one)
}
