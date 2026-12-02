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

//! Variable read and write projections of a call.

use tcl_registry::{InvocationWords, VariableWriteProjection, registry::CommandRegistry};

#[test]
fn variable_effect_footprints_keep_actual_availability_over_argument_dialect() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    // This is authored metadata, not a Native read/store or command result.
    let mut registry = CommandRegistry::build_default();
    registry.insert(tcl_registry::CommandSpec {
        name: "gated-write",
        surface: registry.get("dict").unwrap().surface,
        ..registry.get("set").unwrap().clone()
    });
    let store = std::sync::Arc::new(registry);
    let arguments = [
        tcl_registry::InvocationWord::Literal("$scalar(open"),
        tcl_registry::InvocationWord::Literal("VALUE"),
    ];
    let words = tcl_registry::InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("gated-write"),
        &arguments,
    )
    .with_profile(tcl_dialect::DialectProfile::find("tcl8.6"));
    for (environment, available) in [("tcl8.4", false), ("tcl9.0", true)] {
        let context = tcl_registry::model::ingress::static_context_for(environment)
            .with_command_store(std::sync::Arc::clone(&store));
        let projection = store.variable_write_projection_in_resolved_context(
            context.context(),
            words,
            tcl_dialect::model::InvocationRealm::RuleLoader,
        );
        assert_eq!(
            projection
                .literal_names
                .contains(&"$scalar(open".to_owned()),
            available,
            "{environment}"
        );
        assert_eq!(
            projection.opaque_variable_frame, !available,
            "{environment}"
        );
    }
}

#[test]
fn variable_write_projection_keeps_repeated_literal_targets() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let arguments = [
        tcl_registry::InvocationWord::Literal("{(a)(b)}"),
        tcl_registry::InvocationWord::Literal("ab"),
        tcl_registry::InvocationWord::Literal("whole"),
        tcl_registry::InvocationWord::Literal("first"),
        tcl_registry::InvocationWord::Literal("second"),
    ];
    let projection = reg.variable_write_projection(InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("regexp"),
        &arguments,
    ));

    assert_eq!(projection.literal_names, ["whole", "first", "second"]);
    assert!(!projection.opaque_variable_frame);
}

#[test]
fn variable_write_projection_respects_registry_write_arity_floor() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    for (head, arguments) in [
        (
            "::regexp",
            vec![
                tcl_registry::InvocationWord::Dynamic,
                tcl_registry::InvocationWord::Dynamic,
            ],
        ),
        (
            "::regsub",
            vec![
                tcl_registry::InvocationWord::Dynamic,
                tcl_registry::InvocationWord::Dynamic,
                tcl_registry::InvocationWord::Dynamic,
            ],
        ),
    ] {
        let projection = reg.variable_write_projection(InvocationWords::structured(
            tcl_registry::InvocationWord::Literal(head),
            &arguments,
        ));
        assert_eq!(projection, VariableWriteProjection::default(), "{head}");
    }

    let arguments = [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Dynamic,
    ];
    let projection = reg.variable_write_projection(InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("::regexp"),
        &arguments,
    ));
    assert_eq!(projection.literal_names.len(), 0);
    assert!(projection.opaque_variable_frame);
}

#[test]
fn variable_write_projection_marks_dynamic_targets_and_argv_opaque() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    for arguments in [
        vec![
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("value"),
        ],
        vec![tcl_registry::InvocationWord::Expanded],
    ] {
        let projection = reg.variable_write_projection(InvocationWords::structured(
            tcl_registry::InvocationWord::Literal("set"),
            &arguments,
        ));
        assert_eq!(projection.literal_names.len(), 0);
        assert!(projection.opaque_variable_frame);
    }
}

#[test]
fn variable_write_projection_marks_computed_heads_opaque() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let no_arguments = [];
    for head in [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Expanded,
        tcl_registry::InvocationWord::Opaque,
    ] {
        let projection =
            reg.variable_write_projection(InvocationWords::structured(head, &no_arguments));
        assert_eq!(projection.literal_names.len(), 0);
        assert!(projection.opaque_variable_frame);
    }
}

#[test]
fn variable_write_projection_distinguishes_aliases_from_value_writes() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    for version in tcl_dialect::TclVersion::ALL {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        for (head, arguments) in [
            (
                "global",
                vec![tcl_registry::InvocationWord::Literal("item")],
            ),
            (
                "upvar",
                vec![
                    tcl_registry::InvocationWord::Literal("1"),
                    tcl_registry::InvocationWord::Literal("outer"),
                    tcl_registry::InvocationWord::Literal("local"),
                ],
            ),
            (
                "trace",
                vec![
                    tcl_registry::InvocationWord::Literal("add"),
                    tcl_registry::InvocationWord::Literal("variable"),
                    tcl_registry::InvocationWord::Literal("item"),
                    tcl_registry::InvocationWord::Literal("write"),
                    tcl_registry::InvocationWord::Literal("callback"),
                ],
            ),
        ] {
            let projection = reg.variable_write_projection(
                InvocationWords::structured(
                    tcl_registry::InvocationWord::Literal(head),
                    &arguments,
                )
                .with_dialect(dialect),
            );
            assert_eq!(projection, VariableWriteProjection::default(), "{head}");
        }

        let arguments = [
            tcl_registry::InvocationWord::Literal("first"),
            tcl_registry::InvocationWord::Literal("value"),
            tcl_registry::InvocationWord::Literal("declared_only"),
        ];
        let projection = reg.variable_write_projection(
            InvocationWords::structured(
                tcl_registry::InvocationWord::Literal("variable"),
                &arguments,
            )
            .with_dialect(dialect),
        );
        assert_eq!(projection.literal_names, ["first"]);
        assert!(!projection.opaque_variable_frame);
    }
    let unknown = [tcl_registry::InvocationWord::Literal("item")];
    let projection = reg.variable_write_projection(InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("global"),
        &unknown,
    ));
    assert_eq!(projection.literal_names.len(), 0);
    assert!(
        projection.opaque_variable_frame,
        "missing alias naming policy remains unknown"
    );
}

#[test]
fn variable_write_projection_does_not_infer_roles_from_an_unrelated_resolver() {
    super::install_surfaces();
    let reg = CommandRegistry::build_default();
    let arguments = [tcl_registry::InvocationWord::Dynamic];
    let projection = reg.variable_write_projection(InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("puts"),
        &arguments,
    ));
    assert_eq!(projection, VariableWriteProjection::default());
}

/// An unbind reads its place's existence: the
/// read projection names a destroyer's targets, past `-nocomplain` and
/// `--`, where the write projection names none, and a substituted target
/// widens the frame.
#[test]
fn variable_read_projection_names_a_destroyers_targets() {
    super::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    let reg = CommandRegistry::build_default();
    for (arguments, expected) in [
        (vec![Literal("x")], vec!["x"]),
        (
            vec![
                Literal("-nocomplain"),
                Literal("--"),
                Literal("a"),
                Literal("b"),
            ],
            vec!["a", "b"],
        ),
    ] {
        let words = InvocationWords::structured(Literal("unset"), &arguments);
        assert_eq!(reg.variable_read_projection(words).literal_names, expected);
        assert_eq!(
            reg.variable_write_projection(words),
            VariableWriteProjection::default()
        );
    }
    let computed = [Dynamic];
    let projection =
        reg.variable_read_projection(InvocationWords::structured(Literal("unset"), &computed));
    assert_eq!(projection.literal_names.len(), 0);
    assert!(projection.opaque_variable_frame);
    let query = [Literal("exists"), Literal("x")];
    assert_eq!(
        reg.variable_read_projection(InvocationWords::structured(Literal("info"), &query))
            .literal_names,
        vec!["x"]
    );
}
