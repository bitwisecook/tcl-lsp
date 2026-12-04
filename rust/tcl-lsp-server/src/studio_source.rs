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

//! JSON-RPC dispatch and reload settlement for Studio sources.

use tcl_lsp_workspace::studio_source::apply_studio_source_request;

use super::{Backend, DocumentSourceUnavailable, ReloadTrigger, jsonrpc};

impl Backend {
    pub(super) async fn studio_source_command(
        &self,
        arguments: &[serde_json::Value],
    ) -> jsonrpc::Result<Option<serde_json::Value>> {
        let Some(outcome) = apply_studio_source_request(
            &self.studio_sources,
            &self.session.store,
            arguments,
            self.spec_pack_discovery(),
        )
        .await
        .map_err(DocumentSourceUnavailable::from)?
        else {
            return Err(jsonrpc::Error::invalid_params(
                "Expected one Studio acquire, publish or retire request",
            ));
        };
        if outcome.accepted() && self.reload_spec_packs(ReloadTrigger::StudioSource).await? {
            self.reschedule_all_open_documents().await;
        }
        let reply = outcome
            .confirmed_reply(&self.studio_sources, self.session.store.as_ref())
            .await
            .map_err(DocumentSourceUnavailable::from)?;
        Ok(Some(reply))
    }
}
