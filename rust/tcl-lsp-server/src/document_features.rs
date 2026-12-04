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

//! Completion, links, inlay hints and host inputs for formatting requests.

use std::sync::Arc;

use ls_types::{FormattingOptions, Uri};
use tcl_ide_format::formatting::FormatterConfig;
use tcl_lsp_navigation::document_features::formatting::{FormattingHost, FormattingSource};
use tcl_lsp_session::document_requests::LocalDocumentSource;
use tcl_lsp_session::serve_error::ServeResult;
use tcl_registry::model::ingress::profile_for_dialect;

use crate::{Backend, formatter_config_from};

mod requests;

impl FormattingHost for Backend {
    async fn read_formatting_source(&self, uri: &Uri) -> ServeResult<Option<FormattingSource>> {
        let doc = self.read_local_document(uri).await?;
        Ok(doc.map(|doc| FormattingSource {
            raw_text: doc.raw_text.unwrap_or_else(|| Arc::clone(&doc.text)),
            document: LocalDocumentSource {
                text: doc.text,
                dialect: doc.dialect,
            },
        }))
    }

    async fn resolve_formatter_config(
        &self,
        uri: &Uri,
        dialect: &str,
        options: &FormattingOptions,
    ) -> FormatterConfig {
        let formatting = self.resolved_formatting(uri).await;
        formatter_config_from(&formatting, options, profile_for_dialect(dialect))
    }
}
