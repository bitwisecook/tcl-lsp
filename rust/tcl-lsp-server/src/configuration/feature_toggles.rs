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

//! Resolve feature toggles for a document or the whole session.

use tcl_session::feature_toggles::FeatureToggles;
use tower_lsp_server::ls_types::Uri;

use crate::Backend;

use super::longest_folder_match;

impl Backend {
    /// The feature toggles in effect for `uri` — the session-wide set with
    /// the deepest containing folder's explicitly-set keys layered on top.
    ///
    /// Every per-URI toggle question resolves through this one place, so what
    /// `getEffectiveConfig` *reports* for a document cannot drift from what the
    /// providers *do* for it.  Were the command to report the global map while
    /// the gates below consulted the folder chain first, a client's
    /// toggle-took-effect barrier would observe a different fact from the one
    /// the provider uses.
    ///
    /// `uri` is optional because the command also answers for no document at
    /// all, which resolves to the global set alone.
    pub(in super::super) async fn resolved_feature_toggles(
        &self,
        uri: Option<&Uri>,
    ) -> FeatureToggles {
        let global = self.session.feature_toggles.snapshot().await;
        let Some(uri) = uri else { return global };
        let configs = self.folder_configs.lock().await;
        match longest_folder_match(&configs, uri) {
            Some(fc) => global.overlaid_with(&fc.feature_toggles),
            None => global,
        }
    }

    /// Whether the named `tclLsp.features.*` provider is enabled.
    pub(in super::super) async fn feature_enabled(&self, feature: &str, uri: &Uri) -> bool {
        self.resolved_feature_toggles(Some(uri))
            .await
            .is_enabled(feature)
    }

    /// Whether opt-in format-on-save (`tclLsp.features.willSaveWaitUntil`)
    /// is enabled for the document at `uri`.  Resolves per folder like
    /// [`Self::feature_enabled`] so a folder-scoped opt-in works in a
    /// multi-root workspace, but — unlike the default-on feature toggles — it
    /// defaults **off**, so it cannot reuse
    /// `feature_enabled` (whose absent-key fallback is `true`).
    pub(in super::super) async fn will_save_format_enabled(&self, uri: &Uri) -> bool {
        self.resolved_feature_toggles(Some(uri))
            .await
            .is_enabled_default_off("willSaveWaitUntil")
    }

    /// Whether the given opt-in inlay family is enabled for `uri`.
    ///
    /// Inlay hints are opt-in and default **off**.  The two families —
    /// `inlayTypeHints` (inferred variable types + format-string specifier
    /// labels) and `inlayParameterHints` (call-site parameter-name labels)
    /// — gate independently; the retired `inlayHints` key is normalised to
    /// `inlayTypeHints` on input (see [`FeatureToggles::apply`]).  Resolves
    /// per folder like [`Self::feature_enabled`] so a folder-scoped opt-in
    /// works in a multi-root workspace.
    pub(in super::super) async fn inlay_family_enabled(&self, uri: &Uri, family: &str) -> bool {
        self.resolved_feature_toggles(Some(uri))
            .await
            .is_enabled_default_off(family)
    }

    /// Whether the opt-in XC100-301 translatability diagnostics
    /// (`xcDiagnostics`) are enabled for `uri`.  Default **off**, resolved
    /// per folder like [`Self::inlay_family_enabled`].  Surfaced only on
    /// `f5-irules` documents (the only dialect the `f5-xc` translator runs
    /// on) — see [`Self::cross_file_resolution_enabled`] for the separate,
    /// dialect-general cross-file toggle.
    pub(in super::super) async fn xc_diagnostics_enabled(&self, uri: &Uri) -> bool {
        self.inlay_family_enabled(uri, "xcDiagnostics").await
    }

    /// Whether opt-in cross-file resolution (cross-file W120/W123
    /// suppression + cross-file E002/E003 arity) is enabled for `uri`.
    /// Default **off** (the underlying salsa `project` query walks every
    /// file in the workspace, so it's opt-in for perf), resolved per
    /// folder like [`Self::inlay_family_enabled`]. Applies to *every*
    /// dialect — deliberately independent of [`Self::xc_diagnostics_enabled`],
    /// which gates only the unrelated, f5-irules-specific XC100-301
    /// translatability lints.
    pub(in super::super) async fn cross_file_resolution_enabled(&self, uri: &Uri) -> bool {
        self.inlay_family_enabled(uri, "crossFileResolution").await
    }
}
