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

//! Checked document paths and canonical file URI construction.

use std::borrow::Cow;
use std::fmt;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use ls_types::Uri;
use tcl_lsp_session::db_state::DbState;
use tcl_lsp_session::document_store::DocumentStore;
use tcl_lsp_session::source_inputs::PublishedSourcePaths;
use tcl_source_store as vfs;
use tcl_source_store::file_uri::FileUriPathUnavailable;

use crate::document_state::DocumentState;

/// Failure to select a current path receipt for a document.
#[derive(Debug)]
pub enum DocumentPathLookupError {
    Admission(DocumentPathUnavailable),
    PublishedPathUnavailable { uri: Uri },
}

impl From<DocumentPathUnavailable> for DocumentPathLookupError {
    fn from(error: DocumentPathUnavailable) -> Self {
        Self::Admission(error)
    }
}

/// Find and validate the receipt paired with the published source.
///
/// # Errors
/// Returns an error if the live file has no matching receipt or its path is refused.
pub(crate) async fn published_document_path_admission(
    database: &DbState,
    published_paths: &PublishedSourcePaths<DocumentPathAdmission, impl BuildHasher>,
    store: &dyn vfs::SourceStore,
    uri: &Uri,
) -> Result<Option<Arc<DocumentPathAdmission>>, DocumentPathLookupError> {
    let selected = database
        .published_source_path(uri, published_paths)
        .await
        .map_err(|_| DocumentPathLookupError::PublishedPathUnavailable { uri: uri.clone() })?;
    if let Some(admission) = &selected {
        admission.check_for(uri, store)?;
    }
    Ok(selected)
}

/// Admit the URI, preferring the receipt of an open buffer or published source.
///
/// # Errors
/// Returns a path refusal or a mismatched published receipt before source or cache access.
pub async fn document_path_admission<D: Send + Sync>(
    documents: &DocumentStore<DocumentState<D>>,
    database: &DbState,
    published_paths: &PublishedSourcePaths<DocumentPathAdmission, impl BuildHasher>,
    store: &dyn vfs::SourceStore,
    uri: &Uri,
) -> Result<Arc<DocumentPathAdmission>, DocumentPathLookupError> {
    let checked = DocumentPathAdmission::capture(uri, store)?;
    let retained = documents
        .lock("source_path_admission")
        .await
        .get(uri)
        .and_then(|state| state.path_admission.clone());
    if let Some(retained) = retained {
        retained.check_for(uri, store)?;
        return Ok(retained);
    }
    if let Some(published) =
        published_document_path_admission(database, published_paths, store, uri).await?
    {
        return Ok(published);
    }
    checked.check_for(uri, store)?;
    Ok(Arc::new(checked))
}

/// Classify a failed read of a selected path as absence when the file is
/// missing or the selected path names a directory. The caller still checks
/// the path admission before publishing a negative answer.
#[must_use]
pub fn source_read_is_absent(
    store: &dyn vfs::SourceStore,
    path: &Path,
    cause: &std::io::Error,
) -> bool {
    matches!(
        cause.kind(),
        std::io::ErrorKind::NotFound
            | std::io::ErrorKind::NotADirectory
            | std::io::ErrorKind::IsADirectory
    ) || store.metadata(path).is_ok_and(|metadata| metadata.is_dir)
}

/// A refusal to admit a document path or use a previously admitted path.
#[derive(Debug, Clone)]
pub enum DocumentPathUnavailable {
    /// The file URI or its native path cannot be represented.
    Path {
        uri: Uri,
        cause: FileUriPathUnavailable,
    },
    /// A receipt was supplied for another URI.
    ForeignReceipt {
        expected: Uri,
        // Keep the error small on every success path.
        actual: Box<Uri>,
    },
    /// The source provider refused the URI, path, or publication.
    Store {
        uri: Uri,
        cause: vfs::SourceUriPathUnavailable,
    },
}

impl fmt::Display for DocumentPathUnavailable {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path { uri, cause } => {
                write!(out, "source URI {} is unavailable: {cause:?}", uri.as_str())
            }
            Self::ForeignReceipt { expected, actual } => write!(
                out,
                "source path receipt for {} does not belong to {}",
                actual.as_str(),
                expected.as_str()
            ),
            Self::Store { uri, cause } => {
                write!(out, "source URI {} is unavailable: {cause}", uri.as_str())
            }
        }
    }
}

impl std::error::Error for DocumentPathUnavailable {}

/// Project the retained URI and analyser path for a tracked source input.
#[must_use]
pub fn project_source_admission(admission: &DocumentPathAdmission) -> (&Uri, Option<&str>) {
    (admission.uri(), admission.analyser_path())
}

/// Checked original URI-to-path data for one source-publication operation.
/// Non-file documents carry no filesystem path. Refused file URIs cannot
/// acquire that state. The receipt supplies no source freshness or edit grant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentPathAdmission {
    uri: Uri,
    path: Option<AdmittedPath>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AdmittedPath {
    selected: vfs::SourceUriPath,
    source_origin: Option<vfs::SourcePathOrigin>,
    analyser_spelling: String,
}

impl DocumentPathAdmission {
    /// Capture a document URI's currently selected path, or admit a non-file URI.
    pub fn capture(
        uri: &Uri,
        store: &dyn vfs::SourceStore,
    ) -> Result<Self, DocumentPathUnavailable> {
        let selected = match store.document_uri_path(uri.as_str()) {
            Ok(selected) => selected,
            Err(vfs::SourceUriPathUnavailable::Uri(FileUriPathUnavailable::NotFile)) => {
                return Ok(Self {
                    uri: uri.clone(),
                    path: None,
                });
            }
            Err(vfs::SourceUriPathUnavailable::Uri(cause)) => {
                return Err(DocumentPathUnavailable::Path {
                    uri: uri.clone(),
                    cause,
                });
            }
            Err(cause) => {
                return Err(DocumentPathUnavailable::Store {
                    uri: uri.clone(),
                    cause,
                });
            }
        };
        if selected.original_uri() != uri.as_str() {
            return Err(DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause: vfs::SourceUriPathUnavailable::ForeignProvider,
            });
        }
        store
            .validate_document_uri_path(&selected)
            .map_err(|cause| DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause,
            })?;
        let analyser_spelling = selected
            .path()
            .to_str()
            .ok_or_else(|| DocumentPathUnavailable::Path {
                uri: uri.clone(),
                cause: FileUriPathUnavailable::InvalidUnicode,
            })?
            .to_owned();
        Ok(Self {
            uri: uri.clone(),
            path: Some(AdmittedPath {
                selected,
                source_origin: None,
                analyser_spelling,
            }),
        })
    }

    fn from_selected_path(
        uri: &Uri,
        path: &Path,
        store: &dyn vfs::SourceStore,
    ) -> Result<Self, DocumentPathUnavailable> {
        // The forward URI and the actual scan Path are paired by ConstructedFileUri.
        // Windows drive and verbatim spellings can differ from their URI aliases.
        let origin =
            store
                .source_path_origin(path)
                .map_err(|cause| DocumentPathUnavailable::Store {
                    uri: uri.clone(),
                    cause,
                })?;
        store
            .validate_source_path_origin(&origin)
            .map_err(|cause| DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause,
            })?;
        let mut admission = Self::capture(uri, store)?;
        let Some(path) = &mut admission.path else {
            return Err(DocumentPathUnavailable::Path {
                uri: uri.clone(),
                cause: FileUriPathUnavailable::NotFile,
            });
        };
        if path.selected.kind() != origin.kind() {
            return Err(DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause: vfs::SourceUriPathUnavailable::ForeignProvider,
            });
        }
        // A registered virtual URI takes precedence over the scan's forward key.
        if path.selected.kind() == vfs::SourceUriPathKind::Virtual
            && path.selected.path().as_os_str() != origin.path().as_os_str()
        {
            return Err(DocumentPathUnavailable::Store {
                uri: uri.clone(),
                cause: vfs::SourceUriPathUnavailable::PathOriginMismatch,
            });
        }
        origin
            .path()
            .to_str()
            .ok_or_else(|| DocumentPathUnavailable::Path {
                uri: uri.clone(),
                cause: FileUriPathUnavailable::InvalidUnicode,
            })?
            .clone_into(&mut path.analyser_spelling);
        path.source_origin = Some(origin);
        admission.check_for(uri, store)?;
        Ok(admission)
    }

    /// The original URI checked by this receipt.
    #[must_use]
    pub const fn uri(&self) -> &Uri {
        &self.uri
    }

    /// Whether the receipt carries a filesystem path.
    #[must_use]
    pub const fn has_filesystem_path(&self) -> bool {
        self.path.is_some()
    }

    /// Require the URI to match the receipt before using it.
    pub fn check_uri(&self, uri: &Uri) -> Result<(), DocumentPathUnavailable> {
        if self.uri() == uri {
            Ok(())
        } else {
            Err(DocumentPathUnavailable::ForeignReceipt {
                expected: uri.clone(),
                actual: Box::new(self.uri().clone()),
            })
        }
    }

    /// Check that the provider still accepts the receipt's path mappings.
    pub fn check_current(
        &self,
        store: &dyn vfs::SourceStore,
    ) -> Result<(), DocumentPathUnavailable> {
        if let Some(path) = &self.path {
            self.check_origin(store)?;
            store
                .validate_document_uri_path(&path.selected)
                .map_err(|cause| self.store_error(cause))?;
        }
        Ok(())
    }

    /// Check both the original URI and the provider's current mappings.
    pub fn check_for(
        &self,
        uri: &Uri,
        store: &dyn vfs::SourceStore,
    ) -> Result<(), DocumentPathUnavailable> {
        self.check_uri(uri)?;
        self.check_current(store)
    }

    /// Publish while the provider holds all admitted path mappings current.
    pub fn with_current<T>(
        admissions: &[&Self],
        store: &dyn vfs::SourceStore,
        mut publish: impl FnMut() -> T,
    ) -> Result<T, DocumentPathUnavailable> {
        for admission in admissions {
            admission.check_origin(store)?;
        }
        let selected = admissions
            .iter()
            .filter_map(|admission| admission.path.as_ref().map(|path| &path.selected))
            .collect::<Vec<_>>();
        if selected.is_empty() {
            return Ok(publish());
        }
        let owner = admissions[0];
        let mut result = None;
        store
            .with_current_document_paths(&selected, &mut || result = Some(publish()))
            .map_err(|cause| owner.store_error(cause))?;
        result.ok_or_else(|| owner.store_error(vfs::SourceUriPathUnavailable::ProviderUnavailable))
    }

    /// The Unicode path passed to the analyser, with the actual scan spelling when available.
    #[must_use]
    pub fn analyser_path(&self) -> Option<&str> {
        self.path
            .as_ref()
            .map(|path| path.analyser_spelling.as_str())
    }

    /// The actual scan path when supplied, otherwise the path selected by the URI.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_ref().map(|path| {
            path.source_origin
                .as_ref()
                .map_or_else(|| path.selected.path(), vfs::SourcePathOrigin::path)
        })
    }

    /// Check currency and borrow the provider's URI mapping for a saved-source read.
    pub fn current_saved_source_path<'a>(
        &'a self,
        store: &dyn vfs::SourceStore,
    ) -> Result<&'a vfs::SourceUriPath, DocumentPathUnavailable> {
        self.check_current(store)?;
        self.path
            .as_ref()
            .map(|path| &path.selected)
            .ok_or_else(|| DocumentPathUnavailable::Path {
                uri: self.uri.clone(),
                cause: FileUriPathUnavailable::NotFile,
            })
    }

    fn check_origin(&self, store: &dyn vfs::SourceStore) -> Result<(), DocumentPathUnavailable> {
        if let Some(origin) = self
            .path
            .as_ref()
            .and_then(|path| path.source_origin.as_ref())
        {
            store
                .validate_source_path_origin(origin)
                .map_err(|cause| self.store_error(cause))?;
        }
        Ok(())
    }

    fn store_error(&self, cause: vfs::SourceUriPathUnavailable) -> DocumentPathUnavailable {
        DocumentPathUnavailable::Store {
            uri: self.uri.clone(),
            cause,
        }
    }

    /// Publish while the provider holds all checked path mappings and saved bytes current.
    pub fn with_current_sources<T>(
        admissions: &[&Self],
        sources: &[(&Self, &[u8])],
        store: &dyn vfs::SourceStore,
        mut publish: impl FnMut() -> T,
    ) -> Result<T, DocumentPathUnavailable> {
        let mut mappings = Vec::new();
        for admission in admissions {
            admission.check_current(store)?;
            if admission.has_filesystem_path() {
                mappings.push(admission.current_saved_source_path(store)?);
            }
        }
        let mut saved = Vec::with_capacity(sources.len());
        for (admission, bytes) in sources {
            saved.push((admission.current_saved_source_path(store)?, *bytes));
        }
        if mappings.is_empty() && saved.is_empty() {
            return Ok(publish());
        }
        let owner = admissions
            .first()
            .copied()
            .or_else(|| sources.first().map(|(admission, _)| *admission))
            .expect("selected source inputs retain an admission");
        let mut result = None;
        store
            .with_current_source_inputs(&mappings, &saved, &[], &mut || {
                result = Some(publish());
            })
            .map_err(|cause| owner.store_error(cause))?;
        result.ok_or_else(|| owner.store_error(vfs::SourceUriPathUnavailable::ProviderUnavailable))
    }

    /// Publish while the provider holds the admitted saved sources current.
    pub fn with_current_saved_sources<T>(
        sources: &[(&Self, &[u8])],
        store: &dyn vfs::SourceStore,
        mut publish: impl FnMut() -> T,
    ) -> Result<T, DocumentPathUnavailable> {
        if sources.is_empty() {
            return Ok(publish());
        }
        let mut selected = Vec::with_capacity(sources.len());
        for (admission, bytes) in sources {
            selected.push((admission.current_saved_source_path(store)?, *bytes));
        }
        let owner = sources[0].0;
        let mut result = None;
        store
            .with_current_document_sources(&selected, &mut || result = Some(publish()))
            .map_err(|cause| owner.store_error(cause))?;
        result.ok_or_else(|| owner.store_error(vfs::SourceUriPathUnavailable::ProviderUnavailable))
    }
}

/// The URI for a file path, in the **one canonical form** both sides of the
/// protocol use.
///
/// Every URI the server constructs for itself goes through here — the workspace
/// scan, the `source` / autoload cross-file resolver, the entry-point resolver.
/// Client-sent URIs use the same string canonicalisation at the transport
/// boundary, so a file the server found on disk
/// and the same file open in the editor are the same string.  Without that,
/// they are two documents to everything keyed by URI: find-references,
/// workspace symbols, and rename each see one file twice.
///
/// Relative paths retain the provider's filesystem canonicalisation requirement;
/// absolute paths need not exist and keep their supplied spelling. The selected
/// actual path must be losslessly representable as Unicode: opaque native units
/// return `None`, while a literal Unicode replacement character remains data.
///
/// URI construction uses the shared Core actual-Path owner with an explicit
/// VS Code product spelling; its compatibility alias cannot recover the actual
/// Path. The scan retains a separate forward carrier through provider admission.
#[must_use]
pub fn canonical_file_uri<P: AsRef<Path>>(path: P) -> Option<Uri> {
    constructed_file_uri(path.as_ref()).map(|constructed| constructed.uri)
}

/// Forward-only geometry: the resolved actual Path and its product alias stay
/// together. This supplies no provider, filesystem identity or source currency.
#[derive(Debug)]
pub struct ConstructedFileUri {
    path: PathBuf,
    uri: Uri,
}

impl ConstructedFileUri {
    /// The canonical document key paired with this actual path.
    #[must_use]
    pub const fn uri(&self) -> &Uri {
        &self.uri
    }

    /// Check this actual path and its canonical document key against the provider.
    pub fn admission(
        &self,
        store: &dyn vfs::SourceStore,
    ) -> Result<DocumentPathAdmission, DocumentPathUnavailable> {
        DocumentPathAdmission::from_selected_path(&self.uri, &self.path, store)
    }
}

/// Construct the canonical document key while retaining the original path.
#[must_use]
pub fn constructed_file_uri(path: &Path) -> Option<ConstructedFileUri> {
    // A virtual-workspace document keeps the scheme it was opened under.
    if let Some(original) = tcl_source_store::file_uri::from_virtual_uri_path(path) {
        return Some(ConstructedFileUri {
            path: path.to_path_buf(),
            uri: Uri::from_str(&original).ok()?,
        });
    }
    // Preserve the original absolute/no-existence and relative/canonicalise policy.
    // A browser worker (wasm32-unknown-unknown) has neither `Path::is_absolute`
    // for a rooted path nor a filesystem to canonicalise against; its store's
    // virtual paths are rooted, so a rooted path is the absolute spelling there.
    let rooted_without_os =
        cfg!(all(target_family = "wasm", target_os = "unknown")) && path.has_root();
    let selected = if path.is_absolute() || rooted_without_os {
        std::borrow::Cow::Borrowed(path)
    } else {
        std::borrow::Cow::Owned(std::fs::canonicalize(path).ok()?)
    };
    let raw = tcl_source_store::file_uri::from_path_for_vscode_document(selected.as_ref())?;
    let canonical = canonical_uri_string(&raw);
    Some(ConstructedFileUri {
        path: selected.into_owned(),
        uri: Uri::from_str(&canonical).ok()?,
    })
}

/// The canonical string form of `raw`: percent-escape hex pinned upper-case and
/// a Windows drive letter pinned lower-case.
///
/// Idempotent, and a byte-for-byte no-op on a URI that is already canonical —
/// which every URI VS Code sends is. Purely syntactic: it never touches the
/// file system and never decodes an escape, so it cannot turn one path into
/// another.
#[must_use]
pub fn canonical_uri_string(raw: &str) -> Cow<'_, str> {
    let bytes = raw.as_bytes();
    let needs_hex_fix = bytes.iter().enumerate().any(|(i, &b)| {
        b == b'%'
            && matches!(bytes.get(i + 1..i + 3), Some(h) if h.iter().any(u8::is_ascii_lowercase))
    });
    let drive = drive_letter_offset(raw);
    let needs_drive_fix = drive.is_some_and(|i| bytes[i].is_ascii_uppercase());
    if !needs_hex_fix && !needs_drive_fix {
        return Cow::Borrowed(raw);
    }
    let mut out: Vec<u8> = bytes.to_vec();
    if needs_hex_fix {
        let mut i = 0;
        while i + 2 < out.len() {
            if out[i] == b'%' && out[i + 1].is_ascii_hexdigit() && out[i + 2].is_ascii_hexdigit() {
                out[i + 1] = out[i + 1].to_ascii_uppercase();
                out[i + 2] = out[i + 2].to_ascii_uppercase();
                i += 3;
            } else {
                i += 1;
            }
        }
    }
    if let Some(i) = drive {
        out[i] = out[i].to_ascii_lowercase();
    }
    Cow::Owned(String::from_utf8(out).unwrap_or_else(|_| raw.to_owned()))
}

/// Byte offset of the Windows drive letter in `raw`, when its path starts with
/// one — `file:///C:/…` or `file:///C%3A/…`.
///
/// Only for a `file:` URI with an empty authority, which is the only shape
/// either `URI.file()` or `Uri::from_file_path` produces for a Windows path.
fn drive_letter_offset(raw: &str) -> Option<usize> {
    const PREFIX: &str = "file:///";
    let rest = raw.strip_prefix(PREFIX)?;
    let letter = rest.as_bytes().first().copied()?;
    if !letter.is_ascii_alphabetic() {
        return None;
    }
    let tail = rest.get(1..)?;
    // `C:/…`, `C:` at the very end, `C%3A/…`, or `C%3a` — a colon written
    // either way, and with or without a trailing path.
    let colon = tail == ":"
        || tail.starts_with(":/")
        || tail.eq_ignore_ascii_case("%3a")
        || tail.len() > 3 && tail[..3].eq_ignore_ascii_case("%3a") && tail.as_bytes()[3] == b'/';
    colon.then_some(PREFIX.len())
}
