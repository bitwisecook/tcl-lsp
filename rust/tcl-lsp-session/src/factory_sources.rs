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

//! Current workspace source census for conditional class and method advice.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ls_types::Uri;
use salsa::plumbing::AsId as _;
use tcl_binding::registry_invocation::source_structure::OriginalProjectFactoryHeaders;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lsp_db::{AnalyserConfig, Project, SourceFile};
use tcl_model::class_factories::ClassFactoryIndex;

use crate::db_state::{DatabaseRevision, DbState};
use crate::workspace_state::WorkspaceState;

/// Bound the workspace and proposal class-factory convergence loops.
///
/// Each round can discover a metaclass used by another source. The limit
/// leaves space for real metaclass chains while bounding oscillation in
/// incomplete or inconsistent source.
pub const CLASS_FACTORY_SYNC_ROUNDS: usize = 16;

/// Tracked inputs for a caller and its complete project source census.
pub struct FactoryHoverSources {
    file: SourceFile,
    project: Project,
    config: AnalyserConfig,
    sources: Vec<(Uri, SourceFile, Arc<str>)>,
}

impl FactoryHoverSources {
    /// Sources to admit before computing advice for the caller.
    pub fn sources(&self) -> impl ExactSizeIterator<Item = (&Uri, &Arc<str>)> {
        self.sources.iter().map(|(uri, _, source)| (uri, source))
    }
}

/// Source and analysis inputs for conditional class and method advice.
pub struct FactoryHoverAnalysis {
    /// Text of the caller that passed project membership and currency checks.
    pub source: Arc<str>,
    /// Analysis of the current caller under the resolved project config.
    pub analysis: Arc<AnalysisResult>,
    /// Caller identity within the factory header census.
    pub caller_document: u64,
    /// Original factory headers from each project member.
    pub headers: Arc<Vec<(u64, OriginalProjectFactoryHeaders)>>,
    /// Database currency receipt for the final publication transaction.
    pub revision: DatabaseRevision,
}

impl DbState {
    /// Clone the class-factory inputs used by this tracked document for an
    /// independent analysis worker. Acquire the database before its file map.
    pub async fn class_factories_for(&self, uri: &Uri) -> Option<Arc<ClassFactoryIndex>> {
        let db = self.db.lock().await;
        let files = self.db_files.lock().await;
        files.get(uri)?.workspace_class_factories(&*db).clone()
    }

    /// Whether a tracked caller names workspace factory metadata.
    pub async fn has_workspace_factory_inputs(&self, uri: &Uri) -> bool {
        let db = self.db.lock().await;
        let files = self.db_files.lock().await;
        files.get(uri).is_some_and(|file| {
            file.workspace_class_factories(&*db)
                .as_ref()
                .is_some_and(|map| !map.is_empty())
        })
    }

    /// Capture the sources that must be admitted before offering factory hover.
    pub async fn conditional_factory_sources(
        &self,
        uri: &Uri,
        text: &str,
        dialect: &str,
    ) -> Option<FactoryHoverSources> {
        let config = self.resolved_db_config(uri).await;
        let db = self.db.lock().await;
        let files = self.db_files.lock().await;
        let project = *self.db_project.lock().await.as_ref()?;
        let file = *files.get(uri)?;
        if file.text(&*db).as_str() != text || file.dialect(&*db) != dialect {
            return None;
        }
        if file
            .workspace_class_factories(&*db)
            .as_ref()
            .is_none_or(|map| map.is_empty())
        {
            return None;
        }
        let mut owners = HashMap::new();
        for (member_uri, &member) in files.iter() {
            if owners.insert(member, member_uri).is_some() {
                return None;
            }
        }
        let mut seen = HashSet::new();
        let mut sources = Vec::new();
        for &member in project.files(&*db) {
            if seen.insert(member) {
                let member_uri = owners.get(&member)?;
                sources.push((
                    Uri::clone(member_uri),
                    member,
                    Arc::<str>::from(member.text(&*db).as_str()),
                ));
            }
        }
        if !seen.contains(&file) {
            return None;
        }
        Some(FactoryHoverSources {
            file,
            project,
            config,
            sources,
        })
    }

    /// Recheck the census and read the caller and headers from one snapshot.
    pub async fn analyse_current_factory_sources(
        &self,
        captured: FactoryHoverSources,
    ) -> Option<FactoryHoverAnalysis> {
        let FactoryHoverSources {
            file,
            project,
            config,
            sources,
        } = captured;
        let source = sources
            .iter()
            .find(|(_, member, _)| *member == file)
            .map(|(_, _, source)| Arc::clone(source))?;
        let (snapshot, revision) = {
            let db = self.db.lock().await;
            let files = self.db_files.lock().await;
            let current_project = self.db_project.lock().await;
            if *current_project != Some(project) {
                return None;
            }
            let members: HashSet<_> = project.files(&*db).iter().copied().collect();
            if members.len() != sources.len()
                || sources.iter().any(|(member_uri, member, source)| {
                    files.get(member_uri) != Some(member)
                        || !members.contains(member)
                        || member.text(&*db) != source.as_ref()
                })
            {
                return None;
            }
            let revision = DatabaseRevision::capture(&db);
            let snapshot = self
                .db
                .snapshot_from(&db, "conditional_foreign_factory_source_hover")?;
            (snapshot, revision)
        };
        crate::rt::spawn_blocking(move || {
            salsa::Cancelled::catch(|| {
                let headers =
                    tcl_lsp_db::project_factory_header_census_for_inputs(&*snapshot, project)?;
                let analysis = tcl_lsp_db::file_analysis_incremental(&*snapshot, file, config);
                Some(FactoryHoverAnalysis {
                    source,
                    analysis,
                    caller_document: file.as_id().as_bits(),
                    headers,
                    revision,
                })
            })
            .ok()
            .flatten()
        })
        .await
        .ok()
        .flatten()
    }
}

impl WorkspaceState {
    /// Capture the workspace factory index for a fresh analysis, including
    /// pending and untitled documents that lack their own tracked file.
    pub async fn published_class_factories_for_fresh_analysis(
        &self,
        database: &DbState,
    ) -> (u64, Option<Arc<ClassFactoryIndex>>) {
        let generation = self.class_factory_generation.read().await;
        let db = database.db.lock().await;
        let files = database.db_files.lock().await;
        (
            *generation,
            crate::source_inputs::published_class_factories(&db, files.values().copied()),
        )
    }
}
