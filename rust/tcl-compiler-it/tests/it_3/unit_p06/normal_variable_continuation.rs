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

//! Moved from `tcl-compiler/src/command_binding/normal_variable_continuation.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn quiet_normal_store_continuation_requires_actual_write_and_handler_closure() {
    crate::install_surfaces();
    // Implementation contract: naming.variable.quiet-normal-continuation
    // docs/design/analysis/name-resolution-proofs/quiet-normal-variable-continuation.md
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let dialect = tcl_native_model::InvocationDialect::of_profile(registry.profile().unwrap());
    let config = tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar);
    for (source, unknown_entry, expected) in [
        ("set fresh VALUE; list $fresh", false, true),
        ("set fresh VALUE; list $fresh", true, false),
        ("array set fresh {}; set fresh VALUE", false, false),
        (
            "proc leave args {}; trace add execution set leave leave; set fresh VALUE",
            false,
            false,
        ),
    ] {
        let bindings = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            source,
            config,
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(dialect),
                native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(
                ),
                unknown_entry,
                ..Default::default()
            },
        );
        let offset = u32::try_from(source.rfind("set fresh VALUE").unwrap()).unwrap();
        let binding = bindings.invocation_at_source("set", offset);
        assert_eq!(
            binding.normal_variable_continuation().is_some(),
            expected,
            "{source}"
        );
        if let Some(normal) = binding.normal_variable_continuation() {
            assert_eq!(
                normal.literal_value("fresh", registry.facts()),
                Some("VALUE")
            );
        }
    }
}

#[test]
fn captured_normal_store_continuation_requires_closed_command_boundary() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile)
        .commands()
        .clone();
    for (variable_trace, execution_trace, expected) in [
        ("trace add variable x write observe; ", "", true),
        (
            "trace add variable x write observe; ",
            "proc execution args {}; trace add execution set leave execution; ",
            false,
        ),
        ("", "", true),
    ] {
        let source = format!(
            "proc observe args {{}}; set x before; {variable_trace}{execution_trace}set x after; list READY"
        );
        let analysed = tcl_compiler::command_binding::SourceCommandBindings::analyse_with_options(
            &source,
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
            registry.facts(),
            tcl_compiler::command_binding::SourceAnalysisOptions {
                invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
                native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                    mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
                    frame: tcl_registry::native_compilation::NativeCompilationFrame::ScriptCode,
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let binding = analysed.invocation_at_source(
            "set",
            u32::try_from(source.rfind("set x after").unwrap()).unwrap(),
        );
        assert_eq!(
            binding.normal_variable_continuation().is_some(),
            expected,
            "{source}"
        );
        if let Some(context) = binding.normal_variable_continuation() {
            assert_eq!(context.literal_value("x", registry.facts()), Some("after"));
        }
    }
}
