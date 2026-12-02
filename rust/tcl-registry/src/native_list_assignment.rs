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

//! The argument floor of the selected list-assignment grammar as the
//! operation's arity. The grammar is [`tcl_native_model::native_list_assignment`].

use crate::{Arity, SemanticOperationId};
use tcl_native_model::InvocationDialect;

pub(crate) fn operation_arity(
    operation: SemanticOperationId,
    dialect: Option<InvocationDialect>,
) -> Option<Arity> {
    if operation != SemanticOperationId::Intrinsic(crate::IntrinsicId::ListAssign) {
        return None;
    }
    Some(Arity::at_least(
        dialect?.list_assignment_invocation()?.minimum(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::model::{DialectPoint, Release};

    #[test]
    fn selected_and_legacy_signature_views_share_operation_arity() {
        // Native proof: naming.list.original-lassign-target-arity
        // docs/design/analysis/name-resolution-proofs/list-original-lassign-target-arity.md
        // This is Rust metadata coverage; renamed labels do not grant native lookup.
        let mut registry = crate::CommandRegistry::from_surfaces(&[]);
        registry.insert(crate::CommandSpec {
            name: "assigned-label",
            semantic_operation: Some(SemanticOperationId::Intrinsic(
                crate::IntrinsicId::ListAssign,
            )),
            arity: Arity::at_least(1),
            ..crate::CommandSpec::DEFAULT
        });
        for (dialect, minimum) in [
            (
                InvocationDialect::for_version(tcl_dialect::TclVersion::V8_5),
                2,
            ),
            (
                InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6),
                1,
            ),
            (
                InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0),
                1,
            ),
            (
                InvocationDialect::for_version(tcl_dialect::TclVersion::V9_1),
                1,
            ),
            (
                InvocationDialect::of_point(DialectPoint::canonical(Release::JIM_0_84)),
                2,
            ),
        ] {
            let words =
                crate::InvocationWords::literals("assigned-label", &["A B"]).with_dialect(dialect);
            let selected = registry
                .resolve_structured_invocation(words, None)
                .resolved()
                .unwrap();
            assert_eq!(selected.semantics.arity, Arity::at_least(minimum));
            assert_eq!(selected.facts().arity, Arity::at_least(minimum));
            assert_eq!(
                selected.facts_after_success().arity,
                Arity::at_least(minimum)
            );
            let legacy = registry
                .resolve_call("assigned-label", &["A B"], None)
                .unwrap();
            assert_eq!(
                legacy.arity_for_arguments(words.arguments()),
                Arity::at_least(minimum)
            );
        }
        let without_point = registry
            .resolve_invocation("assigned-label", &["A B"], None)
            .unwrap();
        assert_eq!(without_point.semantics.arity, Arity::at_least(1));
        assert_eq!(
            operation_arity(
                SemanticOperationId::Invoke,
                Some(InvocationDialect::for_version(
                    tcl_dialect::TclVersion::V8_5
                ))
            ),
            None
        );
    }
}
