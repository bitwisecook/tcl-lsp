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

//! The calls that can enter the procedures of a few files.
//!
//! The diagnostics read the calls in every file of the project, which takes
//! long after the start of the server and beside a very large file. A rename
//! waits only for the files that can call something in the files it reads.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::naming::key_tail;
use tcl_compiler::unit_scope::CallSiteEvidence;
use tcl_lsp_db::{AnalyserConfig, Project, SourceFile, TclDatabase};
use tower_lsp_server::ls_types::Uri;

use crate::program_objects::MOST_READERS;
use crate::{
    CrossFileEvidenceSnapshot, CrossFileEvidenceUpdate, DbSnapshot, EvidenceHandles,
    RescheduleOnDrop, Unfinished, apply_cross_file_evidence_if_current, call_site_evidence_matches,
    files_with_covered_load_targets,
};

/// Brings the calls into the files `near` up to date, and returns those whose
/// analysis that can change. The result is the one that the diagnostics get
/// from all files. `moved` gets those files too, also when the caller goes away.
pub(crate) async fn sync_calls_into(
    handles: &EvidenceHandles,
    near: &Arc<HashMap<Uri, AnalyserConfig>>,
    moved: &Arc<RescheduleOnDrop>,
) -> Result<Vec<Uri>, Unfinished> {
    let Some(CrossFileEvidenceSnapshot {
        snapshot,
        files,
        members,
        project,
        revision,
    }) = crate::settled_evidence_snapshot(handles).await?
    else {
        return Ok(Vec::new());
    };
    let near = Arc::clone(near);
    let pending = crate::rt::spawn_blocking(move || {
        salsa::Cancelled::catch(std::panic::AssertUnwindSafe(|| {
            let covered = files_with_covered_load_targets(&snapshot, &files, &members);
            let wanted: Vec<(Uri, SourceFile, AnalyserConfig)> = (files.into_iter())
                .filter(|(uri, _)| members.contains(uri))
                .filter_map(|(uri, file)| near.get(&uri).map(|&config| (uri, file, config)))
                .collect();
            let defining = wanted.iter().map(|(_, file, _)| *file).collect();
            let calls = calls_into(&snapshot, project, defining).ok_or(Unfinished::Stopped)?;
            let db: &TclDatabase = &snapshot;
            let changed = wanted.into_iter().filter_map(|(uri, file, config)| {
                let have = file.external_call_sites(db).as_ref();
                let want = covered.contains(&uri).then(|| {
                    let declared = tcl_lsp_db::file_decls(db, file);
                    Arc::new(calls.slice_for(declared.procs.iter().map(String::as_str)))
                });
                if call_site_evidence_matches(have, want.as_ref()) {
                    return None;
                }
                // To write waits for every reader, so it must be worth it.
                let unit = tcl_lsp_db::document_compilation_unit_for(db, file, config);
                let matters = unit.is_none_or(|unit| {
                    can_give_a_value(&unit, have.map(|it| &**it), want.as_deref())
                });
                matters.then(|| CrossFileEvidenceUpdate {
                    source_bindings: file.source_binding_snapshot(db).clone(),
                    uri,
                    file,
                    call_sites: want,
                    requires_self_refresh: false,
                })
            });
            Ok(changed.collect::<Vec<_>>())
        }))
    })
    .await;
    let Ok(Ok(pending)) = pending else {
        return Err(Unfinished::Overtaken);
    };
    let pending = pending?;
    if pending.is_empty() {
        return Ok(Vec::new());
    }
    apply_cross_file_evidence_if_current(handles, revision, pending, Some(Arc::clone(moved)))
        .await
        .map(|changes| changes.changed)
        .ok_or(Unfinished::Overtaken)
}

/// Whether a procedure can have other values in its parameters with the calls
/// `want` than with `have`.
fn can_give_a_value(
    unit: &CompilationUnit,
    have: Option<&CallSiteEvidence>,
    want: Option<&CallSiteEvidence>,
) -> bool {
    if want.is_none() {
        return have.is_some();
    }
    let differ = |name: &str| have.and_then(|it| it.get(name)) != want.and_then(|it| it.get(name));
    let mut procedures = unit.ir_module.procedures.iter();
    have.is_none() && unit.host_view_would_seed()
        || procedures.any(|(name, it)| !it.params.is_empty() && differ(name))
}

/// The calls that can enter a procedure of `defining`, and the procedures that
/// those calls are in. `None` when an edit waits.
fn calls_into(
    snapshot: &DbSnapshot,
    project: Project,
    defining: Vec<SourceFile>,
) -> Option<CallSiteEvidence> {
    let files = project.files(&**snapshot);
    // The calls of one file need the names and links of all.
    read_together(snapshot, files, |db, file| {
        tcl_lsp_db::file_decls(db, file);
        tcl_lsp_db::file_link_targets(db, file);
    })?;
    let mut found = CallSiteEvidence::default();
    let mut left: Vec<SourceFile> = files.clone();
    let mut added = defining;
    while !added.is_empty() {
        let names = Names::of_files(snapshot, project, &added);
        let can_call = read_together(snapshot, &left, |db, file| {
            names.reached.contains(&reach_of(db, project, file)) || names.are_in(file.text(db))
        })?;
        let mut can_call = can_call.into_iter();
        let (callers, others): (Vec<_>, Vec<_>) =
            (left.into_iter()).partition(|_| can_call.next() == Some(true));
        let calls = read_together(snapshot, &callers, |db, file| {
            tcl_lsp_db::file_call_site_evidence(db, file, project)
        })?;
        for calls in calls {
            found.merge_from(&calls);
        }
        (left, added) = (others, callers);
    }
    Some(found)
}

/// Which files a call through a computed name can reach from `file`, as the
/// address of their shared list of names.
fn reach_of(db: &TclDatabase, project: Project, file: SourceFile) -> usize {
    Arc::as_ptr(&tcl_lsp_db::file_dispatch_reach(db, file, project)).addr()
}

/// The procedures of some files, as a call writes them.
struct Names {
    tails: HashSet<String>,
    /// Names that are more than one piece for [`pieces`].
    odd: HashSet<String>,
    /// See [`reach_of`].
    reached: HashSet<usize>,
}

fn pieces(text: &str) -> impl Iterator<Item = &str> {
    let ends = |c: char| c.is_ascii_whitespace() || "{}[]()\";$:\\".contains(c);
    text.split(ends).filter(|piece| !piece.is_empty())
}

impl Names {
    fn of_files(db: &TclDatabase, project: Project, files: &[SourceFile]) -> Self {
        let (tails, odd): (HashSet<_>, HashSet<_>) = (files.iter())
            .flat_map(|&file| {
                let declared = tcl_lsp_db::file_decls(db, file);
                let tails: Vec<String> = (declared.procs.iter())
                    .map(|name| key_tail(name).to_owned())
                    .collect();
                tails
            })
            .partition(|tail| pieces(tail).eq([tail.as_str()]));
        let reached = (files.iter())
            .map(|&file| reach_of(db, project, file))
            .collect();
        Self {
            tails,
            odd,
            reached,
        }
    }

    fn are_in(&self, text: &str) -> bool {
        !self.tails.is_empty() && pieces(text).any(|piece| self.tails.contains(piece))
            || self.odd.iter().any(|name| text.contains(name.as_str()))
    }
}

/// What `read` gives for each of `files`, with several threads. `None` when an
/// edit waits: Salsa keeps what is finished, so the next pass goes on there.
fn read_together<T: Send>(
    snapshot: &DbSnapshot,
    files: &[SourceFile],
    read: impl Fn(&TclDatabase, SourceFile) -> T + Sync,
) -> Option<Vec<T>> {
    const AT_ONCE: usize = 16;
    let next = AtomicUsize::new(0);
    // A snapshot can't be shared between threads, so each gets its own.
    let census = &*snapshot.census;
    let read_some = |db: &TclDatabase| {
        let mut found = Vec::new();
        loop {
            let from = next.fetch_add(AT_ONCE, Ordering::Relaxed);
            let Some(some) = files.get(from..).filter(|some| !some.is_empty()) else {
                return found;
            };
            for (at, &file) in some.iter().enumerate().take(AT_ONCE) {
                if census.has_writer() {
                    return found;
                }
                found.push((from + at, read(db, file)));
            }
        }
    };
    let threads = crate::rt::available_parallelism()
        .min(MOST_READERS)
        .min(files.len().div_ceil(AT_ONCE));
    let mut found = std::thread::scope(|scope| {
        let helpers: Vec<_> = (1..threads)
            .map(|_| {
                let (db, read_some) = (TclDatabase::clone(snapshot), &read_some);
                scope.spawn(move || read_some(&db))
            })
            .collect();
        let mut found = read_some(snapshot);
        for helper in helpers {
            match helper.join() {
                Ok(more) => found.extend(more),
                // The caller waits for the unwinding of a cancelled query.
                Err(unwound) => std::panic::resume_unwind(unwound),
            }
        }
        found
    });
    found.sort_unstable_by_key(|(at, _)| *at);
    (found.len() == files.len()).then(|| found.into_iter().map(|(_, read)| read).collect())
}
