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

//! Moved from `tcl-compiler/src/command_binding/variable_observers.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::SourceCommandBindings;

use tcl_compiler::command_binding::SourceAnalysisOptions;

fn analyse(source: &str) -> SourceCommandBindings {
    analyse_for(source, "tcl8.6")
}

fn analyse_for(source: &str, profile: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find(profile).unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    SourceCommandBindings::analyse_with_options(
        source,
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        registry.facts(),
        SourceAnalysisOptions {
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        },
    )
}

fn original_length_at(bindings: &SourceCommandBindings, source: &str) -> bool {
    bindings
        .invocation_at_source(
            "llength",
            u32::try_from(source.rfind("llength").unwrap()).unwrap(),
        )
        .proved_handler_target()
        .is_some_and(|target| target.registry_backed && target.command == "::llength")
}

#[test]
fn native_constant_allows_reads_and_rejects_a_following_store() {
    use tcl_compiler::command_binding::SourceRuntimeReachability::{NotEntered, Reached};
    crate::install_surfaces();
    let source = "const fixed 3; set fixed; set fixed 4; llength stable";
    for profile in ["tcl9.0", "tcl9.1"] {
        let bindings = analyse_for(source, profile);
        for (word, reachability) in [("set fixed 4", Reached), ("llength", NotEntered)] {
            let offset = u32::try_from(source.find(word).unwrap()).unwrap();
            assert_eq!(
                bindings
                    .invocation_at_source(word, offset)
                    .runtime_reachability(),
                reachability,
                "{profile}: {word}",
            );
        }
    }
}

#[test]
fn suppressed_unset_and_redeclaration_preserve_a_native_constant() {
    use tcl_compiler::command_binding::SourceRuntimeReachability::{NotEntered, Reached};
    crate::install_surfaces();
    let source = "const fixed 3; array unset fixed; unset -nocomplain fixed; const fixed 8; set fixed 4; llength stable";
    let bindings = analyse_for(source, "tcl9.1");
    for (word, reachability) in [("set fixed 4", Reached), ("llength", NotEntered)] {
        let offset = u32::try_from(source.find(word).unwrap()).unwrap();
        assert_eq!(
            bindings
                .invocation_at_source(word, offset)
                .runtime_reachability(),
            reachability,
            "{word}",
        );
    }
}

#[test]
fn known_empty_write_callback_preserves_unrelated_command_identity() {
    crate::install_surfaces();
    let source = "proc watch args {}; trace add variable a write watch; set a 1; llength {a b}";
    assert!(original_length_at(&analyse(source), source));
}

#[test]
fn write_only_observer_preserves_the_increment_command_world() {
    crate::install_surfaces();
    let source =
        "proc watch args {}; trace add variable a write watch; set a 1; incr a; llength {a b}";
    assert!(original_length_at(&analyse(source), source));
}

#[test]
fn array_kind_error_precedes_a_scalar_write_callback() {
    crate::install_surfaces();
    let source = "proc watch args {rename llength savedLength}; set a(k) VALUE; trace add variable a write watch; catch {set a scalar}; llength {a b}";
    assert!(original_length_at(&analyse(source), source));
}

#[test]
fn write_callback_reads_the_already_stored_value() {
    crate::install_surfaces();
    let source = "proc watch args {if {$::a == 1} {rename llength savedLength}}; trace add variable a write watch; set a 1; llength {a b}";
    assert!(!original_length_at(&analyse(source), source));
}

#[test]
fn known_empty_read_callback_preserves_unrelated_command_identity() {
    crate::install_surfaces();
    let source =
        "proc watch args {}; set a 1; trace add variable a read watch; set copy $a; llength {a b}";
    assert!(original_length_at(&analyse(source), source));
}

#[test]
fn unknown_read_callback_retains_the_opaque_residual() {
    crate::install_surfaces();
    let source = "set a 1; trace add variable a read absentCallback; set copy $a; llength {a b}";
    assert!(!original_length_at(&analyse(source), source));
}

#[test]
fn read_callback_command_mutation_is_visible_after_the_read() {
    crate::install_surfaces();
    let source = "proc watch args {rename llength savedLength}; set a 1; trace add variable a read watch; set copy $a; llength {a b}";
    assert!(!original_length_at(&analyse(source), source));
}

#[test]
fn possible_empty_write_callback_does_not_withdraw_the_native_increment() {
    crate::install_surfaces();
    let source = "proc watch args {}; set name [read stdin]; trace add variable $name write watch; set a 1; incr a; llength stable";
    let bindings = analyse(source);
    assert!(original_length_at(&bindings, source));
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert!(!final_call.variable_context.dynamic_traces);
    assert_eq!(
        final_call
            .variable_context
            .possible_trace_registrations
            .len(),
        1
    );
}

#[test]
fn possible_mutating_write_callback_retains_the_opaque_obligation() {
    crate::install_surfaces();
    let source = "proc watch args {rename llength saved}; set name [read stdin]; trace add variable $name write watch; set a 1; incr a; llength stable";
    assert!(!original_length_at(&analyse(source), source));
}

#[test]
fn deleting_the_original_array_in_a_read_callback_preserves_the_new_root() {
    crate::install_surfaces();
    let source = "set a(k) 10; proc replace args {unset ::a; set ::a(k) 100}; trace add variable a(k) read replace; catch {incr a(k)}; llength stable";
    let bindings = analyse(source);
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert!(original_length_at(&bindings, source));
    assert_eq!(
        final_call.variable_context.literal_value(
            "a(k)",
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .commands()
                .facts()
        ),
        Some("100")
    );
}
#[test]
fn amount_errors_preserve_the_native_read_callback_phase() {
    crate::install_surfaces();
    let source = "proc watch args {rename llength saved}; set a 10; trace add variable a read watch; catch {incr a BAD}; llength stable";
    for (profile, original) in [("tcl8.4", true), ("tcl8.6", false)] {
        assert_eq!(
            original_length_at(&analyse_for(source, profile), source),
            original,
            "{profile}"
        );
    }
}
#[test]
fn recreated_root_read_trace_is_independent_of_the_retired_root_guard() {
    crate::install_surfaces();
    let source = "set a(k) 10; proc new args {rename llength savedLength}; proc old args {unset ::a; set ::a(k) 100; trace add variable ::a(k) read new; set ::seen [set ::a(k)]}; trace add variable a(k) read old; catch {incr a(k)}; savedLength stable";
    let bindings = analyse(source);
    let final_call = bindings.invocation_at_source(
        "savedLength",
        u32::try_from(source.rfind("savedLength").unwrap()).unwrap(),
    );
    assert!(
        final_call
            .proved_target()
            .is_some_and(|target| target.registry_backed && target.command == "::llength"),
        "{final_call:?}"
    );
}

fn original_constant_at(
    context: &tcl_compiler::var_resolve::ResolveContext,
    source: &str,
    receiver_offset: usize,
) -> Option<String> {
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::CommandRegistry::build_default().project_for_profile(profile);
    let config = tcl_lexer::LexerConfig::from_grammar(profile.grammar);
    let image = tcl_lexer::SourceImage::document(source);
    let plan = tcl_lexer::native_script_words_in(
        image.clone(),
        tcl_lexer::Span::new(0, u32::try_from(image.len()).unwrap()),
        config,
    )
    .unwrap();
    let word = plan
        .commands
        .iter()
        .flat_map(|command| &command.words)
        .find(|word| usize::try_from(word.span().start()).unwrap() == receiver_offset)?;
    let input = tcl_compiler::signature_scan::scope::SignatureSourceNameInput::OriginalWord(
        tcl_names::word::SignatureSourceNameKey::from_original_native_word(
            word,
            tcl_syntax::word_rules::WordValueRules::from_config(&config),
            context.execution_name_policy?.native_recipe()?,
        )?,
    );
    let receiver = tcl_compiler::var_resolve::resolve_evaluated_variable_input(
        tcl_syntax::naming::NativeVariableInputForm::Combined(input.bytes()),
        context,
        false,
        registry.facts(),
        tcl_registry::TraceOperation::Write,
    );
    let key = tcl_compiler::var_resolve::canonical_binding_value_key(&receiver)?;
    context.constant_values.get(&key).cloned()
}
#[test]
fn read_callback_recreation_updates_the_original_protected_scalar() {
    crate::install_surfaces();
    let source = "set a 10; proc refill args {unset ::a; set ::a 100}; trace add variable a read refill; incr a; llength stable";
    let bindings = analyse(source);
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert!(original_length_at(&bindings, source));
    assert_eq!(
        original_constant_at(
            &final_call.variable_context,
            source,
            source.find("a 10").unwrap()
        )
        .as_deref(),
        Some("101")
    );
}

#[test]
fn read_callback_alias_retarget_does_not_redirect_the_captured_increment() {
    crate::install_surfaces();
    let source = "set a 10; set b 100; upvar 0 a link; proc retarget args {uplevel 1 {upvar 0 b link}}; trace add variable a read retarget; incr link; llength stable";
    let bindings = analyse(source);
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert!(original_length_at(&bindings, source));
    assert_eq!(
        original_constant_at(
            &final_call.variable_context,
            source,
            source.find("a 10").unwrap()
        )
        .as_deref(),
        Some("11")
    );
    assert_eq!(
        original_constant_at(
            &final_call.variable_context,
            source,
            source.find("b 100").unwrap()
        )
        .as_deref(),
        Some("100")
    );
    assert_eq!(
        final_call.variable_context.literal_value(
            "link",
            tcl_registry::model::ingress::static_context_for("tcl8.6")
                .commands()
                .facts(),
        ),
        Some("100")
    );
}

#[test]
fn root_read_callback_can_replace_array_contents_with_a_scalar() {
    crate::install_surfaces();
    let source = "set a(k) 10; proc replace args {unset ::a; set ::a 20}; trace add variable a read replace; incr a; llength stable";
    let bindings = analyse(source);
    assert!(original_length_at(&bindings, source));
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert_eq!(
        original_constant_at(
            &final_call.variable_context,
            source,
            source.find("a; llength").unwrap()
        )
        .as_deref(),
        Some("21")
    );
}
#[test]
fn observed_substitution_returns_the_original_cell_after_its_callback() {
    crate::install_surfaces();
    let source = "set a 10; proc replace args {set ::a 100}; trace add variable a read replace; set copy $a; llength stable";
    let bindings = analyse(source);
    assert!(original_length_at(&bindings, source));
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert_eq!(
        original_constant_at(
            &final_call.variable_context,
            source,
            source.find("copy $a").unwrap()
        )
        .as_deref(),
        Some("100")
    );
}

#[test]
fn observed_native_getter_keeps_the_protected_cell_value() {
    crate::install_surfaces();
    let source = "set a 10; proc replace args {set ::a 100}; trace add variable a read replace; set copy [set a]; llength stable";
    let bindings = analyse(source);
    assert!(original_length_at(&bindings, source));
    let final_call = bindings.invocation_at_source(
        "llength",
        u32::try_from(source.rfind("llength").unwrap()).unwrap(),
    );
    assert_eq!(
        original_constant_at(
            &final_call.variable_context,
            source,
            source.find("copy [set a]").unwrap()
        )
        .as_deref(),
        Some("100")
    );
}
