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
//! Workspace rename of a variable by name, after its proved plan refused for
//! want of coverage.

use tcl_ide_edit::named_variable_rename::NamedVariable;

use super::{
    Backend, DocumentSourceResult, HashMap, TextEdit, Uri, core_rename_safety, lift_lsp_range,
};

impl Backend {
    /// The edits of every document that names `variable`, or why some word is
    /// in the way. The caller checks that the workspace did not move.
    pub(super) async fn named_variable_rename(
        &self,
        uri: &Uri,
        variable: &NamedVariable,
        new_name: &str,
    ) -> DocumentSourceResult<Result<HashMap<Uri, Vec<TextEdit>>, core_rename_safety::RenameRefusal>>
    {
        let refuse = |reason: &str| {
            Ok(Err(core_rename_safety::RenameRefusal {
                reason: reason.to_owned(),
                range: None,
            }))
        };
        let documents = self.original_declaration_documents(uri).await?;
        if !documents.iter().any(|(owner, _, _)| owner == uri.as_str()) {
            return refuse("cannot inspect every indexed variable consumer");
        }
        if variable.is_shared()
            && self
                .session
                .workspace
                .workspace_index
                .read()
                .await
                .source_inventory_scan_complete()
                == Some(false)
        {
            return refuse(
                "the workspace scan did not read every file, so a file it left out may use this \
                 variable",
            );
        }
        let mut variable = variable.clone();
        while documents
            .iter()
            .any(|(_, source, analysis)| variable.widen(source, analysis))
        {}
        let mut changes = HashMap::new();
        for (owner, source, analysis) in &documents {
            if !variable.is_shared() && owner != uri.as_str() {
                if variable.caller_frame_use(source, analysis).is_some() {
                    return refuse(&format!(
                        "{owner}: a procedure there may read this variable through its caller's \
                         frame"
                    ));
                }
                continue;
            }
            let edits =
                match variable.edits(source, analysis, new_name, &super::analyse_rename_source) {
                    Ok(edits) => edits,
                    Err(mut refusal) => {
                        if owner != uri.as_str() {
                            // The range is a place in another document.
                            refusal.range = None;
                            refusal.reason = format!("{owner}: {}", refusal.reason);
                        }
                        return Ok(Err(refusal));
                    }
                };
            let Ok(owner) = owner.parse::<Uri>() else {
                return refuse("cannot inspect every indexed variable consumer");
            };
            if !edits.is_empty() {
                changes.insert(
                    owner,
                    edits
                        .into_iter()
                        .map(|edit| TextEdit {
                            range: lift_lsp_range(edit.range),
                            new_text: edit.new_text,
                        })
                        .collect(),
                );
            }
        }
        Ok(Ok(changes))
    }
}
