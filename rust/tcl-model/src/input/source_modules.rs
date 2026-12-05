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

//! Driver-attested source files a document may load.

use std::sync::Arc;
use tcl_names::origin::{
    ExecutedScriptMapping, ExecutedScriptSource, SourceOriginId, SourceOriginKind,
};

/// A driver-attested file read consumed only by a reached native source handler.
///
/// The decoded bytes and physical file identity are exact. A workspace filename
/// or known procedure declaration does not certify that this file is loaded.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TrustedSourceModuleLoader {
    /// Native engine family audited by the driver.
    pub required_core_family: tcl_dialect::model::Family,
    /// Actual evaluated filename accepted by this file-read contract.
    pub path: String,
    /// Explicit encoding name, or the audited native default when absent.
    pub encoding: Option<String>,
    /// Exact decoded source and its driver-owned file implementation identity.
    pub source: ExecutedScriptSource,
    /// Rooted command names an auto-load index maps to this file. When one is
    /// called while absent under the stock `unknown` handler, the file is
    /// sourced in full and the call retried, as `auto_load` does.
    pub autoload: Vec<String>,
}

impl TrustedSourceModuleLoader {
    /// Retain an actual driver-validated file implementation and decoded bytes.
    /// The driver must apply the selected native encoding and file EOF protocol.
    #[must_use]
    pub fn new(
        required_core_family: tcl_dialect::model::Family,
        path: String,
        encoding: Option<String>,
        implementation_id: String,
        text: &Arc<str>,
    ) -> Self {
        let origin = Arc::new(SourceOriginId::loaded(
            Arc::from(path.as_str()),
            Arc::from(implementation_id),
            text,
        ));
        Self {
            required_core_family,
            path,
            encoding,
            source: ExecutedScriptSource {
                text: origin.source_image().clone(),
                origin,
                mapping: ExecutedScriptMapping::Contiguous { base: 0 },
            },
            autoload: Vec::new(),
        }
    }

    /// A sibling workspace document offered for auto-loading. It keeps the
    /// document's own authored origin, so what it declares is the same
    /// declaration the document's analysis retains, whichever loads it.
    #[must_use]
    pub fn workspace_document(path: String, text: &str, names: Vec<String>) -> Self {
        let image = tcl_lexer::SourceImage::document(text);
        Self {
            required_core_family: tcl_dialect::model::Family::Tcl,
            path,
            encoding: None,
            source: ExecutedScriptSource {
                text: image.clone(),
                origin: Arc::new(SourceOriginId::authored_image(image)),
                mapping: ExecutedScriptMapping::Contiguous { base: 0 },
            },
            autoload: names,
        }
    }

    /// The same contract, auto-loadable for each of `names` (rooted).
    #[must_use]
    pub fn with_autoload(mut self, names: Vec<String>) -> Self {
        self.autoload = names;
        self
    }

    /// Validate a selected native file read against this exact retained contract.
    #[must_use]
    pub fn matches_selected_file(
        &self,
        path: &str,
        encoding: Option<&str>,
        dialect: tcl_native_model::InvocationDialect,
    ) -> bool {
        dialect.family() == Some(self.required_core_family)
            && self.path == path
            && self.encoding.as_deref() == encoding
            && self.source.base() == 0
            && matches!(self.source.origin.kind(), SourceOriginKind::Loaded {
                path: retained, implementation_id, source,
            } if retained.as_ref() == path && !implementation_id.is_empty() && source == &self.source.text)
    }
}
