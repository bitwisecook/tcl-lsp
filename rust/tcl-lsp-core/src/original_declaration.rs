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

//! Current readonly declaration identities and bounded editor wire locators.
//!
//! A wire locator reselects a retained identity; it cannot manufacture an
//! original operand, command installation, dispatch entry or edit capability.

use tcl_compiler::analyser::{AnalysisResult, ClassDef};
use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_compiler::signature_scan::scope::SignatureSourceCommand;
#[cfg(test)]
use tcl_ide_model::wire_session::EditorWireSession;
use tcl_lexer::{SourceImage, Span};

pub use tcl_ide_model::source_declaration::{OriginalDeclarationIdentity, OriginalDeclarationRole};

mod member_census;
mod readonly_references;
mod registry;

pub(crate) use member_census::{
    CommandRenameMember, class_relation_member, class_visibility_member, command_rename_member,
    complete_member_name_census, word_member_mentions,
};
pub use readonly_references::{
    ReadonlyReferenceCoverage, ReadonlyReferenceReport, readonly_reference_report, reference_spans,
};
pub use registry::{
    LogicalCallHostPublication, OriginalDeclarationHandle, OriginalDeclarationRegistry,
    OriginalSourceViewPublication,
};

/// One independently owned current document supplied to readonly source
/// declaration, reference and hierarchy consumers. The carrier itself grants
/// neither complete inventory coverage nor native execution authority.
#[derive(Clone, Copy)]
pub struct OriginalDeclarationDocument<'a> {
    /// Owning URI, independent of an equal complete source copy.
    pub uri: &'a str,
    /// Complete current source text for this owner.
    pub source: &'a str,
    /// Its actual original declaration and consuming lookup inventories.
    pub analysis: &'a AnalysisResult,
}

/// Checked readonly class publications and their independent current owners.
/// Non-class command publications remain occupied relation candidates.
pub struct OriginalClassInventory<'a> {
    records: Vec<&'a SourceDeclarationMetadata<ClassDef>>,
    owners: Vec<OriginalDeclarationDocument<'a>>,
    occupied: Vec<&'a SignatureSourceCommand>,
}

impl<'a> OriginalClassInventory<'a> {
    /// Retain only a complete current inventory. Duplicate document ownership
    /// or stale original headers withdraws the whole relation view.
    #[must_use]
    pub fn from_documents(documents: &[OriginalDeclarationDocument<'a>]) -> Option<Self> {
        let mut inventory = Self {
            records: Vec::new(),
            owners: Vec::new(),
            occupied: Vec::new(),
        };
        let mut uris = std::collections::HashSet::new();
        for &document in documents {
            let config = document.analysis.body_lexer_config?;
            if !uris.insert(document.uri)
                || !document
                    .analysis
                    .matches_original_source_image(&SourceImage::document(document.source), config)
            {
                return None;
            }
            for record in document.analysis.original_class_declarations() {
                OriginalDeclarationIdentity::for_class(
                    document.uri,
                    document.source,
                    document.analysis,
                    record,
                )?;
                inventory.records.push(record);
                inventory.owners.push(document);
            }
            for record in document.analysis.original_procedure_declarations() {
                OriginalDeclarationIdentity::for_procedure(
                    document.uri,
                    document.source,
                    document.analysis,
                    record,
                )?;
                inventory.occupied.push(record.name());
            }
        }
        Some(inventory)
    }

    /// Original class records; indices preserve equal-byte independent owners.
    #[must_use]
    pub fn records(&self) -> &[&'a SourceDeclarationMetadata<ClassDef>] {
        &self.records
    }

    /// Complete current document owning this class record.
    #[must_use]
    pub fn owner(&self, index: usize) -> Option<OriginalDeclarationDocument<'a>> {
        self.owners.get(index).copied()
    }

    /// Other exact command publications which can block a class relation.
    #[must_use]
    pub fn occupied_non_classes(&self) -> &[&'a SignatureSourceCommand] {
        &self.occupied
    }
}

/// Issue one current readonly identity from the canonical member owner.
#[must_use]
pub fn member_candidate_identity(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
    candidate: &crate::method_symbol::OriginalMethodCandidate,
) -> Option<OriginalDeclarationIdentity> {
    if !candidate.uri().is_empty() && candidate.uri() != uri {
        return None;
    }
    if let Some(object) = candidate.own_object() {
        return OriginalDeclarationIdentity::for_object_method(
            uri,
            source,
            analysis,
            object,
            candidate.method(),
        );
    }
    OriginalDeclarationIdentity::for_method(
        uri,
        source,
        analysis,
        candidate.declaring_class_in(source, analysis)?,
        candidate.method(),
    )
}
/// Byte-offset adapter for the same current readonly cursor selection.
/// Offsets are source geometry and supply no naming or dispatch authority.
pub fn select_at_offset(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
    offset: u32,
) -> std::ops::ControlFlow<Option<OriginalDeclarationIdentity>> {
    if source.get(..offset as usize).is_none() {
        return std::ops::ControlFlow::Break(None);
    }
    let position = tcl_lexer::LineIndex::new(source).position_at_utf16(offset, source);
    select(
        uri,
        source,
        analysis,
        position.line,
        position.character.get(),
    )
}

/// Select a current original declaration at a cursor. Missing retained
/// original lookup is terminal; display-word matching is never a fallback.
pub fn select(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
    line: u32,
    character: u32,
) -> std::ops::ControlFlow<Option<OriginalDeclarationIdentity>> {
    use std::ops::ControlFlow;
    if analysis.allows_lexical_declaration_advice() {
        return ControlFlow::Continue(());
    }
    if OriginalDeclarationIdentity::current_source(source, analysis).is_none() {
        return ControlFlow::Break(None);
    }
    if crate::definition::original_variable_cursor_retained(source, analysis, line, character) {
        return ControlFlow::Continue(());
    }
    let index = tcl_lexer::LineIndex::new(source);
    let offset = crate::definition::byte_offset_at(&index, source, line, character);
    if let ControlFlow::Break(selected) =
        crate::method_symbol::local_candidate(source, analysis, line, character)
    {
        return ControlFlow::Break(
            selected
                .and_then(|candidate| member_candidate_identity(uri, source, analysis, &candidate)),
        );
    }
    if let ControlFlow::Break(selected) =
        crate::math_function_symbol::select_at_offset(source, analysis, offset)
    {
        return ControlFlow::Break(selected.and_then(|selected| {
            selected.procedure_metadata().and_then(|row| {
                OriginalDeclarationIdentity::for_procedure(uri, source, analysis, row)
            })
        }));
    }
    let Some(rows) = declarations(uri, source, analysis) else {
        return ControlFlow::Break(None);
    };
    let mut names = rows
        .iter()
        .filter(|row| row.span.start() <= offset && offset < row.span.end());
    if let Some(first) = names.next() {
        return ControlFlow::Break(names.next().is_none().then(|| first.clone()));
    }
    // A cursor resting just past a declaration name (the editor position
    // after its last character) still names that declaration, as the
    // lexical word lookup always allowed.
    let mut ends = rows
        .iter()
        .filter(|row| !row.span.is_empty() && row.span.end() == offset);
    if let Some(first) = ends.next() {
        return ControlFlow::Break(ends.next().is_none().then(|| first.clone()));
    }
    select_invocation(uri, source, analysis, offset)
}

fn select_invocation(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
    offset: u32,
) -> std::ops::ControlFlow<Option<OriginalDeclarationIdentity>> {
    use std::ops::ControlFlow;
    let Some(invocation) = analysis
        .command_invocations
        .iter()
        .find(|inv| inv.range.start() <= offset && offset < inv.range.end())
    else {
        return ControlFlow::Continue(());
    };
    if invocation.matches_by_receipt() {
        let Some(reference) = &invocation.resolved_command_reference else {
            return ControlFlow::Break(None);
        };
        let mut matched = analysis
            .original_procedure_declarations()
            .filter(|row| reference_matches_declaration(reference, row, true))
            .filter_map(|row| {
                OriginalDeclarationIdentity::for_procedure(uri, source, analysis, row)
            });
        let first = matched.next();
        return ControlFlow::Break(first.filter(|_| matched.next().is_none()));
    }
    let (Some(input), Some(lookup)) =
        (&invocation.original_name_input, &invocation.original_lookup)
    else {
        return ControlFlow::Break(None);
    };
    if input != lookup.name_input()
        || lookup.site().source.source_image() != &SourceImage::document(source)
    {
        return ControlFlow::Break(None);
    }
    if invocation.resolved_command_reference.is_some() {
        let matched = analysis
            .original_procedure_declarations()
            .filter(|row| invocation_targets_declaration(source, analysis, invocation, row, true))
            .filter_map(|row| {
                OriginalDeclarationIdentity::for_procedure(uri, source, analysis, row)
            })
            .chain(
                analysis
                    .original_class_declarations()
                    .filter(|row| {
                        invocation_targets_declaration(source, analysis, invocation, row, true)
                    })
                    .filter_map(|row| {
                        OriginalDeclarationIdentity::for_class(uri, source, analysis, row)
                    }),
            )
            .collect::<Vec<_>>();
        return ControlFlow::Break(match matched.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        });
    }
    let Some(registry) = analysis.resolved_registry() else {
        return ControlFlow::Break(None);
    };
    let headers = analysis
        .original_procedure_declarations()
        .filter_map(|row| {
            OriginalDeclarationIdentity::for_procedure(uri, source, analysis, row)
                .map(|identity| (row.name(), row.declaration_site(), identity))
        })
        .chain(analysis.original_class_declarations().filter_map(|row| {
            OriginalDeclarationIdentity::for_class(uri, source, analysis, row)
                .map(|identity| (row.name(), row.declaration_site(), identity))
        }));
    ControlFlow::Break(
        lookup
            .matching_source_advice_publications(registry, headers)
            .and_then(|matched| match matched.as_slice() {
                [one] => Some(one.clone()),
                _ => None,
            }),
    )
}

/// Match an actual original call/reference to one independently retained
/// declaration. Direct references compare the called slot and policy; terminal
/// call edges may follow the already retained alias/import allocation. Missing
/// original lookup remains terminal, even when a reporting name agrees.
#[must_use]
pub fn invocation_targets_declaration<T>(
    source: &str,
    analysis: &AnalysisResult,
    invocation: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    declaration: &SourceDeclarationMetadata<T>,
    follow_links: bool,
) -> bool {
    invocation_targets_declaration_in(
        source,
        analysis,
        source,
        analysis,
        invocation,
        declaration,
        follow_links,
    )
}

/// Match independent consuming and declaring source owners. An identical
/// document copy is not an owning URI join; callers must retain that separately.
#[must_use]
pub fn invocation_targets_declaration_in<T>(
    source: &str,
    analysis: &AnalysisResult,
    declaration_source: &str,
    declaration_analysis: &AnalysisResult,
    invocation: &tcl_compiler::signature_scan::types::SignatureCommandInvocation,
    declaration: &SourceDeclarationMetadata<T>,
    follow_links: bool,
) -> bool {
    tcl_compiler::source_graph::invocation_targets_declaration_in(
        source,
        analysis,
        declaration_source,
        declaration_analysis,
        invocation,
        declaration,
        follow_links,
    )
}

/// Match a checked original expression-function reference to an independently
/// current declaration. Function identifiers retain their own expression
/// producer and lookup purpose; they never become synthetic command words.
/// Owning URI uniqueness remains the caller's independent obligation.
#[must_use]
pub fn math_function_targets_declaration_in<T>(
    source: &str,
    analysis: &AnalysisResult,
    declaration_source: &str,
    declaration_analysis: &AnalysisResult,
    occurrence: &tcl_compiler::command_binding::OriginalMathFunctionOccurrence,
    declaration: &SourceDeclarationMetadata<T>,
    follow_links: bool,
) -> bool {
    let Some((image, config)) = OriginalDeclarationIdentity::current_source(source, analysis)
    else {
        return false;
    };
    let Some(registry) = analysis.resolved_registry() else {
        return false;
    };
    let Some((declaring_image, declaring_config)) =
        OriginalDeclarationIdentity::current_source(declaration_source, declaration_analysis)
    else {
        return false;
    };
    if !occurrence.matches_source(&image, config, registry)
        || declaration.name_input().source_image() != &declaring_image
        || declaration.name_input().lexer_config() != declaring_config
    {
        return false;
    }
    let Some(reference) = occurrence.command_reference() else {
        return false;
    };
    if reference.original_name_policy() != Some(declaration.name().policy()) {
        return false;
    }
    reference_matches_declaration(reference, declaration, follow_links)
}

pub(crate) fn reference_matches_declaration<T>(
    reference: &tcl_compiler::command_binding::SourceCommandReference,
    declaration: &SourceDeclarationMetadata<T>,
    follow_links: bool,
) -> bool {
    tcl_compiler::source_graph::reference_matches_declaration(reference, declaration, follow_links)
}

/// Match an API's literal Unicode command value at global lookup scope. This
/// performs the selected document ingress only; script escapes are not run and
/// no original source operand or runtime publication is constructed.
#[must_use]
pub fn literal_name_matches_publication(
    name: &str,
    publication: &tcl_compiler::signature_scan::scope::SignatureSourceCommand,
) -> Option<bool> {
    literal_name_matches_slot(name, publication.slot(), publication.policy())
}

/// Match an explicitly authored API name against native publication geometry.
/// The Document ingress and C namespace or Jim flat-key recipe are retained by
/// `policy`. This selects no source word, current command, or implementation.
#[must_use]
pub fn literal_name_matches_slot(
    name: &str,
    slot: &tcl_core_types::ByteCommandSlot,
    policy: tcl_syntax::naming::NamePolicyProtocol,
) -> Option<bool> {
    let bytes = tcl_syntax::backslash::native_source_literal_bytes(
        name.as_bytes(),
        tcl_lexer::SourceChannel::Document,
        policy.string_protocol(),
    )
    .ok()?;
    Some(match policy.recipe() {
        recipe @ tcl_syntax::naming::NativeNameProtocol::C(_) => {
            recipe
                .command_lookup_slot(tcl_syntax::naming::NativeNameContext::root(), &bytes)
                .ok()?
                == *slot
        }
        recipe @ tcl_syntax::naming::NativeNameProtocol::Jim084 => {
            slot.namespace.is_root()
                && recipe
                    .jim_command_lookup_keys(tcl_syntax::naming::NativeNameContext::root(), &bytes)
                    .ok()?
                    .first()
                    == Some(&slot.simple)
        }
    })
}

/// Every readonly original declaration in this current document. UI maps are
/// not consulted, and repeated sites/receiver sides remain separate identities.
#[must_use]
pub fn declarations(
    uri: &str,
    source: &str,
    analysis: &AnalysisResult,
) -> Option<Vec<OriginalDeclarationIdentity>> {
    OriginalDeclarationIdentity::current_source(source, analysis)?;
    let mut rows = Vec::new();
    for row in analysis.original_procedure_declarations() {
        rows.push(OriginalDeclarationIdentity::for_procedure(
            uri, source, analysis, row,
        )?);
    }
    for class in analysis.original_class_declarations() {
        rows.push(OriginalDeclarationIdentity::for_class(
            uri, source, analysis, class,
        )?);
        for method in class
            .metadata()
            .original_members
            .declarations()
            .filter(|method| method.is_primary_source_declaration())
        {
            rows.push(OriginalDeclarationIdentity::for_method(
                uri, source, analysis, class, method,
            )?);
        }
        for special in class.metadata().original_special_members.declarations() {
            rows.push(OriginalDeclarationIdentity::for_special(
                uri, source, analysis, class, special,
            )?);
        }
        for property in class.metadata().original_properties.declarations() {
            rows.push(OriginalDeclarationIdentity::for_property(
                uri, source, analysis, class, property,
            )?);
        }
    }
    for configuration in analysis.original_object_configurations() {
        for method in configuration.members().declarations() {
            rows.push(OriginalDeclarationIdentity::for_object_method(
                uri,
                source,
                analysis,
                configuration.target(),
                method,
            )?);
        }
    }
    rows.dedup();
    Some(rows)
}

#[cfg(test)]
mod logical_session_tests;

#[cfg(test)]
mod source_view_publication_tests;
