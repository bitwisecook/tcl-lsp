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

//! Pack load notices published as diagnostics on the pack files.

use std::sync::Arc;

use tcl_lsp_diagnostics::pack_notices::{PackNoticeBatch, PackNoticeContext, PreparedPackNotice};
use tower_lsp_server::ls_types::{MessageType, Uri};

use crate::Backend;
use crate::documents::DocumentSourceResult;

impl Backend {
    /// Opt-in captured notice evidence before URI/source publication filters.
    /// This reports no URI admission, live source currency or release verdict.
    async fn trace_raw_pack_notices(
        &self,
        packs: &tcl_spectcl::PackSet,
        collisions: &[tcl_spectcl::PackNotice],
        seq: u64,
    ) {
        if !matches!(option_env!("TCL_LSP_TRACE_PACK_NOTICES"), Some("1")) {
            return;
        }
        let bounded = |text: &str| {
            let mut characters = text.chars();
            let prefix = characters.by_ref().take(512).collect::<String>();
            (prefix, characters.next().is_some())
        };
        // Ten total rows per reload also bounds every individual mount. The
        // original PackNotice and exact PackSet file membership own context;
        // no diagnostic URI or reconstructed command name supplies identity.
        let notices = packs
            .notices
            .iter()
            .map(|notice| ("load_notice", notice))
            .chain(collisions.iter().map(|notice| ("collision", notice)));
        for (index, (kind, notice)) in notices.take(10).enumerate() {
            let (path, path_truncated) = bounded(&format!("{:?}", notice.path.to_string_lossy()));
            let (context, context_truncated) = bounded(&notice.context);
            let (message, message_truncated) = bounded(&notice.message);
            let pack_names = packs
                .packs
                .iter()
                .filter(|pack| pack.files.contains(&notice.path))
                .take(10)
                .map(|pack| bounded(&pack.name).0)
                .collect::<Vec<_>>();
            let row = serde_json::json!({
                "reload_sequence": seq.to_string(), "pack_set_key": packs.key.to_string(),
                "kind": kind, "notice_index": index, "notice_limit": 10,
                "load_notice_count": packs.notices.len(), "collision_count": collisions.len(),
                "notice_list_truncated": packs.notices.len().saturating_add(collisions.len()) > 10,
                "pack_names": pack_names, "path_debug": path, "path_truncated": path_truncated,
                "line": notice.line, "severity": format!("{:?}", notice.severity),
                "context": context, "context_truncated": context_truncated,
                "message": message, "message_truncated": message_truncated,
            });
            // JSON serialization escapes NUL and control characters. Each
            // descriptive string is at most 512 Unicode scalar values.
            self.session
                .client
                .log_message(MessageType::INFO, format!("[pack-notice-trace] {row}"))
                .await;
        }
    }

    /// Publish every pack's load notices — plus the `collisions` the caller
    /// computed against the plain registry — as diagnostics on the pack file
    /// they came from, and clear the ones a previous load left on files that
    /// are now clean.
    ///
    /// A notice is not a compile error — the pack loaded, minus the thing the
    /// notice names — so this is the natural surface for it: the author sees
    /// "unknown property `arty` dropped" on the line they typed it, in the
    /// editor they typed it in, exactly as they would a diagnostic on Tcl code.
    ///
    /// # An *open* pack file
    ///
    /// `.tclspec` is in `TCL_SOURCE_EXTENSIONS` (a pack is one Tcl script), so
    /// an open pack buffer is also an analysed document, and `publishDiagnostics`
    /// replaces a URI's whole set. The [standing notice publication] supplies
    /// loader notices to the push path, the fast tier and the pull cache.
    /// A URI nobody has open is then published
    /// straight from here (its analysed layer is empty, so the union is the
    /// notices); an open one is rescheduled instead, so the set that lands
    /// carries the analyser's findings *and* the loader's rather than
    /// whichever producer ran last.
    ///
    /// [standing notice publication]: tcl_lsp_diagnostics::pack_notices::PackNotices::set_pack_notices
    #[allow(clippy::too_many_lines)] // one request handler, step by step
    pub(super) async fn publish_spec_pack_notices(
        &self,
        packs: &Arc<tcl_spectcl::PackSet>,
        collisions: &[tcl_spectcl::PackNotice],
        seq: u64,
        sources: super::PackReloadSourceViews<'_>,
    ) -> DocumentSourceResult<()> {
        let super::PackReloadSourceViews {
            loader_inputs,
            studio_snapshot,
            overlays,
            read,
        } = sources;
        self.trace_raw_pack_notices(packs, collisions, seq).await;
        let mut by_uri = PackNoticeBatch::default();
        for notice in packs.notices.iter().chain(collisions) {
            let Some(prepared) = PreparedPackNotice::capture(
                notice,
                loader_inputs,
                studio_snapshot,
                self.session.store.as_ref(),
            ) else {
                continue;
            };
            let analysis = if let Some((uri, source)) = prepared.analysis_input() {
                Some(
                    self.analyse_with_workspace_classes(
                        uri,
                        source,
                        tcl_registry::model::ingress::profile_for_dialect("spectcl"),
                    )
                    .await?,
                )
            } else {
                None
            };
            by_uri.insert(prepared, analysis.as_deref());
        }

        // The settings that promise *no* diagnostics for a file —
        // `tclLsp.features.diagnostics = false` and a `tclLsp.diagnostics.exclude`
        // match — are honoured here, where the notice layer is set,
        // so both pull and push reports assemble from the same filtered set.
        //
        // A URI a setting now silences drops out of `by_uri`, joins the stale
        // set below and has its standing notices cleared on this pass; either
        // setting moving reloads packs (`ReloadTrigger::Config`), so the flip
        // itself is what runs it, and flipping back restores them the same way.
        let candidates: Vec<Uri> = by_uri.uris().cloned().collect();
        for uri in candidates {
            if !self.feature_enabled("diagnostics", &uri).await
                || self.diagnostics_excluded(&uri).await
            {
                by_uri.remove(&uri);
            }
        }

        // A file that had notices last time and does not now must be cleared,
        // or a fixed pack keeps its badge until the editor restarts — which
        // `set_pack_notices` reports as a touched URI just as a new notice is.
        let notices_for_publish = by_uri.clone();
        let registry_owners = overlays
            .iter()
            .map(|(_, registry)| Arc::clone(registry))
            .collect();
        let touched = self.diagnostic_publisher.pack_notices.set_pack_notices(
            seq,
            Arc::clone(packs),
            registry_owners,
            by_uri,
            read.files.to_vec(),
            read.workspace_trust,
        );
        // Open documents go back through their current report owner. Closed
        // files rejoin the installed pack publication and provider source at
        // the synchronous enqueue boundary below.
        let session_dialect = self.session_dialect().await;
        let session_profile = tcl_registry::model::ingress::profile_for_dialect(&session_dialect);
        let registry = overlays
            .iter()
            .find(|(profile, _)| profile.name == session_profile.name)
            .map(|(_, registry)| Arc::clone(registry));
        for uri in touched {
            let docs = self
                .session
                .documents
                .lock("publish_spec_pack_notices")
                .await;
            if let Some(document) = docs.get(&uri) {
                let dialect = document.dialect.clone();
                drop(docs);
                self.reschedule_diagnostics(uri, dialect).await;
                continue;
            }
            let Some(registry) = registry.as_ref() else {
                continue;
            };
            // Keep both the closed-document decision and the installed pack
            // generation through the final provider/source rejoin and enqueue.
            let published = self.session.packs.published.lock().await;
            if published.seq != seq || !Arc::ptr_eq(&published.packs, packs) {
                continue;
            }
            let receipt = notices_for_publish.first_source(&uri).map_or_else(
                || {
                    Some(self.diagnostic_publisher.enqueue_assembled(
                        uri.clone(),
                        Vec::new(),
                        None,
                        false,
                        false,
                    ))
                },
                |source| {
                    self.diagnostic_publisher
                        .pack_notices
                        .with_pack_notices_during(
                            PackNoticeContext {
                                uri: &uri,
                                source,
                                pack_seq: seq,
                                packs,
                                registry,
                                store: self.session.store.as_ref(),
                            },
                            Vec::new(),
                            |diagnostics| {
                                self.diagnostic_publisher.enqueue_assembled(
                                    uri.clone(),
                                    diagnostics,
                                    None,
                                    false,
                                    false,
                                )
                            },
                        )
                },
            );
            drop(published);
            drop(docs);
            if let Some(receipt) = receipt {
                let _ = receipt.await;
            }
        }
        Ok(())
    }
}
