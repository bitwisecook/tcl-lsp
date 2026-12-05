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

//! Attach disk decoding evidence to the matching open document.

use crate::{Backend, Uri};

impl Backend {
    pub(in super::super) async fn attach_open_disk_decode_report(
        &self,
        uri: &Uri,
        text: &str,
        version: i32,
    ) {
        let decode_report = Self::decode_report_for_matching_disk_text(
            &self.session.store,
            uri,
            text,
            self.declared_script_encoding(),
        )
        .await;
        if let Some(decode_report) = decode_report {
            let mut docs = self.session.documents.lock("did_open").await;
            if let Some(doc) = docs.get_mut(uri)
                && doc.version == Some(version)
                && doc.text.as_ref() == text
            {
                doc.decode_report = Some(decode_report);
            }
        }
    }
}
