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

use tcl_registry::body_execution::BodyOperand;
use tcl_registry::{CaseListSpec, InvocationArguments};
#[test]
fn dynamic_subject_layout_keeps_options_and_authored_no_match_paths() {
    super::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let spec = registry.get("switch").unwrap();
    let options = spec.options.iter().collect::<Vec<_>>();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    for (clause_list, no_match) in [
        ("a {set x 1}", true),
        ("a {set x 1} default {set x 2}", false),
        ("default {set x 1} a {set x 2}", true),
    ] {
        let words = [
            tcl_registry::InvocationWord::Literal("--"),
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal(clause_list),
        ];
        let selection = spec
            .case_list
            .unwrap()
            .possible_body_operands(
                InvocationArguments::structured(&words).with_dialect(dialect),
                &options,
            )
            .unwrap();
        assert!(!selection.selection_unknown, "{clause_list}");
        assert_eq!(selection.no_match_possible, no_match, "{clause_list}");
        assert!(selection.bodies.iter().all(|body| body.argument == 2));
        assert!(
            selection
                .patterns
                .iter()
                .all(|pattern| pattern.argument == 2)
        );
        assert_eq!(selection.patterns[0].list_element, Some(0));
        if clause_list.contains("default") {
            assert_eq!(selection.patterns[1].list_element, Some(2));
        }
    }
    let event_spec = tcl_registry::CaseListSpec::EXPECT;
    let words = ["default {set x 1}"];
    let selection = event_spec
        .possible_body_operands(
            InvocationArguments::literals(&words).with_dialect(dialect),
            &[],
        )
        .unwrap();
    assert!(
        selection.no_match_possible,
        "event keyword does not imply exhaustive input matching"
    );
}

#[test]
fn possible_case_subject_does_not_close_native_option_selection() {
    // naming.source.original-editor-body-structure
    // docs/design/analysis/name-resolution-proofs/original-editor-body-structure.md
    // The original subject branch is conditional; it cannot select an
    // unreadable option or provide a definite Native invocation layout.
    use tcl_registry::InvocationWord::{Dynamic, Literal};
    super::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    let options = registry
        .get("switch")
        .unwrap()
        .options
        .iter()
        .collect::<Vec<_>>();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_4);
    let words = [Literal("-regexp"), Dynamic, Literal("a {BODY}")];
    let possible = CaseListSpec::SWITCH
        .possible_body_operands(
            InvocationArguments::structured(&words).with_dialect(dialect),
            &options,
        )
        .unwrap();
    assert!(possible.selection_unknown);
    assert_eq!(possible.bodies[0].argument, 2);
    assert!(
        CaseListSpec::SWITCH
            .invocation_values(
                &[Some("-regexp"), None, Some("a {BODY}")],
                &options,
                dialect.authoring_query(),
            )
            .is_none()
    );
    assert!(
        CaseListSpec::SWITCH
            .source_invocation_values(
                &[None, None, Some("a {BODY}")],
                &options,
                dialect.authoring_query(),
            )
            .is_none(),
        "an unknown active prefix cannot close selected source positions"
    );
}

#[test]
fn dynamic_subject_list_bodies_keep_list_element_identity() {
    super::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let spec = registry.get("switch").unwrap();
    let values = [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("loud {set debug 1} default {set debug 0}"),
    ];
    let arguments = InvocationArguments::structured(&values).with_dialect(
        tcl_native_model::InvocationDialect::of_profile(tcl_dialect::DialectProfile::irules()),
    );
    let selected = spec
        .case_list
        .unwrap()
        .possible_body_operands(arguments, &spec.options.iter().collect::<Vec<_>>())
        .unwrap();
    assert!(selected.selection_unknown);
    assert_eq!(
        selected.bodies,
        vec![
            BodyOperand {
                argument: 1,
                list_element: Some(1)
            },
            BodyOperand {
                argument: 1,
                list_element: Some(3)
            },
        ]
    );
}
#[test]
fn malformed_and_fallthrough_lists_share_authored_clause_grammar() {
    super::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let spec = registry.get("switch").unwrap();
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V8_6);
    for text in ["a {set x 1} dangling", "a -"] {
        let words = ["x", text];
        assert!(
            spec.case_list
                .unwrap()
                .possible_body_operands(
                    InvocationArguments::literals(&words).with_dialect(dialect),
                    &spec.options.iter().collect::<Vec<_>>()
                )
                .is_none()
        );
    }
    let words = ["x", "a - b {set x 1}"];
    let selection = spec
        .case_list
        .unwrap()
        .possible_body_operands(
            InvocationArguments::literals(&words).with_dialect(dialect),
            &spec.options.iter().collect::<Vec<_>>(),
        )
        .unwrap();
    assert_eq!(
        selection.bodies,
        vec![BodyOperand {
            argument: 1,
            list_element: Some(3)
        }]
    );
}

#[test]
fn dynamic_two_argument_subject_uses_the_selected_optionless_protocol() {
    super::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let spec = registry.get("switch").unwrap();
    let words = [
        tcl_registry::InvocationWord::Dynamic,
        tcl_registry::InvocationWord::Literal("default {set x 1}"),
    ];
    for version in tcl_dialect::TclVersion::ALL {
        let selected = spec
            .case_list
            .unwrap()
            .possible_body_operands(
                InvocationArguments::structured(&words)
                    .with_dialect(tcl_native_model::InvocationDialect::for_version(version)),
                &spec.options.iter().collect::<Vec<_>>(),
            )
            .unwrap();
        assert_eq!(
            selected.selection_unknown,
            version == tcl_dialect::TclVersion::V8_4,
            "{version:?}"
        );
        assert_eq!(selected.bodies.len(), 1);
    }
    assert!(
        spec.case_list
            .unwrap()
            .possible_body_operands(
                InvocationArguments::structured(&words),
                &spec.options.iter().collect::<Vec<_>>(),
            )
            .is_none()
    );
}

#[test]
fn a_mode_option_before_the_marker_keeps_the_subject_selection_known() {
    super::install_surfaces();
    // tclsh 8.4.20/8.5.19/8.6.18/9.0.4/9.1.0: `switch -exact -- $x {...}`
    // reads `$x` as the subject whatever its value, so the layout is known.
    // Without `--`, 8.4 reads a dash-led `$x` as an option (`bad option`).
    for dialect_name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let registry = tcl_registry::model::ingress::static_context_for(dialect_name).commands();
        let spec = registry.get("switch").unwrap();
        let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
        let options = spec.options.iter().collect::<Vec<_>>();
        let words = [
            tcl_registry::InvocationWord::Literal("-exact"),
            tcl_registry::InvocationWord::Literal("--"),
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("add {set r 1} default {set r 0}"),
        ];
        let selected = spec
            .case_list
            .unwrap()
            .possible_body_operands(
                InvocationArguments::structured(&words).with_dialect(dialect),
                &options,
            )
            .expect("bodies");
        assert!(!selected.selection_unknown, "{dialect_name}");
        let unmarked = [
            tcl_registry::InvocationWord::Literal("-exact"),
            tcl_registry::InvocationWord::Dynamic,
            tcl_registry::InvocationWord::Literal("add {set r 1}"),
        ];
        let selected = spec
            .case_list
            .unwrap()
            .possible_body_operands(
                InvocationArguments::structured(&unmarked).with_dialect(dialect),
                &options,
            )
            .expect("bodies");
        // tclsh 8.5.19-9.1.0 reserve the last two words, so the unmarked
        // subject is the subject; 8.4.20 raises `bad option` for x=-glob.
        assert_eq!(
            selected.selection_unknown,
            dialect_name == "tcl8.4",
            "{dialect_name}: an unmarked dynamic subject"
        );
    }
}
