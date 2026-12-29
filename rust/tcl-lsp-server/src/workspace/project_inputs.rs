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

//! Workspace-derived inputs of every project file: call-site evidence, declared commands, source modules and subclass methods.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tcl_lsp_session::db_state::sync_evaluator_epoch;
use tcl_lsp_session::tracked_locks::cancellable_catch;
use tcl_lsp_session::workspace_evidence::{
    CrossFileEvidenceChanges, CrossFileEvidenceSnapshot, apply_cross_file_evidence_if_current,
    compute_pending_cross_file_evidence, refresh_can_change_result, replace_workspace_class_defs,
    replace_workspace_declared_commands, replace_workspace_source_modules,
    replace_workspace_subclass_methods,
};
use tokio::sync::Mutex;
use tower_lsp_server::ls_types::Uri;

use super::class_factories::{reindex_unopened_factory_consumers, sync_workspace_class_factories};
use super::{ClassFactorySync, EvidenceHandles, RoundReschedule};
use crate::diagnostics::{DiagInputs, DiagSlot, reschedule_peers};

/// Refresh the project's cross-file call-site evidence after a worker pass
/// published, then reschedule whatever the refresh invalidated.
pub(in super::super) async fn refresh_cross_file_evidence(
    handles: &EvidenceHandles,
    slots: &Arc<Mutex<HashMap<Uri, DiagSlot>>>,
    uri: &Uri,
) {
    // Call-site evidence first, class factories second — deliberately, and
    // *not* in dependency order.  `file_call_site_evidence` does read the
    // factory oracle transitively (`project_proc_names` / `file_decls` come off
    // `item_tree`, which reads `SourceFile::workspace_class_factories`), so
    // running the factory sync first looks like the tidier order.  Measured, it
    // is much worse: the factory publish invalidates every file's `item_tree`,
    // so the call-site pass that follows it is a *cold* one — the seconds-long
    // whole-project lower-and-CFG path this function is explicitly kept off the
    // edit handler for — and that lands in front of `reschedule_peers`, which
    // is what actually republishes the files the factory publish invalidated.
    // On a large workspace that delays convergence enough to lose a two-level
    // cross-file chain that would otherwise resolve inside the client's window.
    // Run in this order, the call-site pass reads memoised state and the
    // reschedule follows the factory publish immediately; the call-site tables
    // computed under the pre-sync oracle are corrected by the peers' own next
    // refresh, which the reschedule has already scheduled.
    //
    // First, the evaluator epoch: a hook quarantined during the pass
    // moved it on the worker that ran the pass, and this is where the server
    // first sees that. Taken before the evidence snapshot, whose revision the
    // write below must still match, so the next analysis keys its lattices by
    // the evaluators as they now stand. Nothing is rescheduled for it: a
    // quarantine is no verdict on the answers already published, and a
    // pass on another worker would only run the crashing body again.
    sync_evaluator_epoch(&handles.db).await;
    let evidence_changes = sync_cross_file_evidence(handles).await;
    let evidence_requires_self_refresh = evidence_changes.requires_self_refresh.contains(uri);
    let mut changed = evidence_changes.changed;
    let wake = RoundReschedule {
        slots,
        self_uri: uri,
    };
    let ClassFactorySync {
        moved: factory_moved,
        affected_names,
    } = sync_workspace_class_factories(handles, Some(wake)).await;
    let oracle_moved = !factory_moved.is_empty();
    let factory_requires_self_refresh = factory_moved.contains(uri);
    for uri in factory_moved {
        if !changed.contains(&uri) {
            changed.push(uri);
        }
    }
    // An edit that adds or removes a metaclass changes what *unopened*
    // documents manufacture too, and `reschedule_peers` below can only reach
    // documents that have a diagnostics slot — i.e. open ones.
    // Only when the oracle actually moved: an unchanged oracle re-indexes
    // nothing, so the ordinary editing loop pays nothing for this.
    if oracle_moved {
        reindex_unopened_factory_consumers(handles, &affected_names).await;
    }
    // Re-analyse *this* document only when the refresh can change its result:
    // a non-empty table retracts a fold, while losing a previously-covered
    // `source` boundary must withdraw a fold the just-finished run could have
    // made from stale evidence. Going from no view to an empty view can only
    // add a hint, so leaving that until the next edit avoids a byte-identical
    // duplicate publish in the common case. Any class-factory move can alter
    // the document that drove the round, including removal of the last one.
    if changed.contains(uri)
        && (evidence_requires_self_refresh
            || factory_requires_self_refresh
            || refresh_can_change_result(&handles.db, &handles.db_files, uri).await)
        && let Some(slot) = slots.lock().await.get_mut(uri)
    {
        slot.mark_dirty();
    }
    // The subclass-provided-method view rides the same
    // refresh: computed off the workspace index the publish just updated,
    // single-round (nothing it writes feeds its own computation).  A moved
    // view marks this document's own slot dirty directly — the
    // `refresh_can_change_result` gate above is a call-site-evidence
    // criterion and says nothing about W308 abstentions.
    let mut subclass_moved = sync_workspace_subclass_methods(handles).await;
    for moved in sync_workspace_declared_commands(handles).await {
        if !subclass_moved.contains(&moved) {
            subclass_moved.push(moved);
        }
    }
    for moved in sync_workspace_source_modules(handles).await {
        if !subclass_moved.contains(&moved) {
            subclass_moved.push(moved);
        }
    }
    for moved in sync_workspace_class_defs(handles).await {
        if !subclass_moved.contains(&moved) {
            subclass_moved.push(moved);
        }
    }
    if subclass_moved.iter().any(|u| u == uri)
        && let Some(slot) = slots.lock().await.get_mut(uri)
    {
        slot.mark_dirty();
    }
    for moved in subclass_moved {
        if !changed.contains(&moved) {
            changed.push(moved);
        }
    }
    // Republish every peer the refresh invalidated. Only documents
    // that already have resolved inputs are eligible: a file nobody
    // has analysed has no published diagnostics to go stale, and its
    // inputs cannot be resolved from here anyway. This converges — the
    // peer's own run re-syncs, finds nothing changed
    // (compare-then-set), and reschedules nobody.
    reschedule_peers(slots, uri, changed).await;
}

impl EvidenceHandles {
    pub(in super::super) fn from_inputs(inputs: &DiagInputs) -> Self {
        Self {
            db_config: Arc::clone(&inputs.db_config),
            folder_db_configs: Arc::clone(&inputs.folder_db_configs),
            db: Arc::clone(&inputs.db),
            db_files: Arc::clone(&inputs.db_files),
            db_project_members: Arc::clone(&inputs.db_project_members),
            db_project: Arc::clone(&inputs.db_project),
            workspace_index: Arc::clone(&inputs.workspace_index),
            documents: Arc::clone(&inputs.documents),
            rehoming_gate: Arc::clone(&inputs.rehoming_gate),
            live_publication_gate: Arc::clone(&inputs.live_publication_gate),
            class_factory_generation: Arc::clone(&inputs.class_factory_generation),
        }
    }
}

pub(in super::super) async fn capture_cross_file_evidence_snapshot(
    handles: &EvidenceHandles,
) -> Option<CrossFileEvidenceSnapshot> {
    tcl_lsp_session::workspace_evidence::capture_cross_file_evidence_snapshot(
        &handles.db,
        &handles.db_files,
        &handles.db_project_members,
        &handles.db_project,
    )
    .await
}

/// Refresh every project file's [`tcl_db::SourceFile::external_call_sites`]
/// — the call sites in *other* files that reach the procedures it declares —
/// and report the URIs whose evidence actually moved.
///
/// **Runs on the debounced diagnostics worker, never on the edit handler.**
/// The cold path lowers and builds a CFG for every project file
/// (`file_call_site_evidence`), seconds of work for a large workspace;
/// doing that inside `did_change` while the `documents` and `db` locks are
/// held would block the LSP message loop on every keystroke. On the worker it
/// is already off the message loop, already debounced, and already the place
/// that pays for analysis.
///
/// **Compare-then-set**, so an edit that moves no call-site literal writes no
/// input and invalidates nothing. The returned URIs are the files whose
/// published diagnostics are now stale — editing `main.tcl` can change what
/// `lib.tcl` folds, and `did_change` only ever schedules the edited document,
/// so the caller must reschedule them or `lib.tcl` keeps showing a diagnostic
/// the project no longer supports.
///
/// Salsa cancellation is caught and reported as "nothing changed": the edit
/// that cancelled this pass drives its own refresh.
///
/// **The project-wide read runs on a cloned salsa snapshot inside
/// `spawn_blocking`**, so the `db` mutex — which every feature read path and
/// every `db_set_source` contends on — is held only long enough to clone the
/// handle, and again for the short write section at the end. Held across the
/// read, one worker pass over a large workspace would stall hover, completion
/// and the next keystroke's `set_text` for the whole scan. The snapshot shares
/// salsa's memo storage with the live database, so
/// the writes below still see everything the read computed.
///
/// **Not gated on `crossFileResolution`**, despite feeding a cross-file fact.
/// This work remains on regardless of the toggle. The diagnostics paths use
/// that toggle for their broad W123 tier and callback-arity validation; exact
/// direct-call resolution is always workspace-index based. What this writes is
/// consumed by
/// `document_compilation_unit`'s interprocedural seed, which is *soundness*,
/// not an opt-in refinement: without the project's call sites a library file
/// folds on its own callers' literals and reports an I230 the workspace
/// contradicts. Skipping the pass when the toggle is off
/// reinstates exactly that unsound fold —
/// `caller_in_a_sourcing_file_with_a_differing_literal_clears_i230` in the e2e
/// suite runs with `crossFileResolution` at its default (off) and fails
/// immediately if this is gated on it.
pub(in super::super) async fn sync_cross_file_evidence(
    handles: &EvidenceHandles,
) -> CrossFileEvidenceChanges {
    // A removal changes membership and the Salsa project under the rehoming
    // transaction; a live orphan edit does so under live publication. Exclude
    // both until one matching Salsa snapshot has captured them. Coverage then
    // comes from that snapshot's own source sites, not the independently-
    // published workspace index. Both gates leave before the project-wide read.
    let captured = {
        let _rehoming = handles.rehoming_gate.lock().await;
        let _live_publication = handles.live_publication_gate.lock().await;
        let Some(captured) = capture_cross_file_evidence_snapshot(handles).await else {
            return CrossFileEvidenceChanges::default();
        };
        captured
    };
    let revision = captured.revision;
    let pending =
        crate::rt::spawn_blocking(move || compute_pending_cross_file_evidence(captured)).await;
    let Ok(Some(pending)) = pending else {
        return CrossFileEvidenceChanges::default();
    };
    // Short write section. Any intervening Salsa write invalidates the whole
    // result: applying one file at a time after a source retirement or newer
    // sync could otherwise restore stale evidence. With the captured revision
    // still current, re-run each comparison so a byte-identical value writes
    // no input and invalidates nothing.
    apply_cross_file_evidence_if_current(&handles.db, revision, pending).await
}

/// Refresh every file's
/// [`tcl_db::SourceFile::workspace_subclass_methods`] — the
/// subclass-provided-method view behind the cross-file half of the
/// template-method W308 abstention — and report the URIs whose
/// stored view actually moved.
///
/// One round always suffices, unlike the factory fixpoint: the view is
/// computed from the **workspace index**, which is maintained from published
/// analyses independently of this input, so publishing it cannot change what
/// the next computation would say.  (It deliberately does *not* read the
/// salsa analyses of other files — a per-file analysis reading a
/// project-wide fold of per-file analyses is the cycle the input channel
/// exists to break.)
///
/// **Each file stores only its own slice** — the entries for classes *it*
/// defines (creation site or `oo::define` stub), which are the only
/// receivers its `my`-dispatch W308 sites can name
/// (`enclosing_class_at_offset` resolves within the document).  Storing the
/// whole project map on every file would turn every index movement into a
/// whole-project invalidation: during a scan or heavy document churn the map
/// moves with nearly every publish, so N documents cost ~N² re-analyses.
/// Sliced, an edit invalidates exactly the files whose own classes gained or
/// lost subclass-provided methods.
///
/// The project fold itself is one bounded pass
/// ([`core_workspace_index::WorkspaceIndex::subclass_provided_methods`] —
/// edge maps built once, not per class), so running it per publish costs the
/// same order as the sibling evidence syncs.  An empty slice is stored as
/// `None`, so a workspace with no class hierarchies never leaves the
/// input's default.
///
/// Lock discipline: the index read completes and drops before the `db` lock
/// is taken (the global order puts `db` before `workspace_index`; holding
/// neither across the other sidesteps the ordering entirely).
/// Give every document the procedures the *other* documents define that a
/// call may trust ([`tcl_db::world_preserving_procedure_declarations`])
/// as declarations, so a cross-file call keeps the rest of the document proved.
/// A document's own procedures are excluded: its definitions resolve them.
///
/// Compare-then-set, like the evidence syncs: an unmoved slice invalidates
/// nothing. Trusting a declaration only removes widening, so verdicts grow
/// monotonically and repeated publishes converge.
pub(super) async fn sync_workspace_declared_commands(handles: &EvidenceHandles) -> Vec<Uri> {
    let mut changed = Vec::new();
    // A procedure calling another document's procedure is declared once that
    // one is: each round publishes what the previous one proved.
    for _ in 0..DECLARED_COMMAND_ROUNDS {
        prefetch_procedure_declarations(handles).await;
        let moved = {
            let mut db = handles.db.lock().await;
            let db_files = handles.db_files.lock().await;
            replace_workspace_declared_commands(&mut db, &db_files)
        };
        if moved.is_empty() {
            break;
        }
        for uri in moved {
            if !changed.contains(&uri) {
                changed.push(uri);
            }
        }
    }
    changed
}

/// Bounds the declared-commands fixpoint: each round walks every document whose
/// view moved, and a call chain deeper than this across documents stays
/// unproved until a later sync.
const DECLARED_COMMAND_ROUNDS: usize = 4;

/// Memoise every file's [`tcl_db::world_preserving_procedure_declarations`]
/// across the blocking pool before the merge reads them under the database
/// lock: each is a structure walk of the whole file.
async fn prefetch_procedure_declarations(handles: &EvidenceHandles) {
    prefetch_per_file(handles, "prefetch_procedure_declarations", |db, file| {
        tcl_db::world_preserving_procedure_declarations(db, file);
    })
    .await;
}

/// Run `read` for every workspace file across the blocking pool, so a serial
/// project-wide fold that follows finds each file's memo already computed.
/// A cancelled read is left for the fold to compute.
pub(super) async fn prefetch_per_file(
    handles: &EvidenceHandles,
    site: &'static str,
    read: impl Fn(&tcl_db::TclDatabase, tcl_db::SourceFile) + Send + Sync + 'static,
) {
    let captured = {
        let db = handles.db.lock().await;
        let files = handles
            .db_files
            .lock()
            .await
            .values()
            .copied()
            .collect::<Vec<_>>();
        (0..crate::rt::available_parallelism().min(files.len()))
            .map(|_| handles.db.snapshot_from(&db, site))
            .collect::<Option<Vec<_>>>()
            .map(|snapshots| (snapshots, Arc::new(files)))
    };
    let Some((snapshots, files)) = captured else {
        return;
    };
    let next = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let read = Arc::new(read);
    let workers = snapshots
        .into_iter()
        .map(|snapshot| {
            let (files, next, read) = (Arc::clone(&files), Arc::clone(&next), Arc::clone(&read));
            crate::rt::spawn_blocking(move || {
                let _ = cancellable_catch(&snapshot, || {
                    while let Some(&file) =
                        files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                    {
                        read(&snapshot, file);
                    }
                });
            })
        })
        .collect::<Vec<_>>();
    for worker in workers {
        let _ = worker.await;
    }
}

/// Offer every document the sibling files that define classes, as an implicit
/// auto-load index: a call to one of those classes while it is absent sources
/// the whole sibling file, as `auto_load` does from a `tclIndex` entry. A
/// document never offers itself.
///
/// Compare-then-set, like the other evidence syncs.
pub(super) async fn sync_workspace_source_modules(handles: &EvidenceHandles) -> Vec<Uri> {
    let classes_by_uri = {
        let index = handles.workspace_index.read().await;
        let mut classes_by_uri: HashMap<String, Vec<String>> = HashMap::new();
        // A file that only extends a class does not provide it.
        for class in index.live_classes().filter(|class| !class.via_define) {
            classes_by_uri.entry(class.uri.clone()).or_default().push(
                tcl_registry::rooted_command_descriptor_label(&class.qualified_name),
            );
        }
        // A procedure hides a class of the same simple name from the calls in
        // its namespace, so its file is offered for that name too.
        let class_names: HashSet<String> = index
            .live_classes()
            .map(|class| tcl_syntax::naming::key_tail(&class.qualified_name).to_owned())
            .collect();
        for procedure in index.live_procs().filter(|procedure| {
            class_names.contains(tcl_syntax::naming::key_tail(&procedure.qualified_name))
        }) {
            classes_by_uri
                .entry(procedure.uri.clone())
                .or_default()
                .push(tcl_registry::rooted_command_descriptor_label(
                    &procedure.qualified_name,
                ));
        }
        classes_by_uri
    };
    let mut db = handles.db.lock().await;
    let db_files = handles.db_files.lock().await;
    replace_workspace_source_modules(&mut db, &db_files, &classes_by_uri)
}

/// Give every document the class records of other documents that it can meet
/// (#2613). One round suffices: the records come from the workspace index, and
/// the checks that read them change no declaration.
pub(super) async fn sync_workspace_class_defs(handles: &EvidenceHandles) -> Vec<Uri> {
    // The open documents first, then the index, so no lock is held while
    // waiting for the other.
    let uris: Vec<Uri> = handles.db_files.lock().await.keys().cloned().collect();
    let wanted: HashMap<Uri, _> = {
        let index = handles.workspace_index.read().await;
        let lookup = index.foreign_class_lookup();
        uris.into_iter()
            .filter_map(|uri| {
                let defs = lookup.defs_for(uri.as_str())?;
                Some((uri, Arc::new(defs)))
            })
            .collect()
    };
    let mut db = handles.db.lock().await;
    let db_files = handles.db_files.lock().await;
    replace_workspace_class_defs(&mut db, &db_files, &wanted)
}

pub(super) async fn sync_workspace_subclass_methods(handles: &EvidenceHandles) -> Vec<Uri> {
    // The project fold and each document's class list, under one index read.
    let (full, classes_by_uri) = {
        let index = handles.workspace_index.read().await;
        let full = index.subclass_provided_methods();
        let mut classes_by_uri: HashMap<String, Vec<String>> = HashMap::new();
        for c in index.live_classes() {
            classes_by_uri
                .entry(c.uri.clone())
                .or_default()
                .push(c.qualified_name.clone());
        }
        (full, classes_by_uri)
    };
    let mut db = handles.db.lock().await;
    let db_files = handles.db_files.lock().await;
    replace_workspace_subclass_methods(&mut db, &db_files, &classes_by_uri, &full)
}
