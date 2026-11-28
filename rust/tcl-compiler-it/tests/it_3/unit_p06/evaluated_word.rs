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
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), &registry);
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
        SourceCommandBindings::analyse(source, tcl_lexer::LexerConfig::default(), &registry);
    let offset = u32::try_from(source.find("list").unwrap()).unwrap();
    let binding = bindings.invocation_at_source("list", offset);
    assert_eq!(
        binding.evaluated_argument_values,
        [Some("OLDNEW".to_owned())].into()
    );
}

#[test]
fn script_admission_realm_depends_on_operand_evaluation_not_source_mapping() {
    crate::install_surfaces();
    use tcl_compiler::command_binding::SourceAnalysisOptions;
    use tcl_dialect::model::InvocationRealm;
    use tcl_names::command::CommandAllocationSite;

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
            registry,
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
