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

//! Readonly original expression-function selection, independent of script heads.

use std::ops::ControlFlow;

use tcl_binding::command_binding::{
    OriginalMathFunctionOccurrence, SourceCommandDefinitionKind, SourceCommandReference,
};
use tcl_binding::declarations::ProcDef;
use tcl_binding::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_diagnostics::analyser::AnalysisResult;
use tcl_lexer::{SourceImage, Span};
use tcl_registry::CommandSpec;

/// One current expression identifier and its independently selected target.
/// Missing metadata remains unknown. Fixed registrations do not acquire a
/// command slot, script-head input, wrapper availability or edit authority.
pub struct OriginalMathFunctionSelection<'a> {
    occurrence: OriginalMathFunctionOccurrence,
    procedure: Option<&'a SourceDeclarationMetadata<ProcDef>>,
    builtin: Option<&'a CommandSpec>,
}

impl<'a> OriginalMathFunctionSelection<'a> {
    /// Owned original expression identifier, topology and per-version purpose.
    #[must_use]
    pub const fn occurrence(&self) -> &OriginalMathFunctionOccurrence {
        &self.occurrence
    }

    /// Actual source-procedure reference, including a separately closed alias
    /// target. This can retain a foreign declaration without local metadata;
    /// its independent declaring document must join that exact allocation.
    #[must_use]
    pub fn proc_reference(&self) -> Option<&SourceCommandReference> {
        let reference = self.occurrence.command_reference()?;
        reference
            .linked_definition()
            .or_else(|| reference.definition())
            .filter(|definition| definition.kind() == SourceCommandDefinitionKind::Procedure)?;
        Some(reference)
    }

    /// Unique current original local declaration joined by full allocation site.
    /// Reporting maps, function spelling and namespace labels cannot supply it.
    #[must_use]
    pub const fn procedure_metadata(&self) -> Option<&'a SourceDeclarationMetadata<ProcDef>> {
        self.procedure
    }

    /// Metadata for the independently selected native/registered identity.
    /// Fixed-table functions bypass the command-wrapper availability purpose;
    /// this is documentation, without result or numeric coercion authority.
    #[must_use]
    pub const fn builtin_spec(&self) -> Option<&'a CommandSpec> {
        self.builtin
    }
}

/// Complete current original expression-function inventory. This is readonly
/// syntax/selection correspondence, not a complete runtime function roster.
/// `None` means absent source/configuration/Registry ownership, not no calls.
#[must_use]
pub fn occurrences(
    source: &str,
    analysis: &AnalysisResult,
) -> Option<Vec<OriginalMathFunctionOccurrence>> {
    let config = analysis.body_lexer_config?;
    let registry = analysis.resolved_registry()?;
    let image = SourceImage::document(source);
    analysis
        .matches_original_source_image(&image, config)
        .then_some(())?;
    let region = Span::new(0, u32::try_from(image.len()).ok()?);
    let retained = analysis.original_math_functions_in_source(&image, config, region)?;
    retained
        .iter()
        .all(|row| row.matches_source(&image, config, registry))
        .then_some(retained)
}

/// Original expression identifiers referring to an independently current
/// procedure declaration. These are readonly references: a command-word edit
/// planner must refuse incomplete coverage until a separate expression-name
/// edit owner is available. `None` means missing correspondence, not no calls.
#[must_use]
pub fn procedure_references_in(
    source: &str,
    analysis: &AnalysisResult,
    declaration_source: &str,
    declaration_analysis: &AnalysisResult,
    declaration: &SourceDeclarationMetadata<ProcDef>,
    follow_links: bool,
) -> Option<Vec<OriginalMathFunctionOccurrence>> {
    let declaring_config = declaration_analysis.body_lexer_config?;
    let declaring_image = SourceImage::document(declaration_source);
    if !declaration_analysis.matches_original_source_image(&declaring_image, declaring_config)
        || declaration.name_input().source_image() != &declaring_image
        || declaration.name_input().lexer_config() != declaring_config
        || !declaration_analysis
            .original_procedure_declarations()
            .any(|current| current == declaration)
    {
        return None;
    }
    let retained = occurrences(source, analysis)?;
    if retained.iter().any(|row| {
        row.dispatch() == tcl_registry::mathfunc::NativeMathFunctionDispatch::CommandTable
            && row.command_reference().is_none()
    }) {
        // An unresolved command-function can denote a foreign declaration;
        // filtering it out would turn missing coverage into an empty result.
        return None;
    }
    Some(
        retained
            .into_iter()
            .filter(|occurrence| {
                crate::declarations::math_function_targets_declaration_in(
                    source,
                    analysis,
                    declaration_source,
                    declaration_analysis,
                    occurrence,
                    declaration,
                    follow_links,
                )
            })
            .collect(),
    )
}

/// Exact original function identifier containing this byte offset. Equal
/// reporting spellings, command spans and independently copied inputs cannot
/// reselect a function occurrence; conflicting authentic rows abstain.
#[must_use]
pub fn at(
    source: &str,
    analysis: &AnalysisResult,
    offset: u32,
) -> Option<OriginalMathFunctionOccurrence> {
    let rows = occurrences(source, analysis)?;
    let mut matching = rows
        .into_iter()
        .filter(|row| row.span().start() <= offset && offset < row.span().end());
    let first = matching.next()?;
    matching.all(|row| row == first).then_some(first)
}

/// Select a readonly Native function target before ordinary command advice.
/// An original occurrence with missing target metadata is still terminal.
/// Advisory recorded function regions are May barriers only; they never mint
/// a target if the genuine expression producer is unavailable. Explicit lexical
/// analysis keeps its separate function advice after complete source currency.
pub fn select_at_offset<'a>(
    source: &str,
    analysis: &'a AnalysisResult,
    offset: u32,
) -> ControlFlow<Option<OriginalMathFunctionSelection<'a>>> {
    let Some(config) = analysis.body_lexer_config else {
        return ControlFlow::Break(None);
    };
    let Some(registry) = analysis.resolved_registry() else {
        return ControlFlow::Break(None);
    };
    let image = SourceImage::document(source);
    if !analysis.matches_original_source_image(&image, config) {
        return ControlFlow::Break(None);
    }
    if analysis.allows_lexical_declaration_advice() {
        return ControlFlow::Continue(());
    }
    let Some(occurrence) = at(source, analysis, offset) else {
        return if analysis.command_invocations.iter().any(|invocation| {
            invocation.is_mathfunc_call
                && invocation.range.start() <= offset
                && offset < invocation.range.end()
        }) {
            ControlFlow::Break(None)
        } else {
            ControlFlow::Continue(())
        };
    };
    let builtin = occurrence.selected_registry_spec(registry);
    let procedure = occurrence.command_reference().and_then(|reference| {
        let definition = reference
            .linked_definition()
            .or_else(|| reference.definition())?;
        if definition.kind() != SourceCommandDefinitionKind::Procedure {
            return None;
        }
        let site = &definition.allocation().site;
        let mut selected = analysis
            .original_procedure_declarations()
            .filter(|declaration| {
                declaration.declaration_site() == site
                    && declaration.name_input().source_image() == &image
                    && declaration.name_input().lexer_config() == config
            });
        let first = selected.next()?;
        selected.all(|other| other == first).then_some(first)
    });
    ControlFlow::Break(Some(OriginalMathFunctionSelection {
        occurrence,
        procedure,
        builtin,
    }))
}
