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

//! Moved from `tcl-compiler/src/command_binding/evaluated_word.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use std::sync::Arc;
use tcl_compiler::command_binding::SourceCommandBindings;

#[test]
fn quoted_expression_prepares_the_frozen_components() {
    crate::install_surfaces();
    let source = r#"set a 3; set b 4; expr "$a + $b"; set done 1"#;
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings =
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), registry.facts());
    let script = tcl_names::origin::ExecutedScriptSource::contiguous(
        Arc::clone(bindings.source_origin().unwrap()),
        source,
        0,
    )
    .unwrap();
    let prepared = bindings.expression_preparations_for_script(&script);
    assert_eq!(prepared.len(), 1);
    assert_eq!(prepared[0].witness.source(), "3 + 4");
    assert_ne!(prepared[0].source.origin, script.origin);
    let done = u32::try_from(source.find("set done").unwrap()).unwrap();
    assert!(
        bindings
            .invocation_at_source("set", done)
            .proved_execution_target()
            .is_some()
    );
}

#[test]
fn later_template_substitution_cannot_change_an_earlier_component() {
    crate::install_surfaces();
    let source = r#"set x OLD; set value "$x[set x NEW]"; list $value"#;
    let registry = tcl_registry::CommandRegistry::build_default();
    let bindings =
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), registry.facts());
    let offset = u32::try_from(source.find("list").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("list", offset);
    assert_eq!(
        binding.evaluated_argument_values,
        [Some("OLDNEW".to_owned())].into()
    );
}

#[test]
fn script_admission_realm_depends_on_operand_evaluation_not_source_mapping() {
    use tcl_compiler::command_binding::SourceAnalysisOptions;
    use tcl_dialect::model::InvocationRealm;
    use tcl_names::command::CommandAllocationSite;
    crate::install_surfaces();

    let registry_context = tcl_registry::model::ingress::static_context_for("f5-irules");
    let registry = registry_context.commands();
    let config = tcl_lexer::LexerConfig::for_profile(registry.profile());
    for (source, realm) in [
        ("eval {gets ch c}", InvocationRealm::RuleLoader),
        (r#"eval "gets\ ch c""#, InvocationRealm::RuleLoader),
        ("eval {gets} {ch c}", InvocationRealm::RuleLoader),
        (
            "set script {gets ch c}; eval $script",
            InvocationRealm::InterpreterRuntime,
        ),
        ("eval [list gets ch c]", InvocationRealm::InterpreterRuntime),
    ] {
        let bindings = SourceCommandBindings::analyse_with_options(
            source,
            config,
            registry.facts(),
            SourceAnalysisOptions {
                invocation_dialect: registry
                    .profile()
                    .map(tcl_native_model::InvocationDialect::of_profile),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                    ..tcl_compiler::environment_ingress::authoring_native_compilation()
                },
                ..SourceAnalysisOptions::default()
            },
        );
        let site = CommandAllocationSite {
            source: Arc::clone(bindings.source_origin().unwrap()),
            offset: u32::try_from(source.rfind("eval").unwrap()).unwrap(),
        };
        let script = bindings.executed_script_at(&site, 0).expect(source);
        assert_eq!(script.text.try_text().unwrap(), "gets ch c", "{source}");
        let child = bindings.invocation_at_origin(&script.origin, script.base());
        assert_eq!(child.invocation_realm(), Some(realm), "{source}");
        if realm == InvocationRealm::InterpreterRuntime {
            assert!(child.proved_target().is_some(), "{source}");
        }
    }
}

#[test]
fn original_static_template_completion_requires_its_literal_world() {
    crate::install_surfaces();
    // Implementation contract: naming.source.original-jim-text-evaluation
    // docs/design/analysis/name-resolution-proofs/original-jim-text-evaluation.md
    // Implementation contract: naming.source.static-template-normal-completion (docs/design/analysis/name-resolution-proofs/static-template-normal-completion.md).
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1", "jim"] {
        let owner = tcl_registry::model::ingress::static_context_for(engine);
        let registry = owner.commands();
        let config = tcl_lexer::LexerConfig::from_grammar(registry.profile().unwrap().grammar);
        for source in [r"list p\uD800", r#"list "p\uD800""#, r#"list """#] {
            let bindings = SourceCommandBindings::analyse(source, config, registry.facts());
            let binding = bindings.invocation_at_source("list", 0);
            assert!(binding.original_retained_written_name_input(1).is_some());
        }
    }
}

const ORIGINAL_TEXT_SOURCE_CONTROLS: &[(&str, &str)] = &[
    (
        "tcl8.4",
        include_str!(
            "../../../../tcl-compiler/tests/data/native_original_jim_text/tcl8.4/stdout.tsv"
        ),
    ),
    (
        "tcl8.5",
        include_str!(
            "../../../../tcl-compiler/tests/data/native_original_jim_text/tcl8.5/stdout.tsv"
        ),
    ),
    (
        "tcl8.6",
        include_str!(
            "../../../../tcl-compiler/tests/data/native_original_jim_text/tcl8.6/stdout.tsv"
        ),
    ),
    (
        "tcl9.0",
        include_str!(
            "../../../../tcl-compiler/tests/data/native_original_jim_text/tcl9.0/stdout.tsv"
        ),
    ),
    (
        "tcl9.1",
        include_str!(
            "../../../../tcl-compiler/tests/data/native_original_jim_text/tcl9.1/stdout.tsv"
        ),
    ),
    (
        "jim",
        include_str!("../../../../tcl-compiler/tests/data/native_original_jim_text/jim/stdout.tsv"),
    ),
];

#[test]
fn original_text_evaluation_matches_exact_native_source_controls() {
    crate::install_surfaces();
    // Native observation: naming.source.static-original-text-controls
    // docs/design/analysis/name-resolution-proofs/static-original-text-controls.md
    // Exact Direct C/Jim source rows test produced bytes and completion;
    // no physical object, C pool or compiler admission is compared.
    let decode = |hex: &str| -> Vec<u8> {
        let (pairs, suffix) = hex.as_bytes().as_chunks::<2>();
        assert_eq!(suffix, [] as [u8; 0]);
        pairs
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    };
    for &(engine, fixture) in ORIGINAL_TEXT_SOURCE_CONTROLS {
        let owner = tcl_registry::model::ingress::static_context_for(engine);
        let registry = owner.commands();
        let config = tcl_lexer::LexerConfig::from_grammar(registry.profile().unwrap().grammar);
        let mode = if engine == "jim" {
            "JIM_SOURCE"
        } else {
            "DIRECT_FLAG"
        };
        let prefix = format!("INPUT_{mode}_");
        let mut controls = 0;
        for row in fixture.lines().filter(|row| row.starts_with(&prefix)) {
            let (label, input) = row.split_once('|').unwrap();
            let (_, encoded) = input.split_once('|').unwrap();
            let source = String::from_utf8(decode(encoded)).unwrap();
            let case = label.strip_prefix(&prefix).unwrap();
            let result_label = format!("{mode}_{case}_RESULT|");
            let result = fixture
                .lines()
                .find_map(|line| line.strip_prefix(&result_label))
                .unwrap();
            let (code, _bytes) = result.split_once('|').unwrap();
            let bindings = SourceCommandBindings::analyse_with_options(
                &source,
                config,
                registry.facts(),
                tcl_compiler::command_binding::SourceAnalysisOptions {
                    invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(
                        registry.profile().unwrap(),
                    )),
                    native_compilation:
                        tcl_compiler::environment_ingress::authoring_native_compilation(),
                    ..Default::default()
                },
            );
            controls += 1;
            if case.starts_with("UNKNOWN_") {
                assert_eq!(code, "1", "{engine}/{case}");
                assert!(
                    bindings.original_completed_command_world().is_none(),
                    "{engine}/{case}"
                );
                continue;
            }
            assert_eq!(code, "0", "{engine}/{case}");
            assert!(
                bindings.original_completed_command_world().is_some(),
                "{engine}/{case}"
            );
        }
        assert_eq!(controls, 6, "{engine}");
    }
}
