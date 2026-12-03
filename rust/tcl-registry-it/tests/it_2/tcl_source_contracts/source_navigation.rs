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

use tcl_registry::InvocationWord;
use tcl_registry::source_navigation::{
    SourceNavigationOperand, SourcePackageQuery, SourcePackageQueryInvocation,
    SourcePackageReference, SourcePackageReferenceKind,
};

#[test]
fn authored_path_roles_preserve_namespace_body_and_assignment_layouts() {
    crate::install_surfaces();
    // naming.navigation.retained-path-source-inventory
    // docs/design/analysis/name-resolution-proofs/retained-path-source-inventory.md
    let actual =
        tcl_registry::model::ingress::context_for_profile(tcl_dialect::DialectProfile::plain_tcl());
    let registry = actual.commands();
    let select = |head, args: &[&str]| {
        let schema = tcl_registry::model::resolve_invocation_in_context(
            registry.facts(),
            Some(actual.context()),
            head,
            args,
        )
        .unwrap();
        (
            schema.authored_source_namespace_body_arguments(),
            schema.authored_source_assignment_arguments(),
        )
    };
    assert_eq!(
        select("namespace", &["eval", "N", "set x /tmp"]).0,
        Some((1, 2))
    );
    assert!(
        select("namespace", &["inscope", "N", "set x /tmp"])
            .0
            .is_none()
    );
    assert!(
        select("namespace", &["eval", "N", "set", "x", "/tmp"])
            .0
            .is_none()
    );
    assert_eq!(select("set", &["name", "/tmp"]).1, Some(vec![(0, Some(1))]));
    assert_eq!(
        select("variable", &["a", "/A", "b"]).1,
        Some(vec![(0, Some(1)), (2, None)])
    );
    assert_eq!(select("append", &["name", "/tmp"]).1, Some(vec![]));
}

#[test]
fn authored_navigation_operands_preserve_actual_templates_and_option_ordinals() {
    crate::install_surfaces();
    // Implementation contract: naming.vendor.original-source-navigation
    // docs/design/analysis/name-resolution-proofs/vendor-original-source-navigation.md
    let context = tcl_registry::model::ingress::static_context_for("f5-iapps");
    let select = |head, args: &[InvocationWord<'_>]| {
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(InvocationWord::Literal(head), args),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .and_then(|selected| selected.authored_source_navigation_operand())
    };
    assert_eq!(
        select("source", &[InvocationWord::Literal("a.tcl")]),
        Some(SourceNavigationOperand::File { argument: 0 })
    );
    assert_eq!(
        select(
            "source",
            &[
                InvocationWord::Literal("-encoding"),
                InvocationWord::Literal("utf-8"),
                InvocationWord::Literal("a.tcl")
            ]
        ),
        None
    );
    assert_eq!(
        select(
            "package",
            &[
                InvocationWord::Literal("require"),
                InvocationWord::Literal("-exact"),
                InvocationWord::Literal("P"),
                InvocationWord::Literal("1.0")
            ]
        ),
        Some(SourceNavigationOperand::Package { argument: 2 })
    );
    assert_eq!(
        select(
            "package",
            &[InvocationWord::Literal("require"), InvocationWord::Dynamic]
        ),
        None
    );
    assert_eq!(select("source", &[InvocationWord::Expanded]), None);
    let tmm = tcl_registry::model::ingress::static_context_for("f5-irules");
    let args = [InvocationWord::Literal("a.tcl")];
    assert!(
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            tmm.commands().facts(),
            Some(tmm.context()),
            tcl_registry::InvocationWords::structured(InvocationWord::Literal("source"), &args),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .is_none()
    );
}
#[test]
fn original_package_registration_ordinals_keep_query_and_expansion_distinct() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let select = |arguments: &[InvocationWord<'_>]| {
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(
                InvocationWord::Literal("package"),
                arguments,
            ),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .and_then(|selected| selected.authored_source_package_registration())
    };
    assert_eq!(
        select(&[
            InvocationWord::Literal("ifneeded"),
            InvocationWord::Dynamic,
            InvocationWord::Literal("1.0"),
            InvocationWord::Dynamic
        ]),
        Some((1, 2, 3))
    );
    assert_eq!(
        select(&[
            InvocationWord::Literal("ifneeded"),
            InvocationWord::Literal("p"),
            InvocationWord::Literal("1.0")
        ]),
        None
    );
    assert_eq!(
        select(&[
            InvocationWord::Literal("ifneeded"),
            InvocationWord::Expanded,
            InvocationWord::Literal("1.0"),
            InvocationWord::Dynamic
        ]),
        None
    );
    assert_eq!(
        select(&[
            InvocationWord::Literal("provide"),
            InvocationWord::Literal("p"),
            InvocationWord::Literal("1.0")
        ]),
        None
    );
    let mut malformed = tcl_registry::CommandRegistry::build_default();
    malformed.insert(tcl_registry::CommandSpec {
        name: "register",
        arity: tcl_registry::Arity::exact(3),
        analyser_hook: Some(tcl_registry::hooks::AnalyserHookId::PackageIfneeded),
        arg_roles: &[
            (0, tcl_registry::ArgRole::Name),
            (0, tcl_registry::ArgRole::Value),
            (0, tcl_registry::ArgRole::Body),
        ],
        ..tcl_registry::CommandSpec::DEFAULT
    });
    let arguments = [
        InvocationWord::Literal("p"),
        InvocationWord::Literal("1.0"),
        InvocationWord::Dynamic,
    ];
    assert_eq!(
        malformed
            .resolve_structured_invocation(
                tcl_registry::InvocationWords::structured(
                    InvocationWord::Literal("register"),
                    &arguments
                ),
                None,
            )
            .resolved()
            .and_then(|schema| schema.authored_source_package_registration()),
        None
    );
}

#[test]
fn original_package_reference_distinguishes_provision_query_and_selected_options() {
    crate::install_surfaces();
    // naming.diagnostic.original-package-source-advice
    // docs/design/analysis/name-resolution-proofs/diagnostic-original-package-source-advice.md
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let select = |args: &[InvocationWord<'_>]| {
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(InvocationWord::Literal("package"), args),
            tcl_dialect::model::InvocationRealm::InterpreterRuntime,
        )
        .resolved()
        .and_then(|schema| schema.authored_source_package_reference())
    };
    assert_eq!(
        select(&[
            InvocationWord::Literal("provide"),
            InvocationWord::Literal("csv")
        ]),
        None
    );
    assert_eq!(
        select(&[
            InvocationWord::Literal("provide"),
            InvocationWord::Literal("csv"),
            InvocationWord::Literal("1")
        ]),
        Some(SourcePackageReference {
            kind: SourcePackageReferenceKind::Provide,
            argument: 1
        })
    );
    assert_eq!(
        select(&[
            InvocationWord::Literal("require"),
            InvocationWord::Literal("-exact"),
            InvocationWord::Literal("csv"),
            InvocationWord::Literal("1")
        ]),
        Some(SourcePackageReference {
            kind: SourcePackageReferenceKind::Require,
            argument: 2
        })
    );
    assert_eq!(
        select(&[
            InvocationWord::Literal("provide"),
            InvocationWord::Literal("csv"),
            InvocationWord::Expanded
        ]),
        None
    );
}

#[test]
fn selected_builtin_queries_keep_complete_ordinals_and_options() {
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("tcl8.6");
    let select = |args: &[&str]| {
        tcl_registry::model::resolve_invocation_in_context(
            context.commands().facts(),
            Some(context.context()),
            "package",
            args,
        )
        .and_then(|schema| schema.authored_source_package_query())
    };
    assert_eq!(
        select(&["provide", "Tcl"]),
        Some(SourcePackageQueryInvocation {
            query: SourcePackageQuery::ProvidedVersion,
            arguments: 1..2,
        })
    );
    assert_eq!(
        select(&["require", "Tcl"]),
        Some(SourcePackageQueryInvocation {
            query: SourcePackageQuery::RequiredVersion,
            arguments: 1..2,
        })
    );
    assert_eq!(
        select(&["vsatisfies", "8.6", "8.5", "9"]),
        Some(SourcePackageQueryInvocation {
            query: SourcePackageQuery::VersionSatisfies,
            arguments: 1..4,
        })
    );
    for args in [
        vec!["provide", "Tcl", "8.6"],
        vec!["require", "-exact"],
        vec!["require", "-exact", "Tcl"],
        vec!["require"],
        vec!["provide"],
        vec!["vsatisfies", "8.6"],
    ] {
        assert!(select(&args).is_none(), "{args:?}");
    }
    let expanded = [
        tcl_registry::InvocationWord::Literal("provide"),
        tcl_registry::InvocationWord::Expanded,
    ];
    assert!(
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            context.commands().facts(),
            Some(context.context()),
            tcl_registry::InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("package"),
                &expanded
            ),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .and_then(|schema| schema.authored_source_package_query())
        .is_none()
    );
}
