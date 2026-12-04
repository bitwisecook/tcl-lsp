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

//! The smallest document that still reports one diagnostic.

use std::str::FromStr;

use tcl_lsp_commands::minimize_diagnostic::minimize_diagnostic;
use tower_lsp_server::jsonrpc;
use tower_lsp_server::ls_types::Uri;

use crate::Backend;

impl Backend {
    /// Handle `tcl-lsp.minimizeDiagnostic`: the smallest document that still
    /// reports a diagnostic.
    ///
    /// Arguments are `[uri, code]`. Null when the document does not report
    /// that code at all, which is what the clients render as "could not build
    /// a minimal repro".
    ///
    /// `renamed` is always false. Shrinking is line-based; renaming
    /// identifiers would make a smaller reproducer but a less recognisable
    /// one, and the field exists so a future pass can say it did that.
    pub(in super::super) async fn minimize_diagnostic_command(
        &self,
        args: &[serde_json::Value],
    ) -> jsonrpc::Result<Option<serde_json::Value>> {
        let Some(uri_str) = args.first().and_then(serde_json::Value::as_str) else {
            return Ok(None);
        };
        let Ok(uri) = Uri::from_str(uri_str) else {
            return Ok(None);
        };
        let Some(code) = args.get(1).and_then(serde_json::Value::as_str) else {
            return Ok(None);
        };
        let Some(doc) = self.read_local_document(&uri).await? else {
            return Ok(None);
        };

        let text = doc.text.to_string();
        let dialect = doc.dialect.clone();
        let code = code.to_owned();
        let value = crate::rt::spawn_blocking(move || minimize_diagnostic(&text, &dialect, &code))
            .await
            .unwrap_or(None);
        Ok(value)
    }
}
