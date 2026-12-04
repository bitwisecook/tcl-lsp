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

//! Studio source leases, saved images and pack publication currency.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ls_types::Uri;
use tcl_ide_model::wire_session::EditorWireSession;
use tcl_lsp_documents::path_admission::{DocumentPathAdmission, DocumentPathUnavailable};
use tcl_lsp_session::{rt, vfs};
use tokio::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StudioSourceLease {
    issuer: EditorWireSession,
    token: u32,
}

#[derive(serde::Deserialize)]
#[serde(tag = "operation", rename_all = "camelCase", deny_unknown_fields)]
enum StudioSourceRequest {
    Acquire {
        uri: Uri,
    },
    Publish {
        uri: Uri,
        lease: StudioSourceLease,
        revision: u32,
        source: String,
    },
    Retire {
        uri: Uri,
        lease: StudioSourceLease,
    },
}

struct StudioSource {
    admission: Arc<DocumentPathAdmission>,
    revision: u32,
    source: Option<Arc<str>>,
}

/// Live Studio leases and their acknowledgement by pack publication.
pub struct StudioSources {
    issuer: Option<EditorWireSession>,
    next: u32,
    closed: bool,
    generation: u64,
    published_generation: u64,
    published: HashMap<u32, u32>,
    retired: HashMap<u32, Uri>,
    rows: HashMap<u32, StudioSource>,
}

impl Default for StudioSources {
    fn default() -> Self {
        Self {
            issuer: EditorWireSession::allocate(),
            next: 0,
            closed: false,
            generation: 0,
            published_generation: 0,
            published: HashMap::new(),
            retired: HashMap::new(),
            rows: HashMap::new(),
        }
    }
}

impl StudioSources {
    fn advance(&mut self) -> Option<()> {
        self.generation = self.generation.checked_add(1)?;
        Some(())
    }

    fn acquire(&mut self, admission: Arc<DocumentPathAdmission>) -> Option<StudioSourceLease> {
        if self.closed {
            return None;
        }
        let issuer = self.issuer?;
        let token = self.next.checked_add(1)?;
        self.advance()?;
        self.next = token;
        let replaced = self
            .rows
            .iter()
            .filter(|(_, row)| {
                row.admission.uri() == admission.uri() || row.admission.path() == admission.path()
            })
            .map(|(token, _)| *token)
            .collect::<Vec<_>>();
        for token in replaced {
            if let Some(row) = self.rows.remove(&token) {
                self.retired.insert(token, row.admission.uri().clone());
            }
        }
        self.rows.insert(
            token,
            StudioSource {
                admission,
                revision: 0,
                source: None,
            },
        );
        Some(StudioSourceLease { issuer, token })
    }

    fn selected(&self, lease: StudioSourceLease, uri: &Uri) -> Option<&StudioSource> {
        if self.closed || self.issuer != Some(lease.issuer) {
            return None;
        }
        self.rows
            .get(&lease.token)
            .filter(|row| row.admission.uri() == uri)
    }

    fn publish(
        &mut self,
        lease: StudioSourceLease,
        uri: &Uri,
        revision: u32,
        source: String,
    ) -> bool {
        let Some(row) = self.selected(lease, uri) else {
            return false;
        };
        if revision <= row.revision || self.advance().is_none() {
            return false;
        }
        let Some(row) = self.rows.get_mut(&lease.token) else {
            return false;
        };
        row.revision = revision;
        row.source = Some(Arc::from(source));
        true
    }

    fn retire(&mut self, lease: StudioSourceLease, uri: &Uri) -> bool {
        if self.closed || self.issuer != Some(lease.issuer) {
            return false;
        }
        if self.retired.get(&lease.token) == Some(uri) {
            return true;
        }
        if self.selected(lease, uri).is_none() || self.advance().is_none() {
            return false;
        }
        self.rows.remove(&lease.token);
        self.retired.insert(lease.token, uri.clone());
        true
    }

    fn retirement_is_published(&self, lease: StudioSourceLease, uri: &Uri) -> bool {
        self.issuer == Some(lease.issuer)
            && self.retired.get(&lease.token) == Some(uri)
            && !self.rows.contains_key(&lease.token)
            && !self.published.contains_key(&lease.token)
    }

    /// Withdraw this connection's leases. Returns whether withdrawal needs publication.
    pub fn close(&mut self) -> bool {
        if self.closed {
            return !self.shutdown_publication_complete();
        }
        let changed =
            !self.rows.is_empty() || !self.published.is_empty() || self.has_unpublished_changes();
        self.closed = true;
        for (token, row) in self.rows.drain() {
            self.retired.insert(token, row.admission.uri().clone());
        }
        self.generation = self.generation.saturating_add(1);
        if !changed {
            self.published_generation = self.generation;
        }
        changed
    }

    /// Whether the closed connection has published withdrawal of every lease.
    #[must_use]
    pub fn shutdown_publication_complete(&self) -> bool {
        self.closed && self.published.is_empty() && !self.has_unpublished_changes()
    }

    /// Whether the live lease set has advanced beyond the published generation.
    #[must_use]
    pub fn has_unpublished_changes(&self) -> bool {
        self.generation != self.published_generation
    }

    /// Record the matching Studio snapshot while publishing its pack set.
    pub fn mark_published(&mut self, snapshot: &StudioSourceSnapshot) {
        self.published_generation = self.generation;
        self.published = snapshot
            .sources
            .iter()
            .map(|image| (image.token, image.revision))
            .collect();
    }

    fn published_revision(&self, lease: StudioSourceLease, revision: u32) -> bool {
        self.issuer == Some(lease.issuer) && self.published.get(&lease.token) == Some(&revision)
    }

    /// Retain the current generation and its exact Studio images for a reload.
    #[must_use]
    pub fn snapshot(&self) -> StudioSourceSnapshot {
        StudioSourceSnapshot {
            generation: self.generation,
            closed: self.closed,
            sources: self
                .rows
                .iter()
                .filter_map(|(token, row)| {
                    Some(StudioSourceImage {
                        token: *token,
                        revision: row.revision,
                        admission: Arc::clone(&row.admission),
                        source: Arc::clone(row.source.as_ref()?),
                    })
                })
                .collect(),
        }
    }

    /// Check that the retained generation and close state still match this session.
    #[must_use]
    pub fn matches_snapshot(&self, snapshot: &StudioSourceSnapshot) -> bool {
        self.generation == snapshot.generation && self.closed == snapshot.closed
    }
}

#[derive(Clone)]
struct StudioSourceImage {
    token: u32,
    revision: u32,
    admission: Arc<DocumentPathAdmission>,
    source: Arc<str>,
}

/// The exact Studio images retained for a pack reload.
pub struct StudioSourceSnapshot {
    generation: u64,
    closed: bool,
    sources: Vec<StudioSourceImage>,
}

impl StudioSourceSnapshot {
    /// Reborrow the retained Studio image and its original admission for a loader path.
    #[must_use]
    pub fn source_for_saved_path(
        &self,
        path: &Path,
    ) -> Option<(Arc<DocumentPathAdmission>, Arc<str>)> {
        self.sources.iter().find_map(|image| {
            image
                .admission
                .path()
                .is_some_and(|selected| selected.as_os_str() == path.as_os_str())
                .then(|| (Arc::clone(&image.admission), Arc::clone(&image.source)))
        })
    }

    /// Whether the snapshot supplies the original saved input for this path.
    #[must_use]
    pub fn supplies_saved_source(&self, path: &std::path::Path) -> bool {
        self.sources.iter().any(|image| {
            image
                .admission
                .path()
                .is_some_and(|selected| selected.as_os_str() == path.as_os_str())
        })
    }

    /// Run the callback while the Studio images and other saved inputs are current.
    pub fn with_current_saved_source_inputs<T>(
        &self,
        store: &dyn vfs::SourceStore,
        paths: &[(&vfs::SourcePathOrigin, &[u8])],
        mut publish: impl FnMut() -> T,
    ) -> Option<T> {
        let documents = self
            .sources
            .iter()
            .map(|image| {
                Some((
                    image.admission.current_saved_source_path(store).ok()?,
                    image.source.as_bytes(),
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let mut result = None;
        store
            .with_current_saved_source_inputs(&documents, paths, &mut || result = Some(publish()))
            .ok()?;
        result
    }

    /// Reborrow only original provider selections and exact saved images.
    /// Missing/changed materialisation never supplies a replacement image.
    pub fn retained_sources(
        &mut self,
        store: &dyn vfs::SourceStore,
        roots: &[PathBuf],
    ) -> Vec<(PathBuf, String)> {
        self.sources.retain(|image| {
            image.admission.check_current(store).is_ok()
                && image.admission.path().is_some_and(|path| {
                    tcl_spectcl::discovery::is_workspace_studio_source(path, roots)
                        && store
                            .read(path)
                            .is_ok_and(|bytes| bytes == image.source.as_bytes())
                })
        });
        self.sources
            .iter()
            .filter_map(|image| {
                Some((
                    image.admission.path()?.to_path_buf(),
                    image.source.to_string(),
                ))
            })
            .collect()
    }

    /// Run the callback while the Studio admissions and saved images are current.
    ///
    /// # Errors
    /// Returns the admission or saved-source refusal from the selected provider.
    pub fn with_current_saved_sources<T>(
        &self,
        store: &dyn vfs::SourceStore,
        publish: impl FnMut() -> T,
    ) -> Result<T, DocumentPathUnavailable> {
        let sources = self
            .sources
            .iter()
            .map(|image| (image.admission.as_ref(), image.source.as_bytes()))
            .collect::<Vec<_>>();
        DocumentPathAdmission::with_current_saved_sources(&sources, store, publish)
    }
}

struct StudioSourceConfirmation {
    lease: StudioSourceLease,
    uri: Uri,
    revision: Option<u32>,
    retired: bool,
}

type StudioSourceReply = (serde_json::Value, Option<StudioSourceConfirmation>);

/// A request outcome that can be acknowledged after the host settles the reload.
pub struct StudioSourceOutcome {
    reply: serde_json::Value,
    confirmation: Option<StudioSourceConfirmation>,
}

async fn acquire_studio_source(
    sources: &Mutex<StudioSources>,
    store: &dyn vfs::SourceStore,
    discovery: impl Future<Output = tcl_spectcl::DiscoveryOptions>,
    uri: Uri,
) -> Result<StudioSourceReply, DocumentPathUnavailable> {
    let admission = Arc::new(DocumentPathAdmission::capture(&uri, store)?);
    let options = discovery.await;
    if !admission.path().is_some_and(|path| {
        tcl_spectcl::discovery::is_workspace_studio_source(path, &options.workspace_roots)
    }) {
        return Ok((serde_json::json!({"accepted": false}), None));
    }
    let mut sources = sources.lock().await;
    let mut confirmation = None;
    let reply = DocumentPathAdmission::with_current(&[admission.as_ref()], store, || {
        sources.acquire(Arc::clone(&admission)).map_or_else(
            || serde_json::json!({"accepted": false}),
            |lease| {
                confirmation = Some(StudioSourceConfirmation {
                    lease,
                    uri: uri.clone(),
                    revision: None,
                    retired: false,
                });
                serde_json::json!({"accepted": true, "lease": lease})
            },
        )
    })?;
    Ok((reply, confirmation))
}

async fn publish_studio_source(
    sources: &Mutex<StudioSources>,
    store: &Arc<dyn vfs::SourceStore>,
    uri: Uri,
    lease: StudioSourceLease,
    revision: u32,
    source: String,
) -> Result<StudioSourceReply, DocumentPathUnavailable> {
    let admission = {
        let sources = sources.lock().await;
        let Some(row) = sources.selected(lease, &uri) else {
            return Ok((serde_json::json!({"accepted": false}), None));
        };
        Arc::clone(&row.admission)
    };
    let Some(path) = admission.path().map(Path::to_path_buf) else {
        return Ok((serde_json::json!({"accepted": false}), None));
    };
    let read_store = Arc::clone(store);
    let expected = source.clone();
    let matches = rt::spawn_blocking(move || {
        read_store
            .read(&path)
            .is_ok_and(|bytes| bytes == expected.as_bytes())
    })
    .await
    .unwrap_or(false);
    if !matches {
        return Ok((serde_json::json!({"accepted": false}), None));
    }
    let mut sources = sources.lock().await;
    let mut source = Some(source);
    let accepted =
        DocumentPathAdmission::with_current(&[admission.as_ref()], store.as_ref(), || {
            source
                .take()
                .is_some_and(|source| sources.publish(lease, &uri, revision, source))
        })?;
    let confirmation = accepted.then_some(StudioSourceConfirmation {
        lease,
        uri,
        revision: Some(revision),
        retired: false,
    });
    Ok((serde_json::json!({"accepted": accepted}), confirmation))
}

/// Apply one Studio request, resolving discovery only after an acquire
/// admits its path. A malformed request returns `Ok(None)`.
///
/// # Errors
/// Returns the document-path refusal from the selected provider.
pub async fn apply_studio_source_request(
    sources: &Mutex<StudioSources>,
    store: &Arc<dyn vfs::SourceStore>,
    arguments: &[serde_json::Value],
    discovery: impl Future<Output = tcl_spectcl::DiscoveryOptions>,
) -> Result<Option<StudioSourceOutcome>, DocumentPathUnavailable> {
    let Some(request): Option<StudioSourceRequest> = arguments
        .first()
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .filter(|_| arguments.len() == 1)
    else {
        return Ok(None);
    };
    let (reply, confirmation) = match request {
        StudioSourceRequest::Acquire { uri } => {
            acquire_studio_source(sources, store.as_ref(), discovery, uri).await?
        }
        StudioSourceRequest::Publish {
            uri,
            lease,
            revision,
            source,
        } => publish_studio_source(sources, store, uri, lease, revision, source).await?,
        StudioSourceRequest::Retire { uri, lease } => {
            let accepted = sources.lock().await.retire(lease, &uri);
            (
                serde_json::json!({"accepted": accepted}),
                accepted.then_some(StudioSourceConfirmation {
                    lease,
                    uri,
                    revision: None,
                    retired: true,
                }),
            )
        }
    };
    Ok(Some(StudioSourceOutcome {
        reply,
        confirmation,
    }))
}

impl StudioSourceOutcome {
    /// Whether the requested change was accepted for publication.
    #[must_use]
    pub fn accepted(&self) -> bool {
        self.reply
            .get("accepted")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
    }

    /// Confirm the original lease and provider image after reload settlement.
    ///
    /// # Errors
    /// Returns a path or saved-source refusal from the selected provider.
    pub async fn confirmed_reply(
        self,
        sources: &Mutex<StudioSources>,
        store: &dyn vfs::SourceStore,
    ) -> Result<serde_json::Value, DocumentPathUnavailable> {
        let Self {
            reply,
            confirmation,
        } = self;
        if let Some(confirmation) = confirmation {
            let sources = sources.lock().await;
            if confirmation.retired {
                return Ok(
                    if sources.retirement_is_published(confirmation.lease, &confirmation.uri) {
                        reply
                    } else {
                        serde_json::json!({"accepted": false})
                    },
                );
            }
            let Some(row) = sources.selected(confirmation.lease, &confirmation.uri) else {
                return Ok(serde_json::json!({"accepted": false}));
            };
            if sources.has_unpublished_changes()
                || confirmation.revision.is_some_and(|revision| {
                    row.revision != revision
                        || !sources.published_revision(confirmation.lease, revision)
                })
            {
                return Ok(serde_json::json!({"accepted": false}));
            }
            let reply = if confirmation.revision.is_some() {
                let Some(source) = row.source.as_ref() else {
                    return Ok(serde_json::json!({"accepted": false}));
                };
                DocumentPathAdmission::with_current_saved_sources(
                    &[(row.admission.as_ref(), source.as_bytes())],
                    store,
                    || reply.clone(),
                )?
            } else {
                DocumentPathAdmission::with_current(&[row.admission.as_ref()], store, || {
                    reply.clone()
                })?
            };
            return Ok(reply);
        }
        Ok(reply)
    }
}
