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

//! Registry queries over installed Tcl surfaces.

use tcl_native_model::InvocationDialect;
use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal};
use tcl_registry::{
    ArgRole, InvocationArguments, InvocationWord, RoleOperandAlternatives, RoleOperandValues,
    registry::CommandRegistry,
};

fn roles(
    environment: &str,
    name: &str,
    words: &[InvocationWord<'_>],
    values: &[String],
) -> Option<Vec<(usize, ArgRole)>> {
    let profile = tcl_registry::model::ingress::resolve_environment(environment).unit_profile();
    CommandRegistry::build_default().arg_role_assignments_consensus(
        name,
        InvocationArguments::structured(words).with_dialect(InvocationDialect::of_profile(profile)),
        &[RoleOperandAlternatives {
            argument: 0,
            values: RoleOperandValues::Closed(values),
        }],
        &[ArgRole::Pattern, ArgRole::FormatString, ArgRole::VarWrite],
    )
}

#[test]
fn closed_pattern_contents_preserve_layout_with_unknown_other_values() {
    super::install_surfaces();
    let values = vec!["seed".into(), "left".into()];
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        assert_eq!(
            roles(
                environment,
                "regsub",
                &[Dynamic, Dynamic, Dynamic, Dynamic],
                &values
            ),
            Some(vec![
                (0, ArgRole::Pattern),
                (2, ArgRole::FormatString),
                (3, ArgRole::VarWrite)
            ]),
            "{environment}"
        );
    }
}

#[test]
fn option_possibilities_cannot_donate_one_operand_layout() {
    super::install_surfaces();
    for values in [
        vec!["seed".into(), "-command".into()],
        vec!["seed".into(), "-start".into()],
    ] {
        for environment in ["tcl8.6", "tcl9.0", "jim"] {
            assert!(
                roles(
                    environment,
                    "regsub",
                    &[Dynamic, Dynamic, Dynamic, Dynamic],
                    &values
                )
                .is_none(),
                "{environment}: {values:?}"
            );
        }
    }
    assert!(
        roles(
            "tcl8.6",
            "regexp",
            &[Dynamic, Dynamic, Dynamic],
            &["seed".into(), "-about".into()]
        )
        .is_none()
    );
    assert!(
        roles(
            "tcl9.0",
            "regsub",
            &[Dynamic, Expanded, Dynamic],
            &["seed".into()]
        )
        .is_none()
    );
    assert!(
        roles(
            "tcl9.0",
            "regsub",
            &[Literal("literal"), Dynamic, Dynamic],
            &["different".into()]
        )
        .is_none()
    );
    assert!(roles("tcl9.0", "regsub", &[Dynamic, Dynamic, Dynamic], &[]).is_none());
}

#[test]
fn structured_roles_use_selected_command_option_availability() {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let dialect = InvocationDialect::of_profile(
            tcl_registry::model::ingress::resolve_environment(environment).unit_profile(),
        );
        let words = [Literal("-command"), Literal("pattern"), Dynamic, Dynamic];
        let result = registry.arg_role_assignments_consensus(
            "regsub",
            InvocationArguments::structured(&words).with_dialect(dialect),
            &[],
            &[ArgRole::Pattern, ArgRole::FormatString],
        );
        assert_eq!(
            result,
            matches!(environment, "tcl9.0" | "tcl9.1" | "jim")
                .then_some(vec![(1, ArgRole::Pattern)]),
            "{environment}"
        );
        let unknown = [Dynamic, Literal("pattern"), Dynamic, Dynamic];
        assert!(
            registry
                .arg_role_assignments_consensus(
                    "regsub",
                    InvocationArguments::structured(&unknown).with_dialect(dialect),
                    &[],
                    &[ArgRole::Pattern]
                )
                .is_none()
        );
    }
}

#[test]
fn unknown_or_overflowed_alternatives_keep_roles_unproved() {
    super::install_surfaces();
    let words = [Dynamic, Dynamic, Dynamic];
    let registry = CommandRegistry::build_default();
    let arguments = InvocationArguments::structured(&words).with_dialect(
        InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0),
    );
    assert!(
        registry
            .arg_role_assignments_consensus(
                "regsub",
                arguments,
                &[RoleOperandAlternatives {
                    argument: 0,
                    values: RoleOperandValues::Unknown
                }],
                &[ArgRole::Pattern]
            )
            .is_none()
    );
    let values = (0..8).map(|n| format!("pattern{n}")).collect::<Vec<_>>();
    let alternatives = (0..3)
        .map(|argument| RoleOperandAlternatives {
            argument,
            values: RoleOperandValues::Closed(&values),
        })
        .collect::<Vec<_>>();
    assert!(
        registry
            .arg_role_assignments_consensus("regsub", arguments, &alternatives, &[ArgRole::Pattern])
            .is_none()
    );
}
