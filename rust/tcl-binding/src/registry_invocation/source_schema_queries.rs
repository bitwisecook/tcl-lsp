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

//! Owned source-schema projections with independent invocation lifetimes.
//!
//! The original schema closures are higher-ranked over their borrowed argv.
//! These free function items retain that rank, unlike an associated method
//! selected from a lifetime-specialised `ResolvedInvocation` impl. They issue
//! exactly the original projection; source ownership and refusal stay with the
//! caller's existing `with_schema` or `with_source_schema` boundary.

use tcl_registry::ResolvedInvocation;

#[must_use]
pub fn facts(schema: &ResolvedInvocation<'_, '_>) -> tcl_registry::InvocationFacts {
    schema.facts()
}

#[must_use]
pub fn index_bounds(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::SourceIndexBoundsInvocation> {
    schema.authored_source_index_bounds()
}

#[must_use]
pub fn credential_arguments(
    schema: &ResolvedInvocation<'_, '_>,
) -> Vec<tcl_registry::AuthoredSourceCredentialArgument> {
    schema.authored_source_credential_arguments()
}

#[must_use]
pub fn case_pattern_layout(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<(
    tcl_registry::CaseListSpec,
    tcl_registry::spec::CaseInvocation,
)> {
    schema.authored_source_case_pattern_layout()
}

#[must_use]
pub fn substitutions_performed(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::substitution::SubstitutionKinds> {
    schema.substitutions_performed()
}

#[must_use]
pub fn channel_configuration(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::AuthoredSourceChannelConfiguration> {
    schema.authored_source_channel_configuration()
}

#[must_use]
pub fn lambda_call(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::resolved_invocation::AuthoredSourceLambdaCall> {
    schema.authored_source_lambda_call()
}

pub(crate) fn package_query(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::source_navigation::SourcePackageQueryInvocation> {
    schema.authored_source_package_query()
}

#[must_use]
pub fn state_transitions(schema: &ResolvedInvocation<'_, '_>) -> tcl_registry::StateTransitions {
    schema.state_transitions()
}

#[must_use]
pub fn clause_plan(
    schema: &ResolvedInvocation<'_, '_>,
) -> Option<tcl_registry::clause_grammar::ClausePlan> {
    schema.clause_plan()
}
