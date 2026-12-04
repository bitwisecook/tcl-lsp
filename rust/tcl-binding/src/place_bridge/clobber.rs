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

//! Whether a statement may clobber arbitrary memory: a registry-trait and
//! boundary-effect classification over the statement's own source tokens.

use tcl_registry::Traits;
use tcl_registry::facts::FactView;
use tcl_registry::model::semantic::SemanticContext;

use crate::command_binding::ir::Statement;
use crate::command_binding::ir_facts::CommandTokensBinding;
use crate::registry_invocation::{
    InvocationMetadataContext, RegistryInvocationResolution,
    resolve_command_tokens_with_metadata_context,
};

#[must_use]
pub fn command_tokens(stmt: &Statement) -> Option<&crate::command_binding::ir::CommandTokens> {
    match stmt {
        Statement::Call {
            tokens: Some(tokens),
            ..
        }
        | Statement::Barrier {
            tokens: Some(tokens),
            ..
        } => Some(tokens),
        _ => None,
    }
}

#[must_use]
pub fn registry_resolution_with_metadata_context(
    stmt: &Statement,
    registry: FactView<'_>,
    context: Option<InvocationMetadataContext<'_>>,
) -> Option<RegistryInvocationResolution> {
    let context = context?;
    if !context.matches_registry(registry) {
        return None;
    }
    let tokens = command_tokens(stmt)?;
    resolve_command_tokens_with_metadata_context(registry, Some(context), tokens).ok()
}

#[must_use]
pub fn has_projected_boundary_effects(
    statement: &Statement,
    registry: FactView<'_>,
    context: Option<InvocationMetadataContext<'_>>,
    argument_input: super::ArgumentReadInput<'_>,
) -> bool {
    let Some(tokens) = statement.tokens() else {
        return false;
    };
    match tokens.synthetic {
        Some(crate::command_binding::ir::SyntheticMarker::IterationBindings(_)) => true,
        Some(crate::command_binding::ir::SyntheticMarker::CapturedCatchOutputs) => {
            let Some(context) = context else {
                return false;
            };
            crate::registry_invocation::normal_transfer_invocation_with_metadata_context(
                registry,
                Some(context),
                tokens,
            )
            .is_some()
        }
        Some(crate::command_binding::ir::SyntheticMarker::EvaluatedArguments) => {
            let Some(substitutions) = super::argument_calls(tokens, registry, argument_input)
            else {
                return false;
            };
            substitutions.is_empty()
                && tokens.word_exprs.iter().all(|word| {
                    matches!(
                        crate::registry_invocation::invocation_word(word),
                        tcl_registry::InvocationWord::Literal(_)
                    ) || word
                        .sole_variable_substitution()
                        .and_then(|(_, source)| tokens.variable_access_for_site(source))
                        .is_some_and(|access| {
                            let place = crate::var_resolve::resolve_substitution_access(
                                &access.original_spelling,
                                &access.variable_context,
                                registry,
                                tcl_registry::TraceOperation::Read,
                            );
                            !place.observed && place.kind != tcl_names::place::PlaceKind::Unknown
                        })
                })
                && !tokens.facts.variable_accesses.iter().any(|access| {
                    crate::var_resolve::resolve_substitution_access(
                        &access.original_spelling,
                        &access.variable_context,
                        registry,
                        tcl_registry::TraceOperation::Read,
                    )
                    .observed
                })
        }
        _ => false,
    }
}

/// The spec-declared trait set that classifies a call as a memory clobber.
const CLOBBER_TRAITS: Traits = Traits::EVALUATES_CODE.union(Traits::CREATES_BARRIER);

/// True if `stmt` may clobber arbitrary memory locations.
///
/// Barriers always clobber. A static-body [`Statement::UpFrame`] clobbers
/// because its body runs in a caller frame and can touch arbitrary caller
/// locals or globals. Calls use traits from structured registry facts. A
/// missing token snapshot, unresolved head, or indeterminate subcommand also
/// clobbers: no raw command spelling or argument text is inspected as a
/// fallback.
#[must_use]
pub fn is_clobber(
    stmt: &Statement,
    registry: FactView<'_>,
    context: Option<SemanticContext>,
) -> bool {
    is_clobber_with_read_input(
        stmt,
        registry,
        context
            .or_else(|| registry.profile().map(SemanticContext::for_profile))
            .map(Into::into),
        super::ArgumentReadInput::Standalone,
    )
}

#[must_use]
pub fn is_clobber_with_metadata_context(
    stmt: &Statement,
    registry: FactView<'_>,
    context: Option<InvocationMetadataContext<'_>>,
) -> bool {
    is_clobber_with_read_input(
        stmt,
        registry,
        context,
        super::ArgumentReadInput::Supplied(context),
    )
}

fn is_clobber_with_read_input(
    stmt: &Statement,
    registry: FactView<'_>,
    context: Option<InvocationMetadataContext<'_>>,
    argument_input: super::ArgumentReadInput<'_>,
) -> bool {
    if !stmt.is_executable_invocation()
        || has_projected_boundary_effects(stmt, registry, context, argument_input)
    {
        return false;
    }
    match stmt {
        Statement::Barrier { .. } | Statement::NativeCall { .. } | Statement::UpFrame { .. } => {
            true
        }
        Statement::Call { .. } => {
            match registry_resolution_with_metadata_context(stmt, registry, context) {
                Some(RegistryInvocationResolution::Resolved(facts)) => {
                    let subcommand_is_determinate = matches!(
                        &facts.subcommand,
                        tcl_registry::OwnedSubcommandResolution::NotApplicable
                            | tcl_registry::OwnedSubcommandResolution::Exact { .. }
                            | tcl_registry::OwnedSubcommandResolution::UniquePrefix { .. }
                    );
                    !subcommand_is_determinate || facts.traits.intersects(CLOBBER_TRAITS)
                }
                Some(RegistryInvocationResolution::Unresolved(_)) | None => true,
            }
        }
        _ => false,
    }
}
