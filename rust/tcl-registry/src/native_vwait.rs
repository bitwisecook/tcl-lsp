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

//! Source roles of the selected vwait operand grammar. The grammar itself is
//! [`tcl_native_model::native_vwait`]; this reads it over invocation arguments.

use crate::{ArgRole, InvocationArguments};
use tcl_native_model::native_vwait::{NativeVwaitOperand, NativeVwaitProtocol};

/// Source roles of a selected [`NativeVwaitProtocol`] over invocation
/// arguments. The selector itself is
/// [`InvocationDialect::native_vwait_protocol`](tcl_native_model::InvocationDialect::native_vwait_protocol).
pub trait NativeVwaitDialect {
    /// Source role positions from the complete selected argv grammar. Names and
    /// body words retain their own producers; this supplies no global cell,
    /// observer, entered script, normal completion or notifier authority.
    #[must_use]
    fn source_roles(self, arguments: InvocationArguments<'_>) -> Option<Vec<(u8, ArgRole)>>;
}

impl NativeVwaitDialect for NativeVwaitProtocol {
    fn source_roles(self, arguments: InvocationArguments<'_>) -> Option<Vec<(u8, ArgRole)>> {
        let count = arguments.exact_argv_len()?;
        let roles = self.operand_roles(count, |index| {
            arguments
                .native_bytes_at(index)
                .or_else(|| arguments.literal_at(index).map(str::as_bytes))
        })?;
        Some(
            roles
                .into_iter()
                .map(|(index, role)| {
                    let role = match role {
                        NativeVwaitOperand::Variable => ArgRole::VarWrite,
                        NativeVwaitOperand::Script => ArgRole::Body,
                    };
                    (index, role)
                })
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcl_dialect::TclVersion;
    use tcl_native_model::InvocationDialect;

    #[test]
    fn original_vwait_roles_select_only_actual_variable_and_script_ordinals() {
        // Implementation contract: naming.event.original-vwait-operand-boundaries
        // docs/design/analysis/name-resolution-proofs/event-original-vwait-operand-boundaries.md
        for version in [TclVersion::V9_0, TclVersion::V9_1] {
            let dialect = InvocationDialect::for_version(version);
            let p = dialect.native_vwait_protocol().unwrap();
            for (args, expected) in [
                (
                    vec!["-timeout", "1", "-variable", "::N::x", "bare"],
                    vec![(3, ArgRole::VarWrite), (4, ArgRole::VarWrite)],
                ),
                (vec!["-all", "--", "-timeout"], vec![(2, ArgRole::VarWrite)]),
                (
                    vec!["-v", "x", "-readable", "channel", "tail"],
                    vec![(1, ArgRole::VarWrite), (4, ArgRole::VarWrite)],
                ),
                (vec!["--"], vec![]),
                (vec!["-all"], vec![(0, ArgRole::VarWrite)]),
            ] {
                assert_eq!(
                    p.source_roles(InvocationArguments::literals(&args).with_dialect(dialect)),
                    Some(expected)
                );
            }
            for args in [
                vec!["-bad", "name"],
                vec!["-variable", "name", "-timeout"],
                vec!["-n", "name"],
            ] {
                assert!(
                    p.source_roles(InvocationArguments::literals(&args).with_dialect(dialect))
                        .is_none()
                );
            }
            let unknown = [
                crate::InvocationWord::Dynamic,
                crate::InvocationWord::Literal("x"),
            ];
            assert!(
                p.source_roles(InvocationArguments::structured(&unknown).with_dialect(dialect))
                    .is_none()
            );
            let named = [
                crate::InvocationWord::Literal("--"),
                crate::InvocationWord::Dynamic,
            ];
            assert_eq!(
                p.source_roles(InvocationArguments::structured(&named).with_dialect(dialect)),
                Some(vec![(1, ArgRole::VarWrite)])
            );
        }
        let dialect = InvocationDialect::of_profile(
            crate::model::ingress::resolve_environment("jim").unit_profile(),
        );
        let p = dialect.native_vwait_protocol().unwrap();
        assert_eq!(
            p.source_roles(
                InvocationArguments::literals(&["-signal", "::N::x", "break"])
                    .with_dialect(dialect)
            ),
            Some(vec![(1, ArgRole::VarWrite), (2, ArgRole::Body)])
        );
        assert_eq!(
            p.source_roles(InvocationArguments::literals(&["name", "break"]).with_dialect(dialect)),
            Some(vec![(0, ArgRole::VarWrite), (1, ArgRole::Body)])
        );
        for version in [TclVersion::V8_4, TclVersion::V8_5, TclVersion::V8_6] {
            let dialect = InvocationDialect::for_version(version);
            assert!(
                dialect
                    .native_vwait_protocol()
                    .unwrap()
                    .source_roles(
                        InvocationArguments::literals(&["name", "script"]).with_dialect(dialect)
                    )
                    .is_none()
            );
        }
    }
}

#[cfg(test)]
#[path = "native_vwait/native_observation_tests.rs"]
mod native_observation_tests;
