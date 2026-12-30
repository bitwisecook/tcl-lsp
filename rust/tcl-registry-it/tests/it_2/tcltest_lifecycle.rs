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

use tcl_registry::body_execution::*;
use tcl_registry::{CommandRegistry, InvocationArguments, InvocationWord};

fn contract() -> CapturedLifecycleSpec {
    super::install_surfaces();
    let registry = CommandRegistry::build_default();
    let BodyExecutionSpec::CapturedLifecycle(spec) = registry
        .get("tcltest::test")
        .unwrap()
        .body_execution
        .unwrap()
    else {
        panic!("expected captured lifecycle")
    };
    *spec
}

fn selected(arguments: &[&str]) -> CapturedLifecycleSelection {
    let BodyExecutionSelection::CapturedLifecycle(selected) =
        contract().select(InvocationArguments::literals(arguments))
    else {
        panic!("expected determinate lifecycle")
    };
    selected
}

#[test]
fn semantic_order_and_last_option_value_are_retained() {
    let selected = selected(&[
        "name", "desc", "-cleanup", "cleanup", "-body", "first", "-setup", "setup", "-body", "last",
    ]);
    assert_eq!(selected.setup.unwrap().argument, 7);
    assert_eq!(selected.body.unwrap().argument, 9);
    assert_eq!(selected.cleanup.unwrap().argument, 3);
}

#[test]
fn legacy_and_one_list_forms_retain_operand_origins() {
    assert_eq!(
        selected(&["name", "desc", "body", "result"])
            .body
            .unwrap()
            .argument,
        2
    );
    assert_eq!(
        selected(&["name", "desc", "constraint", "body", "result"])
            .body
            .unwrap()
            .argument,
        3
    );
    let selected = selected(&["name", "desc", "-cleanup cleanup -setup setup -body body"]);
    assert_eq!(
        selected.body.unwrap(),
        BodyOperand {
            argument: 2,
            list_element: Some(5)
        }
    );
    assert_eq!(selected.setup.unwrap().list_element, Some(3));
}

#[test]
fn wrapper_pre_phase_effects_are_shared_by_all_execution_consumers() {
    for arguments in [
        &["name", "desc", "-body", "script", "-setup", "setup"][..],
        &["name", "desc", "script", "result"][..],
        &["name", "desc", "-result", "-constraints"][..],
        &["name", "desc", "-constraints", "{a} b", "-body", "script"][..],
        &["name", "desc", "-output", "expected", "-body", "script"][..],
        &["name", "desc", "-match", "glob", "-body", "script"][..],
        &["name", "desc", "constraints", "script", "result"][..],
    ] {
        assert!(
            !contract().has_unmodelled_pre_phase_effects(InvocationArguments::literals(arguments))
        );
    }
    for arguments in [
        &[
            "name",
            "desc",
            "-constraints",
            "[callback]",
            "-body",
            "script",
        ][..],
        &["name", "desc", "-match", "mine", "-body", "script"][..],
        &["name", "desc", "[callback]", "script", "result"][..],
        &["name", "desc", "-body script -setup setup"][..],
    ] {
        assert!(
            contract().has_unmodelled_pre_phase_effects(InvocationArguments::literals(arguments))
        );
    }
}

#[test]
fn option_like_values_are_data_and_invalid_grammar_never_enters_scripts() {
    assert!(
        selected(&["name", "desc", "-result", "-body"])
            .body
            .is_none()
    );
    for args in [
        &["name", "desc", "-body"][..],
        &["name", "desc", "-invalid", "script"][..],
    ] {
        assert_eq!(
            contract().select(InvocationArguments::literals(args)),
            BodyExecutionSelection::InvalidArguments
        );
    }
}

#[test]
fn computed_script_values_do_not_hide_known_option_grammar() {
    let args = [
        InvocationWord::Literal("name"),
        InvocationWord::Literal("desc"),
        InvocationWord::Literal("-body"),
        InvocationWord::Dynamic,
    ];
    assert!(matches!(
        contract().select(InvocationArguments::structured(&args)),
        BodyExecutionSelection::CapturedLifecycle(_)
    ));
    let unknown = [
        InvocationWord::Literal("name"),
        InvocationWord::Literal("desc"),
        InvocationWord::Dynamic,
        InvocationWord::Literal("script"),
    ];
    assert_eq!(
        contract().select(InvocationArguments::structured(&unknown)),
        BodyExecutionSelection::UnknownArguments
    );
}

#[test]
fn package_hook_contracts_do_not_guess_a_release_boundary() {
    assert_eq!(
        contract().hook_policy(Some("2.3.8")),
        BodyHookPolicy::Disabled
    );
    assert_eq!(
        contract().hook_policy(Some("2.5.11")),
        BodyHookPolicy::OptionalOverride
    );
    assert_eq!(
        contract().hook_policy(Some("2.4.0")),
        BodyHookPolicy::Unknown
    );
    assert_eq!(contract().required_absent_hooks(Some("2.3.8")).len(), 0);
    assert_eq!(contract().required_absent_hooks(None).len(), 3);
}

#[test]
fn package_repetition_is_independent_of_core_and_unknown_versions() {
    assert_eq!(contract().repetition(Some("2.5.11")), BodyRepetition::Once);
    for version in ["2.6.0", "2.6.1"] {
        assert_eq!(
            contract().repetition(Some(version)),
            BodyRepetition::MayRepeat
        );
    }
    assert_eq!(contract().repetition(None), BodyRepetition::MayRepeat);
    assert_eq!(
        contract().repetition(Some("future")),
        BodyRepetition::MayRepeat
    );
}

#[test]
fn an_error_is_accepted_by_its_return_code_or_its_error_code() {
    let admits = |options: &[&str]| {
        let words = [&["name", "desc", "-body", "b"], options].concat();
        contract().admits_error(InvocationArguments::literals(&words))
    };
    for options in [
        &["-returnCodes", "error"][..],
        &["-returnCodes", "Error"],
        &["-returnCodes", "ok 1"],
        &["-errorCode", "TCL WRONGARGS"],
        &["-returnCodes", "ok", "-returnCodes", "error"],
    ] {
        assert!(admits(options), "{options:?}");
    }
    for options in [
        &[][..],
        &["-returnCodes", "ok"],
        &["-returnCodes"],
        &["-errorCode", "*"],
        &["-returnCodes", "error", "-returnCodes", "ok"],
    ] {
        assert!(!admits(options), "{options:?}");
    }
}
