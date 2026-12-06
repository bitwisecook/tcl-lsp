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

//! The authoritative report, together with the live index contribution it published.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tcl_lsp_core::workspace_index::{
    DiskIndexSeed,
    persistence::{self, DiagnosticIndexSnapshot, IndexCache, IndexReader},
};
use tower_lsp_server::ls_types::Diagnostic;

use crate::{DiagInputs, DiagJob, FreshSeedInputs, Uri, WorkspaceScanReadiness, vfs::SourceStore};

use super::discovery::{Dependencies, DiscoveryStore};
use super::writer::{Job, PendingArtifact, Target, Writer};
use super::{ScanCache, fingerprint};

const MAX_SNAPSHOTS: usize = 4;
const MAX_REPORT_BYTES: usize = 8 * 1024 * 1024;
pub(crate) const STARTUP_WAIT: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub(crate) struct Access {
    ready: Arc<WorkspaceScanReadiness>,
    active: Arc<tokio::sync::Mutex<Option<Arc<ScanCache>>>>,
    permission: Arc<tokio::sync::Mutex<Option<Arc<std::sync::atomic::AtomicBool>>>>,
    roots: Vec<String>,
    writer: Writer,
}

impl Access {
    pub(crate) async fn for_document(server: &crate::Backend, uri: &Uri) -> Option<Self> {
        if persistence::disabled()
            || (server.workspace_scan_ready.is_complete()
                && server.index_write_permission().await.is_none())
        {
            return None;
        }
        let roots: Vec<_> = server
            .workspace_folder_urls()
            .await
            .into_iter()
            .filter(|root| root.to_file_path().is_some())
            .map(|root| root.as_str().to_owned())
            .collect();
        if uri
            .to_file_path()?
            .extension()
            .is_some_and(|ext| ext == "tclspec")
            || !roots
                .iter()
                .any(|root| crate::uri_under_folder(uri.as_str(), root))
        {
            return None;
        }
        Some(Self {
            ready: Arc::clone(&server.workspace_scan_ready),
            active: Arc::clone(&server.workspace_index_cache),
            permission: Arc::clone(&server.workspace_scan_persist_index),
            roots,
            writer: server.workspace_cache_refresh.writer.clone(),
        })
    }

    pub(crate) async fn has_report(&self, uri: &Uri, text: &str) -> bool {
        self.allowed().await
            && self
                .read(uri, persistence::digest(text.as_bytes()))
                .await
                .is_some()
    }

    pub(crate) async fn wait_for_open_inputs(&self, server: &crate::Backend) {
        if self.ready.started.is_raised() {
            return;
        }
        let editor = server.policy_layers.lock().await.editor.clone();
        let primary = self.roots.first().and_then(|root| root.parse::<Uri>().ok());
        let store = Arc::clone(&server.store);
        let expected = crate::rt::spawn_blocking(move || {
            use crate::{config_ini, core_tcl_install, read_ini_layer};
            let project = read_ini_layer(
                store.as_ref(),
                primary
                    .as_ref()
                    .and_then(Uri::to_file_path)
                    .map(|path| core_tcl_install::project_config_path(&path)),
                config_ini::Layer::Project,
            );
            project
                .pointer(crate::PERSIST_INDEX_SETTING)
                .or_else(|| editor.pointer(crate::PERSIST_INDEX_SETTING))
                .map_or_else(
                    || {
                        let user = read_ini_layer(
                            store.as_ref(),
                            core_tcl_install::user_config_path(),
                            config_ini::Layer::Global,
                        );
                        user.pointer(crate::PERSIST_INDEX_SETTING)
                            .and_then(serde_json::Value::as_bool)
                            == Some(true)
                    },
                    |setting| setting.as_bool() == Some(true),
                )
        })
        .await
        .unwrap_or(false);
        // This is a startup hint only. The resolved session permit (including
        // all project vetoes) is required before reading or writing a cache.
        if expected || self.allowed().await {
            let _ = crate::rt::timeout(STARTUP_WAIT, self.ready.wait_started()).await;
        }
    }

    async fn allowed(&self) -> bool {
        self.permission
            .lock()
            .await
            .as_ref()
            .is_some_and(|permission| permission.load(std::sync::atomic::Ordering::Acquire))
    }

    async fn read(&self, uri: &Uri, text: u128) -> Option<Candidates> {
        let roots = self.roots.clone();
        let key = artifact_key(uri);
        crate::rt::spawn_blocking(move || {
            let path = IndexCache::workspace_path(roots.iter().map(String::as_str))?;
            let reader = IndexReader::open(&path).ok()?;
            let epoch = reader.epoch().ok()?;
            let reports = decode(&reader.artifact(key)?)?;
            reports
                .iter()
                .any(|report| report.text == text)
                .then_some(Candidates {
                    reports: Arc::new(reports),
                    epoch,
                })
        })
        .await
        .ok()
        .flatten()
    }

    pub(crate) async fn prepare(
        &self,
        inputs: &DiagInputs,
        uri: &Uri,
        job: &DiagJob,
    ) -> Option<Run> {
        let crate::DiagCurrency::Open(revision) = job.currency else {
            return None;
        };
        // A typing burst never needs a disk proof. Open buffers already read
        // at didOpen can restore or save. An edited revision becomes eligible
        // when the editor saves it, and the writer still verifies its bytes.
        if job.decode_report.is_none()
            && inputs
                .diag_slots
                .lock()
                .await
                .get(uri)
                .and_then(|slot| slot.saved_revision)
                != Some(revision)
        {
            return None;
        }
        let allowed = self.allowed().await;
        if !allowed {
            return None;
        }
        let path = uri.to_file_path()?.into_owned();
        let text = persistence::digest(job.text.as_bytes());
        let candidates = if allowed && job.decode_report.is_some() {
            self.read(uri, text).await
        } else {
            None
        };
        if !self.ready.is_complete() && candidates.is_some() {
            let _ = crate::rt::timeout(STARTUP_WAIT, self.ready.wait()).await;
        }
        if !self.ready.is_complete() {
            return None;
        }
        let cache = self.active.lock().await.clone()?;
        if !cache.is_enabled() || !cache.covers(uri) {
            return None;
        }
        let candidates = candidates
            .filter(|saved| !cache.rebuild && cache.target.observed_epoch() == Some(saved.epoch));
        let epoch = cache.target.observed_epoch();
        let document_only = candidates.as_ref().is_some_and(|saved| {
            saved
                .reports
                .iter()
                .filter(|row| row.text == text)
                .all(|row| !row.workspace)
        });
        let mut context = Context::capture(inputs, job, &cache, document_only).await?;
        if document_only
            && let Some(saved) = &candidates
            && !saved
                .reports
                .iter()
                .any(|row| row.text == text && context.inputs.key(false) == Some(row.context))
        {
            context = Context::capture(inputs, job, &cache, false).await?;
        }
        if let Some(saved) = &candidates
            && saved.needs_call_site_evidence(&context, text).await
        {
            let handles = crate::EvidenceHandles::from_inputs(inputs);
            let changed = crate::sync_cross_file_evidence(&handles).await.changed;
            crate::reschedule_peers(&inputs.diag_slots, uri, changed).await;
            context = Context::capture(inputs, job, &cache, false).await?;
        }
        Some(Run {
            cache,
            path,
            text,
            context,
            candidates,
            epoch,
            workspace_required: false,
        })
    }
}

pub(crate) async fn diagnostic_passes_are_hook_free(
    ctx: &crate::SalsaAnalysisCtx<'_>,
    project: Option<tcl_lsp_db::Project>,
) -> bool {
    let Some(file) = ctx.file else { return false };
    let config = ctx.config;
    let snapshot = ctx.db.snapshot("diagnostic cache hook evidence").await;
    crate::rt::spawn_blocking(move || {
        crate::with_pack_hooks(|| {
            salsa::Cancelled::catch(|| {
                tcl_lsp_db::diagnostic_passes_are_hook_free(&*snapshot, file, config, project)
            })
            .unwrap_or(false)
        })
    })
    .await
    .unwrap_or(false)
}

fn artifact_key(uri: &Uri) -> u128 {
    diagnostic_key(uri.as_str())
}

fn diagnostic_key(uri: &str) -> u128 {
    fingerprint(&("TCL-DIAGNOSTICS-2", uri))
}

fn open_seed_key(uri: &str) -> u128 {
    fingerprint(&("TCL-OPEN-SEED-2", uri))
}

pub(super) fn document_artifact_keys(uri: &str) -> [u128; 2] {
    [diagnostic_key(uri), open_seed_key(uri)]
}

pub(crate) struct OpenCache {
    writer: Writer,
    target: Arc<Target>,
    store: Arc<dyn SourceStore>,
    uri: String,
    path: PathBuf,
    key: u128,
    context: u128,
    text: u128,
    len: usize,
    dialect: String,
    epoch: Option<u64>,
    sidecars: Arc<Dependencies>,
}

#[derive(Serialize, Deserialize)]
struct OpenSeed {
    #[serde(default)]
    uri: String,
    #[serde(default)]
    dependencies: Option<Dependencies>,
    text: u128,
    context: u128,
    seed: Vec<u8>,
}

impl OpenCache {
    pub(crate) async fn new(
        access: Access,
        server: &crate::Backend,
        uri: &Uri,
        dialect: &str,
        text: &str,
        inputs: &FreshSeedInputs,
    ) -> Option<Self> {
        let permission = access.permission.lock().await.clone()?;
        if !permission.load(std::sync::atomic::Ordering::Acquire) {
            return None;
        }
        let disabled: std::collections::BTreeSet<_> = inputs.disabled.iter().collect();
        let extra: std::collections::BTreeSet<_> = inputs.extra.iter().collect();
        let context = fingerprint(&(
            dialect,
            inputs.pack_key,
            &inputs.resource,
            disabled,
            extra,
            format!("{:?}", inputs.non_ascii_mode),
            format!("{:?}", inputs.class_factories),
        ));
        let store = Arc::clone(&server.store);
        let provider = Arc::clone(&store);
        let path = uri.to_file_path()?.into_owned();
        let probe_path = path.clone();
        let roots = access.roots.clone();
        let dialect = dialect.to_owned();
        let probe_dialect = dialect.clone();
        let repair_permission = Arc::clone(&permission);
        let (database, epoch, generation, sidecars) = crate::rt::spawn_blocking(move || {
            let database = IndexCache::workspace_path(roots.iter().map(String::as_str))?;
            let generation = persistence::DropGeneration::capture_for(&database).ok()?;
            let epoch = IndexReader::open_after_crash(&database, &repair_permission)
                .ok()
                .and_then(|db| db.epoch().ok());
            let observed = DiscoveryStore::new(provider.as_ref());
            // The standalone analyser reads a native sidecar. Leave that
            // path to the live analyser until its reads can use this proof.
            if tcl_compiler::analyser::utils::find_sidecar_stubs(
                Some(&probe_path),
                &probe_dialect,
                |path| observed.read_to_string(path),
            )
            .is_some()
            {
                return None;
            }
            Some((database, epoch, generation, observed.into_dependencies()?))
        })
        .await
        .ok()
        .flatten()?;
        let target = Arc::new(
            Target::new_at_generation(database, permission, epoch, Some(generation))
                .with_source(super::CacheSource::Workspace(access.roots.clone())),
        );
        Some(Self {
            writer: access.writer,
            target,
            store,
            uri: uri.as_str().to_owned(),
            path,
            key: open_seed_key(uri.as_str()),
            context,
            text: persistence::digest(text.as_bytes()),
            len: text.len(),
            dialect,
            epoch,
            sidecars: Arc::new(sidecars),
        })
    }

    pub(crate) async fn restore(&self) -> Option<Arc<DiskIndexSeed>> {
        let epoch = self.epoch?;
        let key = self.key;
        let context = self.context;
        let text = self.text;
        let len = self.len;
        let uri = self.uri.clone();
        let path = self.path.clone();
        let database = self.target.path().to_owned();
        let store = Arc::clone(&self.store);
        let sidecars = Arc::clone(&self.sidecars);
        let seed = crate::rt::spawn_blocking(move || {
            let db = IndexReader::open(&database).ok()?;
            let bytes = db.artifact(key)?;
            if bytes.len() > MAX_REPORT_BYTES {
                return None;
            }
            let row: OpenSeed = serde_json::from_slice(&bytes).ok()?;
            if row.text != text
                || row.context != context
                || !matches_text(store.as_ref(), &path, text)
                || !sidecars.matches(store.as_ref())
                || row
                    .dependencies
                    .as_ref()
                    .is_some_and(|deps| deps != sidecars.as_ref())
            {
                return None;
            }
            let seed = persistence::decode_diagnostic_seed(&row.seed, &uri, len)?;
            (db.epoch().ok()? == epoch).then(|| Arc::new(seed))
        })
        .await
        .ok()
        .flatten()?;
        self.target.enabled().then_some(seed)
    }

    pub(crate) fn queue(
        self,
        analysis: Arc<tcl_compiler::analyser::AnalysisResult>,
        client: &crate::Client,
    ) {
        if analysis.dialect != self.dialect {
            return;
        }
        let mut job = Job::new_at_epoch(Arc::clone(&self.target), self.epoch);
        let writer = self.writer.clone();
        job.insert_artifact(
            self.key,
            PendingArtifact::Deferred(Box::new(move || {
                if !matches_text(self.store.as_ref(), &self.path, self.text)
                    || !self.sidecars.matches(self.store.as_ref())
                {
                    return None;
                }
                let row = OpenSeed {
                    uri: self.uri.clone(),
                    dependencies: Some((*self.sidecars).clone()),
                    text: self.text,
                    context: self.context,
                    seed: persistence::encode_diagnostic_seed(
                        DiskIndexSeed::from_shared_analysis(&self.uri, &analysis),
                    )?,
                };
                let encoded = serde_json::to_vec(&row).ok()?;
                (encoded.len() <= MAX_REPORT_BYTES).then_some(encoded)
            })),
        );
        writer.enqueue(job, client);
    }
}

fn matches_text(store: &dyn SourceStore, path: &Path, hash: u128) -> bool {
    store.read_source(path).is_ok_and(|(source, report)| {
        report.is_faithful() && persistence::digest(source.as_bytes()) == hash
    })
}

#[derive(Serialize, Deserialize)]
struct Report {
    #[serde(default)]
    uri: String,
    text: u128,
    context: u128,
    call_sites: u128,
    workspace: bool,
    dependencies: Dependencies,
    seed: Vec<u8>,
    diagnostics: Vec<Diagnostic>,
}

fn decode(bytes: &[u8]) -> Option<Vec<Report>> {
    if bytes.len() > MAX_REPORT_BYTES {
        return None;
    }
    let rows: Vec<Report> = serde_json::from_slice(bytes).ok()?;
    (rows.len() <= MAX_SNAPSHOTS).then_some(rows)
}

struct Candidates {
    reports: Arc<Vec<Report>>,
    epoch: u64,
}

impl Candidates {
    async fn needs_call_site_evidence(&self, context: &Context, text: u128) -> bool {
        if context.call_sites != fingerprint(&Option::<()>::None) {
            return false;
        }
        let rows = Arc::clone(&self.reports);
        let inputs = Arc::clone(&context.inputs);
        let call_sites = context.call_sites;
        crate::rt::spawn_blocking(move || {
            let mut matching = rows
                .iter()
                .filter(|row| row.text == text && inputs.key(row.workspace) == Some(row.context))
                .peekable();
            matching.peek().is_some() && matching.all(|row| row.call_sites != call_sites)
        })
        .await
        .unwrap_or(false)
    }
}

pub(crate) struct Run {
    cache: Arc<ScanCache>,
    path: PathBuf,
    text: u128,
    context: Context,
    candidates: Option<Candidates>,
    epoch: Option<u64>,
    workspace_required: bool,
}

impl Run {
    pub(crate) fn with_workspace_requirement(mut self, required: bool) -> Self {
        self.workspace_required = required;
        self
    }

    pub(crate) async fn restore(
        &mut self,
        uri: &Uri,
        text: &str,
        store: Arc<dyn SourceStore>,
    ) -> Option<(Arc<DiskIndexSeed>, Vec<Diagnostic>)> {
        let saved = self.candidates.take()?;
        let path = self.path.clone();
        let database = self.cache.target.path().to_owned();
        let current_uri = uri.as_str().to_owned();
        let text_len = text.len();
        let text_hash = self.text;
        let call_sites = self.context.call_sites;
        let context = Arc::clone(&self.context.inputs);
        crate::rt::spawn_blocking(move || {
            let report = saved.reports.iter().find(|row| {
                row.text == text_hash
                    && context.key(row.workspace) == Some(row.context)
                    && row.call_sites == call_sites
            })?;
            if !context.matches_disk(store.as_ref(), report.workspace)
                || !report.dependencies.matches(store.as_ref())
            {
                return None;
            }
            if !matches_text(store.as_ref(), &path, text_hash) {
                return None;
            }
            let seed = persistence::decode_diagnostic_seed(&report.seed, &current_uri, text_len)?;
            if IndexReader::open(&database).ok()?.epoch().ok()? != saved.epoch {
                return None;
            }
            Some((Arc::new(seed), report.diagnostics.clone()))
        })
        .await
        .ok()
        .flatten()
    }

    pub(crate) async fn is_current(&self, inputs: &DiagInputs) -> bool {
        self.cache.is_enabled() && self.context.is_current(inputs).await
    }

    pub(crate) fn matches_publication(
        &self,
        inputs: &DiagInputs,
        index: &tcl_lsp_core::workspace_index::WorkspaceIndex,
    ) -> bool {
        self.cache.is_enabled()
            && self
                .epoch
                .is_none_or(|epoch| self.cache.target.observed_epoch() == Some(epoch))
            && index.generation() == self.context.index_generation
            && inputs
                .policy_epoch_clock
                .load(std::sync::atomic::Ordering::Acquire)
                == self.context.policy_epoch
            && inputs
                .package_resolver
                .try_read()
                .is_ok_and(|resolver| resolver.revision() == self.context.resolver_revision)
            && inputs
                .db
                .try_lock()
                .is_ok_and(|db| tcl_lsp_db::database_revision(&db) == self.context.db_revision)
    }

    pub(crate) fn record_use(&self, access: &Access, client: &crate::Client) {
        let mut job = Job::new_at_epoch(Arc::clone(&self.cache.target), self.epoch);
        job.used = true;
        access.writer.enqueue(job, client);
    }

    pub(crate) fn queue(
        self,
        inputs: &DiagInputs,
        uri: &Uri,
        text: Arc<str>,
        dependencies: Dependencies,
        analysis: Arc<tcl_compiler::analyser::AnalysisResult>,
        diagnostics: Vec<Diagnostic>,
    ) {
        let Some(access) = &inputs.published_diagnostics else {
            return;
        };
        let source = Arc::clone(&inputs.store);
        let key = artifact_key(uri);
        let uri = uri.as_str().to_owned();
        let target = Arc::clone(&self.cache.target);
        let mut job = Job::new_at_epoch(Arc::clone(&target), self.epoch);
        let workspace = self.workspace_required || self.context.inputs.document_key().is_none();
        job.insert_artifact(
            key,
            PendingArtifact::update(
                self.text,
                Box::new(move |pending| {
                    let analysis_text = tcl_lexer::normalise_lone_cr(&text);
                    if !tcl_lexer::script_is_complete(&analysis_text) {
                        return None;
                    }
                    if !matches_text(source.as_ref(), &self.path, self.text) {
                        return None;
                    }
                    if !self.context.inputs.matches_disk(source.as_ref(), workspace)
                        || !dependencies.matches(source.as_ref())
                    {
                        return None;
                    }
                    let context = self.context.inputs.key(workspace)?;
                    let call_sites = self.context.call_sites;
                    let seed = persistence::encode_diagnostic_seed(
                        DiskIndexSeed::from_shared_analysis(&uri, &analysis),
                    )?;
                    let mut rows = pending
                        .and_then(decode)
                        .or_else(|| decode(&IndexReader::open(target.path()).ok()?.artifact(key)?))
                        .unwrap_or_default();
                    rows.retain(|row| {
                        row.text == self.text
                            && (row.context, row.call_sites) != (context, call_sites)
                    });
                    rows.truncate(MAX_SNAPSHOTS - 1);
                    rows.insert(
                        0,
                        Report {
                            uri,
                            text: self.text,
                            context,
                            call_sites,
                            workspace,
                            dependencies,
                            seed,
                            diagnostics,
                        },
                    );
                    let encoded = serde_json::to_vec(&rows).ok()?;
                    (encoded.len() <= MAX_REPORT_BYTES).then_some(encoded)
                }),
            ),
        );
        access.writer.enqueue(job, &inputs.client);
    }
}

struct Context {
    inputs: Arc<DiskInputs>,
    call_sites: u128,
    index_generation: u64,
    resolver_revision: u64,
    db_revision: salsa::Revision,
    policy_epoch: u64,
}

type Sources = BTreeMap<String, (String, u128)>;

struct DiskInputs {
    own_sidecars: Dependencies,
    workspace: Option<WorkspaceInputs>,
    document_only_valid: bool,
    semantic_key: u128,
    policy_key: u128,
}

struct WorkspaceInputs {
    sidecars: Dependencies,
    sources: Sources,
    index: DiagnosticIndexSnapshot,
    resolver: crate::PackageResolver,
    fingerprint: OnceLock<Option<u128>>,
}

impl DiskInputs {
    fn document_key(&self) -> Option<u128> {
        self.document_only_valid.then(|| {
            fingerprint(&(
                "document",
                self.policy_key,
                self.semantic_key,
                fingerprint(&self.own_sidecars),
            ))
        })
    }

    fn key(&self, workspace: bool) -> Option<u128> {
        if !workspace {
            return self.document_key();
        }
        let workspace = self.workspace.as_ref()?;
        *workspace.fingerprint.get_or_init(|| {
            let key = (
                self.policy_key,
                self.semantic_key,
                fingerprint(&self.own_sidecars),
                fingerprint(&workspace.sources),
                workspace.index.fingerprint()?,
                persistence::digest(&workspace.resolver.diagnostic_inputs()?),
                fingerprint(&workspace.sidecars),
            );
            Some(fingerprint(&key))
        })
    }

    fn matches_disk(&self, store: &dyn SourceStore, workspace: bool) -> bool {
        self.own_sidecars.matches(store)
            && (!workspace
                || self
                    .workspace
                    .as_ref()
                    .is_some_and(|workspace| workspace.matches_disk(store)))
    }
}

impl WorkspaceInputs {
    fn matches_disk(&self, store: &dyn SourceStore) -> bool {
        self.sidecars.matches(store)
            && self.sources.iter().all(|(path, (_, expected))| {
                store
                    .read_source(Path::new(path))
                    .is_ok_and(|(source, report)| {
                        report.is_faithful()
                            && persistence::digest(tcl_lexer::normalise_lone_cr(&source).as_bytes())
                                == *expected
                    })
            })
    }
}

impl Context {
    #[expect(
        clippy::too_many_lines,
        reason = "enumerates the inputs covered by one diagnostic proof"
    )]
    async fn capture(
        inputs: &DiagInputs,
        job: &DiagJob,
        cache: &ScanCache,
        document_only: bool,
    ) -> Option<Self> {
        let policy_epoch = inputs.policy_epoch;
        let index = inputs.workspace_index.read().await;
        let index_generation = index.generation();
        let index_snapshot = (!document_only).then(|| index.diagnostic_index_snapshot());
        drop(index);
        let (resolver, resolver_revision) = {
            let resolver = inputs.package_resolver.read().await;
            (
                (!document_only).then(|| resolver.clone()),
                resolver.revision(),
            )
        };
        let project = if document_only {
            None
        } else {
            *inputs.db_project.lock().await
        };
        let snapshot = inputs.db.snapshot("diagnostic cache inputs").await;
        let file = job.file?;
        let config = job.config;
        let overlay = config.spec_pack_key(&*snapshot);
        if cache.analysis.pack_key != overlay {
            return None;
        }
        let db_revision = tcl_lsp_db::database_revision(&snapshot);
        let provider = inputs.store.clone();
        let cross_file = inputs.toggles.xc.cross_file_resolution;
        let policy_key = fingerprint(&(
            (
                &inputs.policy_layers.global,
                &inputs.policy_layers.editor,
                &inputs.policy_layers.project,
            ),
            inputs.style_line_length,
            inputs.toggles.xc.xc_diagnostics,
            inputs.toggles.xc.cross_file_resolution,
            &inputs.entry_points,
            inputs
                .folder_root
                .as_ref()
                .map_or(Some(""), |path| path.to_str())?,
            &job.language_id,
            format!(
                "{:?}",
                job.decode_report.filter(|report| !report.is_faithful())
            ),
            cache.context,
        ));
        let (disk_inputs, call_sites) = crate::rt::spawn_blocking(move || {
            let db = &*snapshot;
            // Hash the *admitted Salsa sources*, including live edits, rather than
            // treating a directory listing or the target's text as the project.
            let files = project.map_or(&[] as &[tcl_lsp_db::SourceFile], |project| {
                project.files(db).as_slice()
            });
            let mut sources = BTreeMap::new();
            for source in files.iter().copied().filter(|source| *source != file) {
                let path = source.path(db).as_ref()?;
                sources.insert(
                    path.to_owned(),
                    (
                        source.dialect(db).to_owned(),
                        persistence::digest(source.text(db).as_bytes()),
                    ),
                );
            }
            let classes = file
                .workspace_class_defs(db)
                .as_deref()
                .map_or(Some(0), persistence::diagnostic_class_fingerprint)?;
            let semantic_key = fingerprint(&(
                config.spec_pack_key(db),
                config.disabled_diagnostics(db),
                format!("{:?}", config.non_ascii_mode(db)),
                config.extra_commands(db),
                config.generic_variable_patterns(db),
                config.bigip_version(db),
                config.targets(db),
                config.package_provides(db),
                format!("{:?}", file.workspace_class_factories(db)),
                format!("{:?}", file.workspace_subclass_methods(db)),
                classes,
            ));
            let call_sites = fingerprint(&file.external_call_sites(db).as_deref());
            let own_path = file.path(db).as_ref()?.clone();
            let own_dialect = file.dialect(db).clone();
            let document_only_valid = !cross_file
                && file.external_call_sites(db).is_none()
                && file.workspace_class_factories(db).is_none()
                && file.workspace_subclass_methods(db).is_none()
                && file.workspace_class_defs(db).is_none();
            drop(snapshot);
            let own = DiscoveryStore::new(provider.as_ref());
            tcl_compiler::analyser::utils::find_sidecar_stubs(
                Some(Path::new(&own_path)),
                &own_dialect,
                |path| own.read_to_string(path),
            );
            let own_sidecars = own.into_dependencies()?;
            let recording = DiscoveryStore::new(provider.as_ref());
            let mut sidecar_reads = BTreeMap::new();
            for (path, (dialect, _)) in &sources {
                tcl_compiler::analyser::utils::find_sidecar_stubs(
                    Some(Path::new(path)),
                    dialect,
                    |path| {
                        sidecar_reads
                            .entry(path.to_owned())
                            .or_insert_with(|| {
                                recording.read_to_string(path).map_err(|error| error.kind())
                            })
                            .as_ref()
                            .cloned()
                            .map_err(|error| std::io::Error::from(*error))
                    },
                );
            }
            let sidecars = recording.into_dependencies()?;
            let workspace = index_snapshot
                .zip(resolver)
                .map(|(index, resolver)| WorkspaceInputs {
                    sidecars,
                    sources,
                    index,
                    resolver,
                    fingerprint: OnceLock::new(),
                });
            Some((
                DiskInputs {
                    own_sidecars,
                    workspace,
                    document_only_valid,
                    semantic_key,
                    policy_key,
                },
                call_sites,
            ))
        })
        .await
        .ok()
        .flatten()?;
        let context = Self {
            inputs: Arc::new(disk_inputs),
            call_sites,
            index_generation,
            resolver_revision,
            db_revision,
            policy_epoch,
        };
        context.is_current(inputs).await.then_some(context)
    }

    async fn is_current(&self, inputs: &DiagInputs) -> bool {
        inputs.workspace_index.read().await.generation() == self.index_generation
            && inputs.package_resolver.read().await.revision() == self.resolver_revision
            && tcl_lsp_db::database_revision(&*inputs.db.lock().await) == self.db_revision
            && inputs
                .policy_epoch_clock
                .load(std::sync::atomic::Ordering::Acquire)
                == self.policy_epoch
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_sidecar_created_after_capture_invalidates_the_open_seed() {
        let root = std::env::temp_dir().join(format!(
            "tcl-open-seed-sidecar-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let database = root.join("workspace.redb");
        let path = root.join("project").join("main.tcl");
        let uri = crate::canonical_file_uri(&path).unwrap().to_string();
        let source = "proc greeting {} {puts hello}";
        let store = Arc::new(crate::vfs::MemoryStore::new());
        store.upsert(&path, source.as_bytes());
        let recorded = DiscoveryStore::new(store.as_ref());
        let dialect = "tcl8.6";
        assert!(
            tcl_compiler::analyser::utils::find_sidecar_stubs(Some(&path), dialect, |path| {
                recorded.read_to_string(path)
            })
            .is_none()
        );
        let sidecars = recorded.into_dependencies().unwrap();
        let db = IndexCache::open(&database).unwrap();
        let epoch = Some(db.epoch());
        let key = 7;
        let context = 11;
        let text = persistence::digest(source.as_bytes());
        let analysis = tcl_compiler::analyser::Analyser::new().analyse(source, dialect);
        let seed = persistence::encode_diagnostic_seed(DiskIndexSeed::from_shared_analysis(
            &uri, &analysis,
        ))
        .unwrap();
        let row = OpenSeed {
            uri: uri.clone(),
            dependencies: Some(sidecars.clone()),
            text,
            context,
            seed,
        };
        assert!(
            db.try_write_artifact(key, &serde_json::to_vec(&row).unwrap(), || true)
                .unwrap()
        );
        drop(db);
        let cache = OpenCache {
            writer: Writer::default(),
            target: Arc::new(Target::new(database, Arc::new(true.into()), epoch)),
            store: Arc::clone(&store) as Arc<dyn SourceStore>,
            uri,
            path: path.clone(),
            key,
            context,
            text,
            len: source.len(),
            dialect: dialect.to_owned(),
            epoch,
            sidecars: Arc::new(sidecars),
        };
        store.upsert(
            path.with_file_name("tcl8.6.tcl.stubs"),
            b"proc other {} {}\n",
        );
        assert!(cache.restore().await.is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
