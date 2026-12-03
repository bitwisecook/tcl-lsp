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

use tcl_registry::InvocationWord::{Dynamic, Literal};

type ChannelConfigurationCase = (
    &'static str,
    Vec<tcl_registry::InvocationWord<'static>>,
    Option<(usize, usize)>,
);

fn original_channel_configuration_cases() -> [ChannelConfigurationCase; 4] {
    [
        (
            "fconfigure",
            vec![
                Dynamic,
                Literal("-enc"),
                Literal("binary"),
                Literal("-trans"),
                Literal("crlf"),
            ],
            Some((2, 4)),
        ),
        (
            "chan",
            vec![
                Literal("configure"),
                Dynamic,
                Literal("-encoding"),
                Literal("binary"),
                Literal("-translation"),
                Literal("crlf"),
            ],
            Some((3, 5)),
        ),
        (
            "fconfigure",
            vec![
                Dynamic,
                Literal("-encoding"),
                Literal("binary"),
                Literal("-translation"),
                Dynamic,
            ],
            Some((2, 4)),
        ),
        (
            "fconfigure",
            vec![
                Dynamic,
                Literal("-encoding"),
                Literal("binary"),
                Literal("-translation"),
                Literal("crlf"),
                Dynamic,
                Dynamic,
            ],
            None,
        ),
    ]
}

#[test]
fn original_channel_configuration_requires_its_descriptor_and_admitted_option_topology() {
    super::install_surfaces();
    // naming.diagnostic.registry-source-ownership
    // docs/design/analysis/name-resolution-proofs/diagnostic-registry-source-ownership.md
    let current =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let older = tcl_registry::model::ingress::static_context_for("tcl8.4")
        .with_command_store(std::sync::Arc::clone(current.commands()));
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    for (command, arguments, expected) in original_channel_configuration_cases() {
        let selected =
            tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
                current.commands().facts(),
                Some(current.context()),
                tcl_registry::InvocationWords::structured(Literal(command), &arguments)
                    .with_dialect(dialect),
                tcl_dialect::model::InvocationRealm::RuleLoader,
            )
            .resolved()
            .unwrap();
        let layout = selected
            .authored_source_channel_configuration()
            .map(|layout| (layout.encoding, layout.translation));
        assert_eq!(layout, expected, "{command} {arguments:?}");
    }
    let arguments = [
        Literal("configure"),
        Dynamic,
        Literal("-encoding"),
        Literal("binary"),
        Literal("-translation"),
        Literal("crlf"),
    ];
    assert!(
        tcl_registry::model::assembly::resolve_structured_invocation_in_resolved_context(
            older.commands().facts(),
            Some(older.context()),
            tcl_registry::InvocationWords::structured(Literal("chan"), &arguments)
                .with_dialect(dialect),
            tcl_dialect::model::InvocationRealm::RuleLoader,
        )
        .resolved()
        .is_none()
    );
    let mut registry = current
        .commands()
        .project_for_profile(tcl_dialect::DialectProfile::find("tcl8.6").unwrap());
    let mut generic = registry.get("fconfigure").unwrap().clone();
    generic.name = "generic_channel";
    generic.channel_configuration = None;
    registry.insert(generic);
    let arguments = [
        Dynamic,
        Literal("-encoding"),
        Literal("binary"),
        Literal("-translation"),
        Literal("crlf"),
    ];
    let selected = registry
        .resolve_structured_invocation(
            tcl_registry::InvocationWords::structured(Literal("generic_channel"), &arguments)
                .with_dialect(dialect),
            dialect.authoring_query(),
        )
        .resolved()
        .unwrap();
    assert!(
        selected
            .authored_source_descriptors()
            .command
            .arg_roles
            .iter()
            .any(|(_, role)| *role == tcl_registry::ArgRole::Channel)
    );
    assert!(
        selected.authored_source_channel_configuration().is_none(),
        "channel argument role does not donate configuration semantics"
    );
}
