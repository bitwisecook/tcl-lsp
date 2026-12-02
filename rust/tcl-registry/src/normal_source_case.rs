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

//! Case source regions on a separately conditioned successful continuation.

use crate::case_bodies::CaseBodyOperands;
use crate::spec::CaseInvocation;
use crate::{BodyInterpreter, BodyKind, CaseMatchMode, ResolvedInvocation};

/// One selected case layout under the question "if this source call continues".
/// This is no success certificate, Native compiler selection, or entered body.
/// The ordinary invocation facts and their option/error residual are unchanged.
#[derive(Debug, Clone)]
pub struct NormalSourceCaseLayout {
    invocation: CaseInvocation,
    possible: CaseBodyOperands,
}

impl NormalSourceCaseLayout {
    /// Registry-owned positional source layout, conditioned on continuation.
    #[must_use]
    pub const fn invocation(&self) -> CaseInvocation {
        self.invocation
    }

    /// Original possible-body projection, including its unmodified residuals.
    #[must_use]
    pub const fn possible_bodies(&self) -> &CaseBodyOperands {
        &self.possible
    }
}

/// Project only the reserved final subject/list source shape of C Tcl 8.5+.
/// Its handler reserves those two argv words even after a static option prefix.
/// A prefixed Native compiler can still decline without an option terminator;
/// this changes neither that compiler nor the ordinary complete argument roles.
#[must_use]
pub fn case_layout_on_normal_source_continuation(
    schema: &ResolvedInvocation<'_, '_>,
    values: tcl_syntax::word_rules::WordValueRules,
) -> Option<NormalSourceCaseLayout> {
    use tcl_dialect::{TclVersion, model::Family};
    let arguments = schema.words.arguments();
    let dialect = arguments.dialect()?;
    if dialect.family() != Some(Family::Tcl)
        || !matches!(
            dialect.tcl_version?,
            TclVersion::V8_5 | TclVersion::V8_6 | TclVersion::V9_0 | TclVersion::V9_1
        )
    {
        return None;
    }
    case_layout_on_source_continuation(schema, values)
}

/// Unversioned Tcl layout for an explicitly Logical declaring scope. This
/// retains every option/operand residual and supplies no Native handler entry.
#[must_use]
pub fn case_layout_on_logical_source_continuation(
    schema: &ResolvedInvocation<'_, '_>,
    values: tcl_syntax::word_rules::WordValueRules,
) -> Option<NormalSourceCaseLayout> {
    let dialect = schema.words.arguments().dialect()?;
    if dialect.family() != Some(tcl_dialect::model::Family::Tcl)
        || dialect.tcl_version.is_some()
        || dialect.core_point.is_some()
        || dialect.authored_name_policy()?.authority()
            != tcl_syntax::naming::NamePolicyAuthority::AuthoredSimulation
    {
        return None;
    }
    case_layout_on_source_continuation(schema, values)
}

fn case_layout_on_source_continuation(
    schema: &ResolvedInvocation<'_, '_>,
    values: tcl_syntax::word_rules::WordValueRules,
) -> Option<NormalSourceCaseLayout> {
    let arguments = schema.words.arguments();
    if schema.semantics.argument_offset != 0
        || schema.facts().lowering_hook != Some(crate::hooks::LoweringHookId::Switch)
        || schema.semantics.body_kind != BodyKind::Plain
        || schema.semantics.body_interpreter != BodyInterpreter::Current
        || schema.semantics.frame_effect.is_some()
        || schema.semantics.traits.contains(crate::Traits::DEFERS_BODY)
        || !schema.semantics.options.value_roles(arguments)?.is_empty()
    {
        return None;
    }
    let count = arguments.exact_argv_len()?;
    let subject = count.checked_sub(2)?;
    // Only the one unknown final subject is admitted, not an unknown option
    // prefix, computed list, inline clauses or argv expansion.
    if !matches!(arguments.get(subject)?, crate::InvocationWord::Dynamic)
        || (0..count).any(|index| {
            index != subject
                && arguments.literal_at(index).is_none()
                && arguments.native_bytes_at(index).is_none()
        })
    {
        return None;
    }
    let (case, invocation) = schema.authored_source_case_invocation()?;
    if case.subject_args != 1
        || case.optional_subject_separator.is_some()
        || !case.clause_flags.is_empty()
        || !case.clause_value_flags.is_empty()
        || case.clause_force_inline_flag.is_some()
        || case.clause_force_list_flag.is_some()
        || case.clause_force_list_shape.is_some()
        || invocation.subject_index != Some(subject)
        || invocation.clause_list_index != Some(count - 1)
        || invocation.inline_clause_start.is_some()
        || invocation.mode == CaseMatchMode::Other
    {
        return None;
    }
    let possible = schema.authored_source_case_clause_projection(values)?;
    if possible.bodies.is_empty()
        || possible
            .bodies
            .iter()
            .chain(&possible.patterns)
            .any(|body| body.argument != count - 1 || body.list_element.is_none())
    {
        return None;
    }
    Some(NormalSourceCaseLayout {
        invocation,
        possible,
    })
}
