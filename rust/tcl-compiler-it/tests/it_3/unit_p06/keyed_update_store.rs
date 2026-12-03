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

//! Moved from `tcl-compiler/src/command_binding/keyed_update_store.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

#[test]
fn captured_dictionary_updates_preserve_only_closed_nested_values() {
    crate::install_surfaces();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let registry = tcl_registry::model::ingress::static_context_for_profile(profile)
        .commands()
        .clone();
    for (prefix, expected) in [
        ("", Some("UPDATED")),
        ("trace add variable ops write unknown_callback; ", None),
    ] {
        let source = format!(
            "set ops {{x old nested {{y old}}}}; {prefix}dict set ops x NEW; dict set ops nested y UPDATED; set value [dict get $ops nested y]; list READY"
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
            u32::try_from(source.rfind("set value").unwrap()).unwrap(),
        );
        assert_eq!(
            binding.evaluated_written_argument_value(1),
            expected,
            "{source}"
        );
    }
}
