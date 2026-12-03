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

//! Matches between authored names and their retained source declarations.

use tcl_compiler::analyser::AnalysisResult;
use tcl_compiler::signature_scan::original_name::SourceDeclarationMetadata;
use tcl_ide_model::source_declaration::OriginalDeclarationIdentity;

/// Match an actual original call/reference to a declaration in the same
/// document. Direct references compare the called slot and policy; terminal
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
    tcl_compiler::source_graph::invocation_targets_declaration_in(
        source,
        analysis,
        source,
        analysis,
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

/// Present the original native name supplied by its method declaration.
#[must_use]
pub fn method_label(
    method: &tcl_compiler::analyser::types::OriginalSourceMethodMetadata,
) -> String {
    tcl_syntax::native_string::resident_name_label(method.original_name_input().bytes())
}
