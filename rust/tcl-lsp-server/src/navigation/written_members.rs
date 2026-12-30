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

//! Go to definition for a class member that a word names and that another
//! file declares.

use tcl_diagnostics::analyser::AnalysisResult;
use tcl_diagnostics::analyser::class_hierarchy::SourceMemberKind;
use tcl_ide_names::next_dispatch::{WrittenNext, written_next_at};
use tcl_ide_names::receiver_identity::{dispatch_at_command, workspace_dispatch_at_command};
use tcl_ide_names::written_call::{WrittenPlace, WrittenScript};
use tcl_ide_names::written_member::{WrittenMember, written_member_at};
use tcl_ide_workspace::workspace_index::{MethodAccess, WorkspaceIndex};
use tcl_model::class_members::MemberSide;
use tcl_registry::definer::DefinitionSpecialMemberKind;
use tower_lsp_server::ls_types::{Location, Uri};

use crate::Backend;
use crate::documents::DocumentSourceResult;

/// Where the member is.
enum Target {
    Method {
        class: String,
        name: String,
        side: MemberSide,
    },
    Constructor(String, tcl_lexer::Span),
}

/// What a `next` call reaches through the classes of the workspace.
fn next_target(index: &WorkspaceIndex, next: &WrittenNext) -> Option<Target> {
    if let SourceMemberKind::Special(kind) = next.member {
        return (kind == DefinitionSpecialMemberKind::Constructor && next.target.is_none())
            .then(|| index.constructor_declaration(&next.class, Some(&next.class)))
            .flatten()
            .map(|(uri, span)| Target::Constructor(uri, span));
    }
    let (SourceMemberKind::Method { side, .. } | SourceMemberKind::NativeMethod { side, .. }) =
        next.member
    else {
        return None;
    };
    let name = next.name.clone();
    let chain = match side {
        MemberSide::Instance => {
            index.method_dispatch_chain(&next.class, &name, MethodAccess::Internal)
        }
        MemberSide::ClassObject => {
            index.class_method_dispatch_chain(&next.class, &name, MethodAccess::Internal)
        }
    };
    let ancestors: Vec<&String> = chain
        .iter()
        .map(|record| &record.qualified_name)
        .skip_while(|class| **class != next.class)
        .filter(|class| **class != next.class)
        .collect();
    let class = match &next.target {
        None => ancestors.first().map(|class| (*class).clone())?,
        Some(written) => {
            let (holder, _) = tcl_syntax::naming::key_holder_and_tail(&next.class);
            [holder, "::"]
                .into_iter()
                .map(|namespace| tcl_syntax::naming::qualify(namespace, written))
                .find(|class| ancestors.contains(&class))?
        }
    };
    Some(Target::Method { class, name, side })
}

fn written_target(
    index: &WorkspaceIndex,
    source: &str,
    analysis: &AnalysisResult,
    cursor: u32,
) -> Option<Target> {
    if let Some(next) = written_next_at(source, analysis, cursor) {
        return next_target(index, &next);
    }
    let script = WrittenScript {
        source,
        registry: analysis.resolved_registry()?,
        config: analysis.body_lexer_config?,
    };
    if let WrittenPlace::Call(call) = script.place_at(cursor)?
        && call.word == 1
        && script
            .registry
            .is_manufacturer_method(call.command.texts.get(1)?)
    {
        let (class, side) = match dispatch_at_command(analysis, source, &call.command) {
            Some(target) => (target.class.qualified_name.clone(), target.side),
            None => workspace_dispatch_at_command(
                analysis,
                source,
                &call.command,
                &index.commands(script.registry),
            )?,
        };
        return (side == MemberSide::ClassObject)
            .then(|| index.constructor_declaration(&class, None))
            .flatten()
            .map(|(uri, span)| Target::Constructor(uri, span));
    }
    match written_member_at(source, analysis, cursor)? {
        WrittenMember::Method { class, name, side } => Some(Target::Method { class, name, side }),
        WrittenMember::Declared(_) => None,
    }
}

impl Backend {
    /// The declaration of the class member that the word at `cursor` names, by
    /// the classes of the whole workspace.
    pub(super) async fn written_member_definition(
        &self,
        uri: &Uri,
        source: &str,
        analysis: &AnalysisResult,
        cursor: u32,
    ) -> DocumentSourceResult<Vec<Location>> {
        let index = self.session.workspace.workspace_index.read().await;
        let target = written_target(&index, source, analysis, cursor);
        drop(index);
        match target {
            Some(Target::Method { class, name, side }) => {
                self.cross_file_method_definition(
                    uri,
                    &class,
                    &name,
                    MethodAccess::Internal,
                    side == MemberSide::ClassObject,
                )
                .await
            }
            Some(Target::Constructor(uri, span)) => {
                self.resolve_target_locations(vec![(uri, span)]).await
            }
            None => Ok(Vec::new()),
        }
    }
}
