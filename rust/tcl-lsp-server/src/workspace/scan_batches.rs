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

//! Publication of analysed workspace scan batches.

use std::collections::HashSet;

use tcl_lsp_session::workspace_state::PackageResolver;
use tcl_lsp_workspace::ScannedDocument;
use tcl_lsp_workspace::package_database::extend_resolver_with_document_auto_paths;

use crate::Backend;
use crate::documents::DocumentSourceResult;
use crate::source_publication::{DiskPublicationOutcome, DiskRemovalPolicy};

impl Backend {
    pub(super) async fn merge_scanned_auto_paths(
        &self,
        rows: Vec<ScannedDocument>,
        coverage_complete: &mut bool,
        resolver: PackageResolver,
    ) -> DocumentSourceResult<(PackageResolver, usize)> {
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
        // Extend the resolver only with rows admitted by final publication.
        let resolver = extend_resolver_with_document_auto_paths(
            self.session.store.as_ref(),
            resolver,
            &published_rows,
        );
        Ok((resolver, published_rows.len()))
    }
}
