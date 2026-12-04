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
use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::registry_invocation::source_structure::OriginalProjectFactoryHeaders;
use tcl_lsp_db::{AnalyserConfig, Project, SourceFile, TclDatabase};

use crate::db_state::DbState;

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

/// Currency receipt for analysis of the tracked factory sources.
#[derive(Clone, Copy)]
pub struct FactorySourceRevision(salsa::Revision);

impl FactorySourceRevision {
    /// Check the database revision while publishing the admitted sources.
    #[must_use]
    pub fn is_current(self, db: &TclDatabase) -> bool {
        self.0 == tcl_lsp_db::database_revision(db)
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
    pub revision: FactorySourceRevision,
}

impl DbState {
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
            let revision = FactorySourceRevision(tcl_lsp_db::database_revision(&db));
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
