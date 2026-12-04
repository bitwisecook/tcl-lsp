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

//! Read-only method resolution over the workspace's retained inventories.

use tcl_binding::command_binding::{OriginalCommandLookup, OriginalCommandPublication};
use tcl_binding::declarations::{ClassDef, ProcDef};
use tcl_binding::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_core_types::ByteCommandSlot;
use tcl_ide_names::method_symbol::MethodWorkspace;
use tcl_lexer::{LexerConfig, SourceImage};
use tcl_syntax::naming::NamePolicyProtocol;

use super::WorkspaceIndex;

impl MethodWorkspace for WorkspaceIndex {
    fn document_source(&self, uri: &str) -> Option<(&SourceImage, LexerConfig)> {
        let context = self.diagnostic_source_context(uri)?;
        Some((context.image(), context.config()))
    }

    fn original_class_declarations(
        &self,
    ) -> impl Iterator<Item = (&str, &SourceDeclarationMetadata<ClassDef>)> {
        WorkspaceIndex::original_class_declarations(self)
    }

    fn original_procedure_declarations(
        &self,
    ) -> impl Iterator<Item = (&str, &SourceDeclarationMetadata<ProcDef>)> {
        WorkspaceIndex::original_procedure_declarations(self)
    }

    fn original_command_candidates(
        &self,
        lookup: &OriginalCommandLookup,
    ) -> Option<Vec<(&str, &OriginalCommandPublication)>> {
        WorkspaceIndex::original_command_candidates(self, lookup)
    }

    fn original_class_source_candidates(
        &self,
    ) -> impl Iterator<
        Item = (
            &str,
            &SourceDeclarationMetadata<ClassDef>,
            &ByteCommandSlot,
            NamePolicyProtocol,
        ),
    > {
        WorkspaceIndex::original_class_source_candidates(self)
    }

    fn original_procedure_source_slots(
        &self,
    ) -> impl Iterator<Item = (&ByteCommandSlot, NamePolicyProtocol)> {
        self.original_procedure_source_candidates()
            .map(|(_, _, slot, policy)| (slot, policy))
    }
}
