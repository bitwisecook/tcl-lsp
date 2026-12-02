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

//! Definition bodies, procedure parameter roles, static lists and the `proc` hook declaration.

use super::*;

#[test]
fn source_enum_values_and_definition_bodies_use_the_selected_invocation() {
    crate::install_surfaces();
    // naming.core.original-inlay-retained-context
    // docs/design/analysis/name-resolution-proofs/original-inlay-retained-context.md
    let registry = CommandRegistry::build_default();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_1);
    let query = Some(SurfaceQuery::core(Family::Tcl, "9.1"));
    let args = [
        tcl_registry::InvocationWord::Literal("is"),
        tcl_registry::InvocationWord::Literal("alnum"),
        tcl_registry::InvocationWord::Dynamic,
    ];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("string"),
                &args,
            )
            .with_dialect(dialect),
            query,
        )
        .resolved()
        .unwrap();
    assert_eq!(selected.authored_source_enum_arguments(), vec![1]);
    for (args, definition_body) in [
        (vec!["C", "method pick {} {}"], true),
        (vec!["C", "method", "pick", "{}", "{}"], false),
    ] {
        let words = args
            .iter()
            .map(|word| tcl_registry::InvocationWord::Literal(word))
            .collect::<Vec<_>>();
        let selected = registry
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal("oo::define"),
                    &words,
                )
                .with_dialect(dialect),
                query,
            )
            .resolved()
            .unwrap();
        assert_eq!(
            selected.authored_source_definition_body_grammar().is_some(),
            definition_body,
            "{args:?}"
        );
    }
    let args = [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("one"),
        tcl_registry::InvocationWord::Literal("set x 1"),
        tcl_registry::InvocationWord::Literal("default"),
        tcl_registry::InvocationWord::Literal("set x 2"),
    ];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("switch"),
                &args,
            )
            .with_dialect(dialect),
            query,
        )
        .resolved()
        .unwrap();
    let clauses = selected.authored_source_inline_case_clauses().unwrap();
    assert_eq!(clauses.len(), 2);
    assert_eq!(clauses[0].pattern_index, 1);
    assert_eq!(clauses[0].body_index, Some(2));
    assert_eq!(clauses[1].body_index, Some(4));
}

#[test]
fn authored_source_procedure_roles_do_not_supply_native_definition_acceptance() {
    crate::install_surfaces();
    // Implementation contract: naming.vendor.original-registry-metadata
    // docs/design/analysis/name-resolution-proofs/vendor-original-registry-metadata.md
    let registry = CommandRegistry::build_default();
    let arguments = [
        tcl_registry::InvocationWord::Literal("p"),
        tcl_registry::InvocationWord::Literal("arg"),
        tcl_registry::InvocationWord::Dynamic,
    ];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("proc"),
                &arguments,
            ),
            None,
        )
        .resolved()
        .unwrap();
    let (roles, complete) = selected.authored_source_argument_roles();
    assert!(complete);
    assert!(roles.contains(&(1, ArgRole::ParamList)));
    assert!(roles.contains(&(2, ArgRole::Body)));
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    assert_eq!(
        selected.authored_source_procedure_arguments(),
        Some(AuthoredSourceProcedureArguments {
            name: 0,
            parameters: 1,
            body: 2,
        })
    );
    for facts in [selected.facts(), selected.facts_after_success()] {
        assert!(!facts.arg_roles_complete);
        assert_eq!(facts.arg_roles.len(), 0);
    }
    let opaque = [
        tcl_registry::InvocationWord::Literal("p"),
        tcl_registry::InvocationWord::Literal("arg"),
        tcl_registry::InvocationWord::Opaque,
    ];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("proc"),
                &opaque,
            ),
            None,
        )
        .resolved()
        .unwrap();
    assert!(selected.authored_source_procedure_arguments().is_none());
    let expanded = [tcl_registry::InvocationWord::Expanded];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("proc"),
                &expanded,
            ),
            None,
        )
        .resolved()
        .unwrap();
    assert!(selected.words.arguments().exact_argv_len().is_none());
    assert!(selected.authored_source_procedure_arguments().is_none());
    assert!(!selected.facts().arg_roles_complete);
}

#[test]
fn authored_source_static_list_position_rejects_duplicate_or_overlapping_roles() {
    crate::install_surfaces();
    for (roles, arguments, expected) in [
        (
            &[
                (0, ArgRole::Name),
                (1, ArgRole::ParamList),
                (2, ArgRole::StaticVarList),
                (3, ArgRole::Body),
            ][..],
            &["p", "arg", "{n 0}", "BODY"][..],
            Some(Some(2)),
        ),
        (
            &[
                (0, ArgRole::Name),
                (1, ArgRole::ParamList),
                (2, ArgRole::StaticVarList),
                (3, ArgRole::StaticVarList),
                (4, ArgRole::Body),
            ][..],
            &["p", "arg", "{n 0}", "{m 0}", "BODY"][..],
            None,
        ),
        (
            &[
                (0, ArgRole::Name),
                (1, ArgRole::ParamList),
                (1, ArgRole::StaticVarList),
                (2, ArgRole::Body),
            ][..],
            &["p", "arg", "BODY"][..],
            None,
        ),
    ] {
        let mut registry = CommandRegistry::build_default();
        registry.insert(CommandSpec {
            name: "source-static-definer",
            arity: Arity::exact(u16::try_from(arguments.len()).unwrap()),
            arg_roles: roles,
            traits: Traits::DEFINES_PROCEDURE | Traits::DEFERS_BODY,
            procedure_definition: Some(
                tcl_registry::native_procedure::NativeProcedureDefinitionSpec::Core,
            ),
            ..CommandSpec::DEFAULT
        });
        let selected = registry
            .resolve_invocation("source-static-definer", arguments, None)
            .unwrap();
        assert_eq!(
            selected
                .authored_source_procedure_static_list()
                .map(|shape| match shape {
                    AuthoredSourceProcedureStaticList::Absent => None,
                    AuthoredSourceProcedureStaticList::Argument(at) => Some(at),
                }),
            expected
        );
        assert!(selected.authored_source_procedure_arguments().is_some());
        assert!(!matches!(
            selected.facts().procedure_definition,
            Some(tcl_registry::native_procedure::NativeProcedureDefinitionSelection::Valid(_))
        ));
    }
}
