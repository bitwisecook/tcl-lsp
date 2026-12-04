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

//! The bounded worker window a scan analyses files through, and the batches it publishes.

use std::collections::HashSet;
use std::sync::Arc;

use tcl_lsp_documents::path_admission::source_read_is_absent;
use tcl_lsp_workspace::{WorkspaceScanTaskWindow, workspace_scan_trace};

use crate::Backend;
use crate::documents::{DocumentSourceResult, DocumentSourceUnavailable};
use crate::source_publication::{DiskPublicationOutcome, DiskRemovalPolicy};

use super::disk_reindex::DiskScanOutcome;
use super::{PublishedWorkspaceScanBatch, ScannedDocument, WorkspaceScanWorker};

pub(super) enum WorkspaceScanCandidate {
    Open,
    Scanned(DiskScanOutcome),
}

impl Backend {
    pub(super) fn enqueue_workspace_scan_candidate(
        tasks: &mut WorkspaceScanTaskWindow<WorkspaceScanCandidate>,
        worker: WorkspaceScanWorker,
    ) {
        let WorkspaceScanWorker {
            permit,
            open,
            uri,
            driver,
            store,
            path,
            scan_analyser_inputs_epoch,
            scan_class_factory_generation,
            document_dialect_overrides,
            folder_dialects,
            default_dialect,
        } = worker;
        tasks.spawn(async move {
            let _permit = permit;

            crate::rt::spawn_blocking(move || {
                if open.contains(&uri) {
                    return WorkspaceScanCandidate::Open;
                }
                if let Err(error) = driver.path_admission().check_for(&uri, store.as_ref()) {
                    return WorkspaceScanCandidate::Scanned(DiskScanOutcome::Unavailable(
                        error.into(),
                    ));
                }
                // Analysis form, matching `read_document` / `scan_disk_file`.
                // Shared decoder, for the same reason `scan_disk_file`
                // uses it: an ill-formed byte must not silently remove the
                // file from the workspace index.
                let (raw, _) = match store.read_source_as(&path, driver.analyser().script_encoding) {
                    Ok(source) => source,
                    Err(cause) if source_read_is_absent(store.as_ref(), &path, &cause) => {
                        return match driver.path_admission().check_for(&uri, store.as_ref()) {
                            Ok(()) => WorkspaceScanCandidate::Scanned(DiskScanOutcome::Absent(
                                Arc::clone(driver.path_admission()),
                            )),
                            Err(error) => WorkspaceScanCandidate::Scanned(
                                DiskScanOutcome::Unavailable(error.into()),
                            ),
                        };
                    }
                    Err(cause) => {
                        return WorkspaceScanCandidate::Scanned(DiskScanOutcome::Unavailable(
                            DocumentSourceUnavailable::Read {
                                uri,
                                cause: Arc::new(cause),
                            },
                        ));
                    }
                };
                let text = tcl_lexer::normalise_lone_cr(&raw).into_owned();
                if driver.analyser_inputs_epoch() != scan_analyser_inputs_epoch
                    || driver.class_factory_generation() != scan_class_factory_generation
                {
                    return WorkspaceScanCandidate::Scanned(DiskScanOutcome::Unavailable(
                        DocumentSourceUnavailable::ScanWorker {
                            cause: "workspace scan inputs changed before row analysis"
                                .to_owned(),
                        },
                    ));
                }
                let document_override = document_dialect_overrides
                    .get(uri.as_str())
                    .map(String::as_str);
                let dialect = Self::dialect_for_closed_sync(
                    &uri,
                    &text,
                    document_override,
                    &folder_dialects,
                    &default_dialect,
                );
                workspace_scan_trace!("candidate.analysis.begin path={path:?} bytes={} dialect={dialect}", text.len());
                match driver.analyse(&text, &dialect, None) {
                    Ok(seed) => {
                        workspace_scan_trace!("candidate.analysis.end path={path:?} commands={} procedures={} classes={}", seed.analysis.command_invocations.len(), seed.analysis.all_procs.len(), seed.analysis.all_classes.len());
                        WorkspaceScanCandidate::Scanned(DiskScanOutcome::Available(
                            Box::new(ScannedDocument {
                                uri,
                                text,
                                dialect,
                                expected_analyser_inputs_epoch: Some(scan_analyser_inputs_epoch),
                                expected_class_factory_generation: Some(
                                    scan_class_factory_generation,
                                ),
                                seed,
                            }),
                        ))
                    },
                    Err(error) => {
                        WorkspaceScanCandidate::Scanned(DiskScanOutcome::Unavailable(error.into()))
                    }
                }
            })
            .await
            .unwrap_or_else(|error| Self::unavailable_scan_worker(&error))
        });
    }

    pub(super) fn append_workspace_scan_candidate(
        item: WorkspaceScanCandidate,
        batch: &mut Vec<ScannedDocument>,
        coverage_complete: &mut bool,
    ) -> bool {
        match item {
            WorkspaceScanCandidate::Open
            | WorkspaceScanCandidate::Scanned(DiskScanOutcome::Absent(_)) => return false,
            WorkspaceScanCandidate::Scanned(DiskScanOutcome::Unavailable(_error)) => {
                *coverage_complete = false;
                return false;
            }
            WorkspaceScanCandidate::Scanned(DiskScanOutcome::Available(item)) => {
                if item.seed.analysis.analysis_context_unavailable.is_some() {
                    // Retain the typed row, but do not let an analysis that
                    // performed no declaration walk certify absence.
                    *coverage_complete = false;
                }
                batch.push(*item);
            }
        }
        true
    }

    pub(super) async fn publish_workspace_scan_batch(
        &self,
        rows: Vec<ScannedDocument>,
        coverage_complete: &mut bool,
    ) -> DocumentSourceResult<PublishedWorkspaceScanBatch> {
        let scanned_count = rows.len();
        let batch = self.current_scanned_rows(rows).await?;
        *coverage_complete &= batch.rows.len() == scanned_count;
        let (published, currentness) = self
            .publish_scanned_disk_results(
                &batch,
                &[],
                DiskRemovalPolicy::ClosedOnly,
                "merge_workspace_scan_results",
            )
            .await?;
        *coverage_complete &= currentness != DiskPublicationOutcome::Unavailable;
        let published = published.into_iter().collect::<HashSet<_>>();
        let published_rows = batch
            .rows
            .iter()
            .filter(|row| published.contains(&row.0))
            .cloned()
            .collect::<Vec<_>>();
        Ok(PublishedWorkspaceScanBatch {
            batch,
            published,
            rows: published_rows,
        })
    }

    pub(super) fn unavailable_scan_worker(cause: &impl ToString) -> WorkspaceScanCandidate {
        WorkspaceScanCandidate::Scanned(DiskScanOutcome::Unavailable(
            DocumentSourceUnavailable::ScanWorker {
                cause: cause.to_string(),
            },
        ))
    }
}
