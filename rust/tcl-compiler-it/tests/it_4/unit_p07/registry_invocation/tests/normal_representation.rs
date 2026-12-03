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

//! Normal representation and taint: handler proofs, value contracts and pattern layouts.

use super::*;
use tcl_compiler::command_binding::ir::CommandTokens;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

#[test]
fn normal_ensemble_leaf_requires_the_actual_release_worker() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
        for (command, introduced) in [
            ("string toupper hello", "tcl8.5"),
            ("binary format a* hello", "tcl8.6"),
        ] {
            let worker = if command.starts_with("string") {
                "::tcl::string::toupper"
            } else {
                "::tcl::binary::format"
            };
            for replaced in [false, true] {
                let source = if replaced {
                    format!(
                        "namespace eval ::tcl::string {{}}; namespace eval ::tcl::binary {{}}; proc {worker} args {{return CUSTOM}}; {command}"
                    )
                } else {
                    command.to_owned()
                };
                let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse(
                    &source,
                    config,
                    registry.facts(),
                );
                let segment = tcl_source::segment::segment_commands_with_offset_and_config(
                    &source, 0, config,
                )
                .pop()
                .unwrap();
                let tokens = CommandTokens::from_segmented(
                    &tcl_lexer::SourceMap::new(&source),
                    config,
                    &segment,
                )
                .with_source_binding(
                    bindings.invocation_at_source("ignored", segment.span.start()),
                );
                let expects_worker = profile != "jim" && profile >= introduced;
                assert_eq!(
                    normal_representation_invocation(registry.facts(), None, &tokens).is_some(),
                    !replaced || !expects_worker,
                    "{profile}: {source}"
                );
            }
        }
    }
}

#[test]
fn f5_value_provider_proves_normal_representation_without_c_workers() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for command in ["string toupper hello", "binary format a* hello"] {
        let tokens = f5_source_tokens(command);
        assert!(resolved_tokens_invocation(registry.facts(), None, &tokens).is_none());
        assert!(normal_representation_invocation(registry.facts(), None, &tokens).is_some());
        let replaced = f5_source_tokens(&format!(
            "proc {} args {{return CUSTOM}}; {command}",
            command.split_whitespace().next().unwrap()
        ));
        assert!(normal_representation_invocation(registry.facts(), None, &replaced).is_none());
    }
    let tokens = f5_source_tokens_in_realm(
        "namespace eval ::tcl::string {}; proc ::tcl::string::toupper args {return CUSTOM}; string toupper hello",
        tcl_dialect::model::InvocationRealm::InterpreterRuntime,
    );
    assert!(normal_representation_invocation(registry.facts(), None, &tokens).is_some());
    let malformed =
        f5_source_tokens("proc ::tcl::string::toupper args {return CUSTOM}; string toupper hello");
    assert!(normal_representation_invocation(registry.facts(), None, &malformed).is_none());
}

#[test]
fn normal_completion_retains_handler_return_without_licensing_unknown_compilation() {
    crate::install_surfaces();
    let f5 = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let tokens = f5_source_tokens("return VALUE");
    assert!(!normal_handler_completion_route(f5.facts(), None, &tokens).normal_possible());
    assert!(resolved_tokens_invocation(f5.facts(), None, &tokens).is_none());
    assert!(
        tokens
            .source_binding()
            .unwrap()
            .compiled_execution_unknown()
    );
    let replaced = f5_source_tokens("proc return args {set x CUSTOM}; return VALUE");
    assert!(normal_handler_completion_route(f5.facts(), None, &replaced).normal_possible());
    let c = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let tokens = last_source_tokens("return VALUE");
    assert!(!normal_handler_completion_route(c.facts(), None, &tokens).normal_possible());
    assert!(resolved_tokens_invocation(c.facts(), None, &tokens).is_some());
}

#[test]
fn f5_connection_controls_preserve_following_normal_return_identity() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for command in ["drop", "discard", "reject", "DNS::return"] {
        let tokens = f5_source_tokens(&format!("{command}; return"));
        assert!(
            !normal_handler_completion_route(registry.facts(), None, &tokens).normal_possible(),
            "{command}"
        );
        assert!(resolved_tokens_invocation(registry.facts(), None, &tokens).is_none());
        assert!(
            tokens
                .source_binding()
                .unwrap()
                .compiled_execution_unknown()
        );
    }
    let replaced = f5_source_tokens("proc drop {} {proc return args {set x CUSTOM}}; drop; return");
    assert!(normal_handler_completion_route(registry.facts(), None, &replaced).normal_possible());
}

#[test]
fn representation_contract_preserves_handler_proof_without_opcode_proof() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let tokens = f5_source_tokens("llength {a b}");
    assert!(resolved_tokens_invocation(registry.facts(), None, &tokens).is_none());
    let normal = normal_representation_invocation(registry.facts(), None, &tokens).unwrap();
    assert_eq!(normal.argument_literal(0).as_deref(), Some("a b"));
    assert_eq!(
        normal.argument_type_hint(0).unwrap().expected,
        Some(tcl_registry::TclType::List)
    );
    assert!(
        tokens
            .source_binding()
            .unwrap()
            .compiled_execution_unknown()
    );
}

#[test]
fn unavailable_f5_string_member_cannot_donate_a_value_handler_contract() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let tokens = f5_source_tokens("string cat a b");
    assert!(normal_representation_invocation(registry.facts(), None, &tokens).is_none());
}

#[test]
fn unavailable_f5_binary_member_cannot_donate_a_value_handler_contract() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let tokens = f5_source_tokens("binary encode hex DATA");
    assert!(normal_representation_invocation(registry.facts(), None, &tokens).is_none());
}

#[test]
fn normal_assignment_keeps_value_words_without_an_opcode_or_custom_handler_proof() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let tokens = f5_source_tokens("set p [TCP::payload]");
    let normal = normal_representation_invocation(registry.facts(), None, &tokens).unwrap();
    let assignment = normal.value_assignment().unwrap();
    assert_eq!(assignment.name, "p");
    assert_eq!(assignment.value, tokens.words()[2]);
    assert!(resolved_tokens_invocation(registry.facts(), None, &tokens).is_none());
    for source in ["set p", "proc set args {return CUSTOM}; set p value"] {
        let tokens = f5_source_tokens(source);
        assert!(
            normal_representation_invocation(registry.facts(), None, &tokens)
                .and_then(|normal| normal.value_assignment())
                .is_none()
        );
    }
}

#[test]
fn representation_contract_declines_replaced_and_unproved_handlers() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for source in [
        "proc llength args {return CUSTOM}; llength {a b}",
        "set selected mystery; $selected {a b}",
    ] {
        let tokens = f5_source_tokens(source);
        assert!(normal_representation_invocation(registry.facts(), None, &tokens).is_none());
    }
}

#[test]
fn normal_taint_source_properties_require_the_selected_getter() {
    use tcl_registry::taint::TaintColour;
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let getter = f5_source_tokens("HTTP::uri");
    let source = normal_taint_invocation(registry.facts(), None, &getter).unwrap();
    let colour = source.source_colour().unwrap();
    assert!(colour.contains(TaintColour::TAINTED | TaintColour::PATH_PREFIXED));
    assert!(resolved_tokens_invocation(registry.facts(), None, &getter).is_none());

    let setter = f5_source_tokens("HTTP::uri /changed");
    let colour = normal_taint_invocation(registry.facts(), None, &setter)
        .unwrap()
        .source_colour()
        .unwrap();
    assert!(colour.contains(TaintColour::TAINTED));
    assert!(!colour.contains(TaintColour::PATH_PREFIXED));
}

#[test]
fn compiled_dynamic_regexp_pattern_retains_its_original_operand_slot() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let registry = tcl_registry::model::ingress::static_context_for(profile).commands();
        let cu = tcl_compiler::compilation_unit::CompilationUnit::build_for(
            "proc p {pattern subject} {regexp $pattern $subject}",
            registry.facts(),
            false,
        );
        let statement = &cu
            .ir_module
            .procedures
            .get(&fixture_id(&cu.ir_module.procedures, "::p"))
            .expect("authored fixture body")
            .body
            .statements[0];
        let tokens = statement.tokens().unwrap();
        let normal = normal_representation_invocation(registry.facts(), None, tokens).unwrap();
        assert_eq!(
            normal.pattern_source_argument_index(registry.facts()),
            (profile != "tcl8.4").then_some(0),
            "{profile}"
        );
    }
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let tokens = last_source_tokens("regexp -about aa");
    assert_eq!(
        normal_representation_invocation(registry.facts(), None, &tokens)
            .unwrap()
            .pattern_source_argument_index(registry.facts()),
        Some(1)
    );
}

#[test]
fn normal_taint_numeric_results_do_not_require_opcode_proof() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    let tokens = f5_source_tokens("string length VALUE");
    assert!(resolved_tokens_invocation(registry.facts(), None, &tokens).is_none());
    assert!(
        normal_taint_invocation(registry.facts(), None, &tokens)
            .unwrap()
            .is_sanitiser()
    );
    let replaced = f5_source_tokens("proc string args {return CUSTOM}; string length VALUE");
    assert!(normal_taint_invocation(registry.facts(), None, &replaced).is_none());
}

#[test]
fn normal_taint_transform_requires_frozen_mapping_values() {
    use tcl_registry::taint::TaintColour;
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for source in [
        r#"string map {"\r" "" "\n" ""} VALUE"#,
        r#"set mapping {"\r" "" "\n" ""}; string map -nocase $mapping VALUE"#,
    ] {
        let tokens = f5_source_tokens(source);
        assert!(resolved_tokens_invocation(registry.facts(), None, &tokens).is_none());
        assert_eq!(
            normal_taint_invocation(registry.facts(), None, &tokens)
                .unwrap()
                .transform_colour(),
            Some(TaintColour::CRLF_FREE),
            "{source}"
        );
    }
    for source in [
        r#"set mapping [HTTP::uri]; string map $mapping {"\r" "" "\n" ""}"#,
        r#"string map {"\r" "" "\n" "x\ny"} VALUE"#,
        r#"string map {"\r" "" "\n"} VALUE"#,
    ] {
        let tokens = f5_source_tokens(source);
        assert!(
            normal_taint_invocation(registry.facts(), None, &tokens)
                .and_then(|normal| normal.transform_colour())
                .is_none(),
            "{source}"
        );
    }
}

#[test]
fn normal_taint_source_properties_decline_replaced_or_unproved_handlers() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("f5-irules").commands();
    for source in [
        "proc HTTP::uri args {return CUSTOM}; HTTP::uri",
        "set selected mystery; $selected",
    ] {
        let tokens = f5_source_tokens(source);
        assert!(normal_taint_invocation(registry.facts(), None, &tokens).is_none());
    }
    let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
    let tokens = last_source_tokens("HTTP::uri");
    assert!(normal_taint_invocation(registry.facts(), None, &tokens).is_none());
}
