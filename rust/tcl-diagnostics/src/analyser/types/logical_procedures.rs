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

use std::sync::Arc;
use tcl_binding::command_binding::OriginalLogicalProcedureBody;
use tcl_binding::declarations::{
    LogicalSourceProcedureDeclaration, ProcDef, original_header_matches,
};
use tcl_lexer::{LexerConfig, SourceImage};

use super::AnalysisResult;

impl AnalysisResult {
    /// Same original card and captured signature, independent of reporting maps.
    pub(crate) fn logical_source_procedure_declaration_for_body(
        &self,
        body: &Arc<OriginalLogicalProcedureBody>,
    ) -> Option<&LogicalSourceProcedureDeclaration> {
        let mut declarations = self
            .logical_procedure_declarations
            .iter()
            .filter(|declaration| {
                Arc::ptr_eq(&declaration.body, body)
                    && declaration.matches_context(self)
                    && original_header_matches(body, &declaration.metadata)
            });
        let declaration = declarations.next()?;
        declarations.next().is_none().then_some(declaration)
    }

    /// Current retained Logical headers, including superseded source declarations.
    /// Equal command coordinates retain their independent original allocations.
    /// Unavailable or conflicting headers are omitted; this positive source
    /// catalogue proves no complete occupancy, installation or Native authority.
    pub fn logical_source_procedure_declarations(
        &self,
    ) -> impl Iterator<Item = &LogicalSourceProcedureDeclaration> {
        self.logical_procedure_declarations
            .iter()
            .filter(|declaration| {
                self.logical_source_procedure_declaration_for_body(&declaration.body)
                    .is_some_and(|selected| std::ptr::eq(selected, *declaration))
            })
    }

    /// Every retained selected Logical source declaration, including superseded
    /// allocations. Missing/conflicting original headers withdraw the complete
    /// result; this provides no occupancy, execution, absence or edit authority.
    #[must_use]
    pub fn checked_logical_source_procedure_declarations(
        &self,
        image: &SourceImage,
        config: LexerConfig,
    ) -> Option<Vec<&LogicalSourceProcedureDeclaration>> {
        let input = self.resolved_input.as_ref()?;
        if config != input.lexer_config()
            || !self.allows_retained_logical_declaration_advice()
            || !self.matches_original_source_image(image, config)
        {
            return None;
        }
        let cards = self
            .retained_command_realm()?
            .checked_original_logical_procedure_body_cards(input)?;
        cards
            .iter()
            .map(|body| {
                let declaration = self.logical_source_procedure_declaration_for_body(body)?;
                declaration
                    .matches_source(image, input)
                    .then_some(declaration)
            })
            .collect()
    }

    /// Current actual procedure metadata must agree with the genuine header card.
    /// Reporting names are excluded from selection and insertion.
    #[must_use]
    pub fn logical_source_procedure_declaration(
        &self,
        procedure: &ProcDef,
    ) -> Option<&LogicalSourceProcedureDeclaration> {
        self.all_procs
            .values()
            .chain(self.original_procedure_declarations().map(
                tcl_binding::signature_scan::original_name::SourceDeclarationMetadata::metadata,
            ))
            .chain(
                self.logical_source_procedure_declarations()
                    .map(LogicalSourceProcedureDeclaration::metadata),
            )
            .any(|current| std::ptr::eq(current, procedure))
            .then_some(())?;
        let mut declarations = self
            .logical_procedure_declarations
            .iter()
            .filter(|declaration| declaration.matches(self, procedure));
        let selected = declarations.next()?;
        declarations.next().is_none().then_some(selected)
    }
}
