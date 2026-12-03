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

//! Moved from `tcl-compiler/src/command_binding/normal_result.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;
//
//
//
//

fn inventory(source: &str) -> (SourceCommandBindings, tcl_lexer::LexerConfig) {
    inventory_for(source, "tcl8.6")
}

fn inventory_for(
    source: &str,
    profile_name: &str,
) -> (SourceCommandBindings, tcl_lexer::LexerConfig) {
    let owner = tcl_registry::model::ingress::static_context_for(profile_name);
    let registry = owner.commands();
    let profile = registry.profile().unwrap();
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let bindings = SourceCommandBindings::analyse_with_options(
        source,
        config,
        registry.facts(),
        tcl_compiler::command_binding::SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
            ..Default::default()
        },
    );
    (bindings, config)
}

fn original_tokens(
    source: &str,
    offset: usize,
    config: tcl_lexer::LexerConfig,
) -> tcl_compiler::command_binding::ir::CommandTokens {
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let command = commands
        .iter()
        .find(|command| usize::try_from(command.span.start()).unwrap() == offset)
        .unwrap();
    tcl_compiler::command_binding::ir::CommandTokens::from_segmented(
        &tcl_lexer::SourceMap::new(source),
        config,
        command,
    )
}

#[test]
fn original_normal_results_validate_source_words_and_relocation() {
    crate::install_surfaces();
    let source = "set x 3; set y 4";
    let (bindings, config) = inventory(source);
    let tokens = original_tokens(source, 0, config);
    let binding = bindings.invocation_at_source("set", 0);
    assert_eq!(binding.original_normal_result(&tokens).unwrap().text(), "3");
    let foreign = original_tokens("set x 9; set y 4", 0, config);
    assert!(binding.original_normal_result(&foreign).is_none());
    let other = bindings.invocation_at_source("set", 9);
    assert!(other.original_normal_result(&tokens).is_none());
    let mut discarded = binding;
    discarded
        .relocate_variable_proofs(&tcl_compiler::var_resolve::VariableProofRelocation::default());
    assert!(discarded.original_normal_result(&tokens).is_none());
}

#[test]
fn caller_specific_normal_results_do_not_become_declaration_constants() {
    crate::install_surfaces();
    let source = "proc f {x} {set local $x}; f 3; f 4";
    let (bindings, config) = inventory(source);
    for (needle, expected) in [("f 3", "3"), ("f 4", "4")] {
        let offset = source.find(needle).unwrap();
        let tokens = original_tokens(source, offset, config);
        let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
        assert_eq!(
            binding.original_normal_result(&tokens).unwrap().text(),
            expected
        );
        assert!(
            bindings
                .conditional_procedure_normal_result(binding.proved_handler_target().unwrap())
                .is_none()
        );
    }
}

#[test]
fn expression_result_does_not_inherit_the_last_original_value_formal() {
    crate::install_surfaces();
    let source = "proc add {a b} {return [expr {$a + $b}]}; add 2 3; add 4 5";
    for dialect in ["tcl8.6", "tcl9.0"] {
        let (bindings, config) = inventory_for(source, dialect);
        for (command, expected) in [("add 2 3", "5"), ("add 4 5", "9")] {
            let offset = source.find(command).unwrap();
            let tokens = original_tokens(source, offset, config);
            let binding = bindings.invocation_at_source("add", u32::try_from(offset).unwrap());
            assert_eq!(
                binding.original_normal_result(&tokens).unwrap().text(),
                expected,
                "{dialect}: {command}"
            );
        }
    }
}

#[test]
fn mutable_double_precision_does_not_publish_unproved_result_bytes() {
    crate::install_surfaces();
    let source = "proc f {} {expr {double(21)}}; f";
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6"] {
        let (bindings, config) = inventory_for(source, profile);
        let offset = source.rfind('f').unwrap();
        let tokens = original_tokens(source, offset, config);
        let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
        assert!(
            binding.original_normal_result(&tokens).is_none(),
            "{profile}"
        );
    }
}

#[test]
fn accepted_original_integer_formals_produce_call_specific_normal_results() {
    crate::install_surfaces();
    for profile in ["tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "proc double {n} {expr {$n * 2}}; double 21; double 22";
        let (bindings, config) = inventory_for(source, profile);
        for (needle, expected) in [("double 21", "42"), ("double 22", "44")] {
            let offset = source.find(needle).unwrap();
            let tokens = original_tokens(source, offset, config);
            let binding = bindings.invocation_at_source("double", u32::try_from(offset).unwrap());
            assert_eq!(
                binding.original_normal_result(&tokens).unwrap().text(),
                expected,
                "{profile}"
            );
            assert!(
                binding.original_invocation_completes_normally(&tokens),
                "{profile}"
            );
            assert!(
                bindings
                    .conditional_procedure_normal_result(binding.proved_handler_target().unwrap())
                    .is_none()
            );
        }

        let source = "proc f {a args} {expr {$a * 2}}; f 5 x y z";
        let (bindings, config) = inventory_for(source, profile);
        let offset = source.find("f 5").unwrap();
        let tokens = original_tokens(source, offset, config);
        let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
        assert_eq!(
            binding.original_normal_result(&tokens).unwrap().text(),
            "10",
            "{profile}"
        );
        assert!(
            binding.original_invocation_completes_normally(&tokens),
            "{profile}"
        );
    }
}

#[test]
fn integer_formal_result_withdraws_unknown_values_observers_and_failures() {
    crate::install_surfaces();
    for source in [
        "proc f {n} {expr {$n * 2}}; f $unknown",
        "proc f {n} {unknown_host; expr {$n * 2}}; f 21",
        "proc f {n} {expr {$n / 0}}; f 21",
        "proc f {n} {expr {$n * 2}}; f not_a_number",
    ] {
        let (bindings, config) = inventory(source);
        let offset = source.rfind("; f ").unwrap() + 2;
        let tokens = original_tokens(source, offset, config);
        let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
        assert!(
            binding.original_normal_result(&tokens).is_none(),
            "{source}"
        );
        assert!(
            !binding.original_invocation_completes_normally(&tokens),
            "{source}"
        );
    }
}

#[test]
fn called_double_formals_do_not_seed_declaration_results() {
    crate::install_surfaces();
    let source = "proc f {n} {expr {double($n)}}; f 21; f 22";
    let (bindings, config) = inventory_for(source, "tcl9.0");
    for (needle, expected) in [("f 21", "21.0"), ("f 22", "22.0")] {
        let offset = source.find(needle).unwrap();
        let tokens = original_tokens(source, offset, config);
        let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
        assert_eq!(
            binding.original_normal_result(&tokens).unwrap().text(),
            expected
        );
        assert!(binding.original_invocation_completes_normally(&tokens));
        assert!(
            bindings
                .conditional_procedure_normal_result(binding.proved_handler_target().unwrap())
                .is_none()
        );
    }
}

#[test]
fn called_declaration_result_analysis_withdraws_namespace_input_contents() {
    crate::install_surfaces();
    let source = "set n 21; proc f {} {expr {double($::n)}}; f";
    let (bindings, config) = inventory_for(source, "tcl9.0");
    let offset = source.rfind('f').unwrap();
    let tokens = original_tokens(source, offset, config);
    let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
    assert_eq!(
        binding.original_normal_result(&tokens).unwrap().text(),
        "21.0"
    );
    assert!(
        bindings
            .conditional_procedure_normal_result(binding.proved_handler_target().unwrap())
            .is_none()
    );
}

#[test]
fn double_domain_errors_do_not_acquire_normal_completion() {
    crate::install_surfaces();
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        for source in [
            "expr {double(\"invalid\")}",
            "expr {double()}",
            "expr {double(1,2)}",
        ] {
            let (bindings, config) = inventory_for(source, profile);
            let tokens = original_tokens(source, 0, config);
            let binding = bindings.invocation_at_source("expr", 0);
            assert!(
                binding.original_normal_result(&tokens).is_none(),
                "{profile}: {source}"
            );
            assert!(
                !binding.original_invocation_completes_normally(&tokens),
                "{profile}: {source}"
            );
        }
    }
}

#[test]
fn double_read_callbacks_withdraw_normal_completion() {
    crate::install_surfaces();
    let source = "proc read_error args {error READ_ERROR}; set n 21; trace add variable n read read_error; expr {double($n)}";
    let (bindings, config) = inventory_for(source, "tcl9.0");
    let offset = source.rfind("expr").unwrap();
    let tokens = original_tokens(source, offset, config);
    let binding = bindings.invocation_at_source("expr", u32::try_from(offset).unwrap());
    assert!(binding.original_normal_result(&tokens).is_none());
    assert!(!binding.original_invocation_completes_normally(&tokens));
}

#[test]
fn selected_numeric_call_results_keep_completion_and_rebinding_separate() {
    crate::install_surfaces();
    let source = "proc f {} {expr {double(21)}}; f";
    // Tcl 9's native double string policy is immutable. Tcl 8 precision
    // is thread-wide state and is not supplied by this source receipt.
    let (bindings, config) = inventory_for(source, "tcl9.0");
    let offset = source.rfind('f').unwrap();
    let tokens = original_tokens(source, offset, config);
    let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
    assert_eq!(
        binding.original_normal_result(&tokens).unwrap().text(),
        "21.0"
    );
    assert!(binding.original_invocation_completes_normally(&tokens));
    assert_eq!(
        bindings
            .conditional_procedure_normal_result(binding.proved_handler_target().unwrap())
            .unwrap()
            .text(),
        "21.0"
    );

    let source =
        "proc ::tcl::mathfunc::double args {error CUSTOM}; proc f {} {expr {double(21)}}; f";
    let (bindings, config) = inventory_for(source, "tcl9.0");
    let offset = source.rfind('f').unwrap();
    let tokens = original_tokens(source, offset, config);
    let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
    assert!(binding.original_normal_result(&tokens).is_none());
    assert!(!binding.original_invocation_completes_normally(&tokens));
}

#[test]
fn default_return_totality_requires_the_original_procedure_boundary() {
    crate::install_surfaces();
    let source = "proc f {} {return 42}; f";
    let (bindings, config) = inventory(source);
    let offset = source.rfind('f').unwrap();
    let tokens = original_tokens(source, offset, config);
    let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
    assert_eq!(
        binding.original_normal_result(&tokens).unwrap().text(),
        "42"
    );
    assert!(binding.original_invocation_completes_normally(&tokens));

    for source in [
        "proc f {} {return -level 2 42}; f",
        "proc f {} {return -code error 42}; f",
        "proc f {} {notacommand; return 42}; f",
    ] {
        let (bindings, config) = inventory(source);
        let offset = source.rfind('f').unwrap();
        let tokens = original_tokens(source, offset, config);
        let binding = bindings.invocation_at_source("f", u32::try_from(offset).unwrap());
        assert!(
            !binding.original_invocation_completes_normally(&tokens),
            "{source}"
        );
    }
}

#[test]
fn declaration_normal_result_meets_all_return_and_fallthrough_routes() {
    crate::install_surfaces();
    let source = "proc f {flag} {if {$flag} {return 3}; set z 4}; f 1";
    let (bindings, _) = inventory(source);
    let binding =
        bindings.invocation_at_source("f", u32::try_from(source.rfind("f 1").unwrap()).unwrap());
    assert!(
        bindings
            .conditional_procedure_normal_result(binding.proved_handler_target().unwrap())
            .is_none()
    );
}

#[test]
fn original_closed_leaf_completion_keeps_definition_and_store_obligations_separate() {
    crate::install_surfaces();
    // Implementation contract: naming.source.closed-leaf-handler-completion
    // docs/design/analysis/name-resolution-proofs/closed-leaf-handler-completion.md
    for profile in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let source = "proc deferred {} {error LATER}";
        let (bindings, config) = inventory_for(source, profile);
        let tokens = original_tokens(source, 0, config);
        let binding = bindings.invocation_at_source("proc", 0);
        assert!(
            binding.original_invocation_completes_normally(&tokens),
            "{profile}"
        );

        let source = "set result [set target VALUE]";
        let (bindings, config) = inventory_for(source, profile);
        let tokens = original_tokens(source, 0, config);
        assert!(
            bindings
                .invocation_at_source("set", 0)
                .original_invocation_completes_normally(&tokens),
            "{profile}"
        );

        for source in [
            "proc P {{bad extra fields}} {}",
            "set a(k) 1; set a 2",
            "set result [error ARGUMENT]",
        ] {
            let (_bindings, _) = inventory_for(source, profile);
        }
    }
}

#[test]
fn original_jim_fresh_store_completion_uses_the_selected_write_kernel() {
    crate::install_surfaces();
    // Implementation contract: naming.source.closed-leaf-handler-completion
    // docs/design/analysis/name-resolution-proofs/closed-leaf-handler-completion.md
    let dialect = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::of_dialect_name(Some("jim")).unwrap(),
    );
    let registry = tcl_registry::model::ingress::static_context_for("jim").commands();
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    let analyse = |source| {
        SourceCommandBindings::analyse_with_options(
            source,
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(dialect),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..Default::default()
                },
                ..Default::default()
            },
        )
    };
    let source = "set result [set target VALUE]";
    let bindings = analyse(source);
    let tokens = original_tokens(source, 0, config);
    assert!(
        bindings
            .invocation_at_source("set", 0)
            .original_invocation_completes_normally(&tokens)
    );
}
