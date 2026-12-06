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

//! Project token facts from checked per-file document inputs.

use super::{
    AnalyserConfig, ClassHierarchy, FileTokenFacts, Project, SourceFile, TclDb, VarNameArgRoles,
    merge_project_classes, merge_project_named_instances,
    project_call_inputs::file_project_source_facts,
};
use std::collections::HashSet;
use std::sync::Arc;
use tcl_ide_tokens::semantic_tokens::NamedInstanceMap;

/// The current document's unique configuration in this project.
#[must_use]
pub fn project_token_configuration(
    db: &dyn TclDb,
    project: Project,
    file: SourceFile,
) -> Option<AnalyserConfig> {
    if !project.files(db).contains(&file) {
        return None;
    }
    let mut configurations = project
        .token_configurations(db)
        .as_ref()?
        .iter()
        .filter_map(|&(member, config)| (member == file).then_some(config));
    let first = configurations.next()?;
    configurations
        .all(|config| config == first)
        .then_some(first)
}

/// Structure-only source cards under this file's checked complete input.
/// Missing generations retain no cards and never enter deep analysis.
#[salsa::tracked(returns(clone))]
pub fn file_token_facts_for_config(
    db: &dyn TclDb,
    file: SourceFile,
    config: AnalyserConfig,
) -> Arc<FileTokenFacts> {
    checked_file_token_facts_for_config(db, file, config)
        .unwrap_or_else(|| Arc::new(FileTokenFacts::default()))
}

/// Read the checked facts, preserving an unavailable overlay or source.
#[salsa::tracked(returns(clone))]
pub fn checked_file_token_facts_for_config(
    db: &dyn TclDb,
    file: SourceFile,
    config: AnalyserConfig,
) -> Option<Arc<FileTokenFacts>> {
    Some(Arc::clone(
        &file_project_source_facts(db, file, config)?.tokens,
    ))
}

fn project_facts(db: &dyn TclDb, project: Project) -> Option<Vec<Arc<FileTokenFacts>>> {
    let mut providers = HashSet::new();
    project
        .files(db)
        .iter()
        .filter(|&&file| providers.insert(file))
        .map(|&file| {
            let config = project_token_configuration(db, project, file)?;
            checked_file_token_facts_for_config(db, file, config)
        })
        .collect()
}

/// Class source assistance merged from each member's actual input.
/// Missing mappings or unavailable source generations withdraw project cards.
#[salsa::tracked(returns(clone))]
pub fn project_class_index_for_inputs(db: &dyn TclDb, project: Project) -> Arc<ClassHierarchy> {
    merge_project_classes(project_facts(db, project).unwrap_or_default())
}

/// Source-role declarations and original formals under each checked input.
/// Caller selection remains the compiler's conditional original occurrence query.
#[salsa::tracked(returns(clone))]
pub fn project_proc_var_index_for_inputs(db: &dyn TclDb, project: Project) -> Arc<VarNameArgRoles> {
    let mut seen = HashSet::new();
    let providers = project
        .files(db)
        .iter()
        .filter(|&&file| seen.insert(file))
        .map(|&file| {
            let config = project_token_configuration(db, project, file)?;
            checked_file_source_roles_for_config(db, file, config)
        })
        .collect::<Option<Vec<_>>>();
    Arc::new(VarNameArgRoles::from_project_source_roles(
        providers
            .unwrap_or_default()
            .into_iter()
            .map(|provider| (*provider).clone())
            .collect(),
    ))
}

#[salsa::tracked(returns(clone))]
fn checked_file_source_roles_for_config(
    db: &dyn TclDb,
    file: SourceFile,
    config: AnalyserConfig,
) -> Option<Arc<tcl_binding::registry_invocation::source_structure::OriginalProjectProcedureRoles>>
{
    file_project_source_facts(db, file, config)?.roles.clone()
}

/// Conditional named-instance hints, without Native allocation or dispatch.
#[salsa::tracked(returns(clone))]
pub fn project_named_instance_index_for_inputs(
    db: &dyn TclDb,
    project: Project,
) -> Arc<NamedInstanceMap> {
    merge_project_named_instances(project_facts(db, project).unwrap_or_default())
}
