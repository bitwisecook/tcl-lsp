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

use tcl_registry::source_name_ownership::{SourceNameOwnershipPurpose, SourceRolePurpose};

#[test]
fn trace_registration_source_exclusion_keeps_subject_ingress_and_existing_purposes() {
    use tcl_registry::InvocationWord::{Dynamic, KnownBytes, Literal};
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let context = tcl_registry::model::ingress::context_for_profile(profile);
    let dialect = tcl_native_model::InvocationDialect::of_profile(profile);
    for (target, expected, opaque) in [
        (Literal("local"), vec!["local"], false),
        (Literal("other"), vec!["other"], false),
        (Literal("local(key)"), vec!["local"], false),
        (KnownBytes(b"local\0tail"), vec!["local"], false),
        (Literal("local\0tail"), Vec::new(), true),
        (Dynamic, Vec::new(), true),
    ] {
        let arguments = [
            Literal("add"),
            Literal("variable"),
            target,
            Literal("write"),
            Literal("callback"),
        ];
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(Literal("trace"), &arguments)
                    .with_dialect(dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let schema = selected.resolved().unwrap();
        let old = schema.authored_source_name_ownership(
            SourceRolePurpose::Original,
            SourceNameOwnershipPurpose::ScopeAliases,
        );
        assert!(
            old.bindings.is_empty(),
            "existing alias-only purpose: {target:?}"
        );
        let selected = schema.authored_source_name_ownership(
            SourceRolePurpose::Original,
            SourceNameOwnershipPurpose::ScopeAliasesAndTraceRegistrations,
        );
        assert_eq!(selected.bindings, expected, "{target:?}");
        assert_eq!(selected.opaque, opaque, "{target:?}");
    }
    for arguments in [
        vec![
            Literal("add"),
            Literal("command"),
            Literal("local"),
            Literal("rename"),
            Literal("callback"),
        ],
        vec![
            Literal("remove"),
            Literal("variable"),
            Literal("local"),
            Literal("write"),
            Literal("callback"),
        ],
    ] {
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                tcl_registry::InvocationWords::structured(Literal("trace"), &arguments)
                    .with_dialect(dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            );
        let selected = selected.resolved().unwrap().authored_source_name_ownership(
            SourceRolePurpose::Original,
            SourceNameOwnershipPurpose::ScopeAliasesAndTraceRegistrations,
        );
        assert!(
            selected.bindings.is_empty(),
            "a non-registration has no variable registration subject"
        );
        assert!(!selected.opaque);
    }
}

#[test]
fn nominal_command_hazards_keep_literal_source_ordinals_without_availability() {
    use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal};
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("f5-irules");
    for (arguments, expected) in [
        (
            vec![Literal("pool"), Literal("moved")],
            vec![(0, b"pool".as_slice()), (1, b"moved".as_slice())],
        ),
        (
            vec![Dynamic, Literal("moved")],
            vec![(1, b"moved".as_slice())],
        ),
        (vec![Literal("pool"), Dynamic], Vec::new()),
        (vec![Expanded, Literal("moved")], Vec::new()),
    ] {
        let words = tcl_registry::InvocationWords::structured(Literal("rename"), &arguments);
        assert!(
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                context.commands().facts(),
                Some(context.context()),
                words,
                tcl_dialect::model::InvocationRealm::RuleLoader,
            )
            .resolved()
            .is_none()
        );
        let hazards = context
            .commands()
            .nominal_source_command_name_hazards(words);
        assert_eq!(
            hazards
                .iter()
                .map(|hazard| (hazard.argument(), hazard.name()))
                .collect::<Vec<_>>(),
            expected
        );
        assert!(hazards.iter().all(|hazard| std::ptr::eq(
            hazard.descriptor(),
            context.commands().get("rename").unwrap()
        )));
    }
}

#[test]
fn nominal_alias_replacements_keep_original_target_and_prefix_ordinals() {
    use tcl_registry::InvocationWord::{Dynamic, Expanded, Literal};
    crate::install_surfaces();
    let context = tcl_registry::model::ingress::static_context_for("f5-irules");
    for (arguments, replacement) in [
        (
            vec![
                Literal("alias"),
                Literal(""),
                Literal("members"),
                Literal(""),
                Literal("active_members"),
                Literal("-list"),
            ],
            true,
        ),
        (
            vec![
                Literal("alias"),
                Literal(""),
                Literal("members"),
                Literal(""),
                Dynamic,
            ],
            false,
        ),
        (
            vec![
                Literal("alias"),
                Literal(""),
                Literal("members"),
                Literal(""),
                Literal("active_members"),
                Dynamic,
            ],
            false,
        ),
        (
            vec![
                Literal("alias"),
                Literal(""),
                Literal("members"),
                Literal("child"),
                Literal("active_members"),
            ],
            false,
        ),
        (
            vec![
                Literal("alias"),
                Literal(""),
                Literal("members"),
                Literal(""),
                Literal("active_members"),
                Expanded,
            ],
            false,
        ),
    ] {
        let hazards = context.commands().nominal_source_command_name_hazards(
            tcl_registry::InvocationWords::structured(Literal("interp"), &arguments),
        );
        assert!(hazards.iter().all(|hazard| hazard.name() == b"members"));
        let actual = hazards
            .first()
            .and_then(|hazard| hazard.alias_replacement());
        assert_eq!(actual.is_some(), replacement, "{arguments:?}");
        if let Some(actual) = actual {
            assert_eq!(actual.target_argument(), 4);
            assert_eq!(actual.prefix_arguments(), &[5]);
        }
    }
}

#[test]
fn original_source_roles_keep_empty_and_literal_dollar_read_write_names() {
    crate::install_surfaces();
    // experiments/name-handling/results/ssa-empty-read-write-names/results.json
    // experiments/name-handling/results/variable-protection-owner-20261014/oracles/observations.json
    for environment in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jimtcl"] {
        let context = tcl_registry::model::ingress::resolve_environment(environment)
            .default_context_registry();
        for (head, arguments, writes, reads) in [
            ("set", vec!["", "VALUE"], vec![""], vec![]),
            ("set", vec![""], vec![], vec![""]),
            ("foreach", vec!["{}", "VALUE", ""], vec![""], vec![]),
            (
                "foreach",
                vec!["{$name}", "VALUE", ""],
                vec!["$name"],
                vec![],
            ),
            ("set", vec!["$counter", "VALUE"], vec!["$counter"], vec![]),
            ("set", vec!["$counter"], vec![], vec!["$counter"]),
        ] {
            let arguments = arguments
                .iter()
                .map(|value| tcl_registry::InvocationWord::Literal(value))
                .collect::<Vec<_>>();
            let selected =
                tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                    context.commands().facts(),
                    Some(context.context()),
                    tcl_registry::InvocationWords::structured(
                        tcl_registry::InvocationWord::Literal(head),
                        &arguments,
                    )
                    .with_profile(context.commands().profile()),
                    tcl_dialect::model::InvocationRealm::RuleLoader,
                );
            let schema = selected.resolved().expect("available original descriptor");
            let names = schema.authored_source_name_ownership(
                SourceRolePurpose::Original,
                SourceNameOwnershipPurpose::BindingsOrNameReads,
            );
            assert_eq!(
                names.bindings, writes,
                "{environment}: {head} {arguments:?}"
            );
            assert_eq!(
                names.by_name_reads, reads,
                "{environment}: {head} {arguments:?}"
            );
        }
    }
}
