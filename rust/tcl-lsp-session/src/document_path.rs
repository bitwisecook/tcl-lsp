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

//! File and virtual workspace paths resolved from parsed document URIs.

use std::borrow::Cow;

use ls_types::Uri;

/// A document/workspace URI was unavailable under the selected native policy.
/// The result supplies no file/provider absence, source freshness or edit grant.
pub use tcl_source_store::file_uri::FileUriPathUnavailable as DocumentFilePathUnavailable;

/// Decode the original parsed LSP URI using the shared native document owner.
/// VS Code authority interoperability is explicit and distinct from host file
/// actions; this does not widen [`file_action_path`]'s nonlocal refusal.
pub fn document_file_path(uri: &Uri) -> Result<std::path::PathBuf, DocumentFilePathUnavailable> {
    tcl_source_store::file_uri::to_path(
        uri.as_str(),
        tcl_source_store::file_uri::FileUriPathPurpose::VsCodeDocument,
    )
}

/// The analyser path of a document or workspace-folder URI.
///
/// A `file:` URI keeps its native path. A hierarchical virtual-workspace URI
/// (`vscode-vfs://github/o/r/a.tcl`) maps into the store's
/// [`tcl_source_store::file_uri::VIRTUAL_URI_MOUNT`], the same path the browser
/// `MemoryStore` files it under, and `canonical_file_uri` maps it back. An
/// opaque URI (`untitled:Untitled-1`) has none. This grants no file action:
/// that is [`file_action_path`].
pub trait DocumentPath {
    /// See [`DocumentPath`].
    fn document_path(&self) -> Option<Cow<'_, std::path::Path>>;
}

impl DocumentPath for Uri {
    fn document_path(&self) -> Option<Cow<'_, std::path::Path>> {
        if self.scheme().as_str().eq_ignore_ascii_case("file") {
            self.to_file_path()
        } else {
            tcl_source_store::file_uri::to_virtual_uri_path(self.as_str())
                .ok()
                .map(Cow::Owned)
        }
    }
}

/// Strict incoming file-URI boundary for host file actions. URI repair and
/// display normalization cannot establish a path. Decode with the protocol
/// provider, rejecting its lossy Unicode fallback and unsupported authorities.
#[must_use]
pub fn file_action_path(uri: &Uri) -> Option<std::path::PathBuf> {
    if !uri.scheme().as_str().eq_ignore_ascii_case("file")
        || uri.query().is_some()
        || uri.fragment().is_some()
    {
        return None;
    }
    let authority = uri
        .authority()
        .map_or_default(|authority| authority.as_str());
    if !(authority.is_empty() || cfg!(unix) && authority.eq_ignore_ascii_case("localhost")) {
        return None;
    }
    let decoded = uri.path().decode().to_string().ok()?;
    if decoded.contains('\0') {
        return None;
    }
    let path = uri.to_file_path()?.into_owned();
    (path.is_absolute() && path.to_str().is_some()).then_some(path)
}

#[cfg(test)]
mod file_action_path_tests {
    use super::*;

    #[test]
    fn incoming_file_action_paths_reject_lossy_or_unrepresented_uri_data() {
        for raw in [
            "file:///tmp/%FF.tcl",
            "file:///tmp/%00.tcl",
            "file:///tmp/x.tcl?query",
            "file:///tmp/x.tcl#fragment",
            "file://remote/tmp/x.tcl",
            "untitled:buffer",
        ] {
            let uri: Uri = raw.parse().unwrap();
            assert!(file_action_path(&uri).is_none(), "{raw}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn incoming_file_action_paths_preserve_actual_posix_path_data() {
        for (raw, expected) in [
            ("file:///tmp/a%20%CE%BB.tcl", "/tmp/a λ.tcl"),
            ("file:////server/share.tcl", "//server/share.tcl"),
            ("file:///tmp/a%5Cb.tcl", "/tmp/a\\b.tcl"),
        ] {
            let uri: Uri = raw.parse().unwrap();
            assert_eq!(
                file_action_path(&uri).as_deref(),
                Some(std::path::Path::new(expected))
            );
        }
    }
}

#[cfg(test)]
mod document_file_path_tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn document_authority_support_does_not_widen_file_action_authority() {
        let uri: Uri = "file://srv/share/a.tcl".parse().unwrap();
        assert_eq!(
            document_file_path(&uri).unwrap().to_str(),
            Some("//srv/share/a.tcl")
        );
        assert!(file_action_path(&uri).is_none());
    }
}
