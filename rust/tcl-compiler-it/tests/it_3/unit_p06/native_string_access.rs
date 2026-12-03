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
use tcl_compiler::command_binding::SourceCommandBindings;
use tcl_compiler::command_binding::*;

fn analyse(source: &str, engine: &str) -> SourceCommandBindings {
    let profile = tcl_dialect::DialectProfile::find(engine).unwrap();
    let registry = tcl_registry::model::ingress::static_context_for(engine).commands();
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

#[test]
fn same_actual_source_template_and_append_close_only_string_effects() {
    crate::install_surfaces();
    let source = r#"set name world; set greeting "hello, $name"; append greeting "!"; puts $greeting; string length $greeting"#;
    for engine in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let bindings = analyse(source, engine);
        let registry = tcl_registry::model::ingress::static_context_for(engine).commands();
        let append = bindings.invocation_at_source(
            "append",
            u32::try_from(source.find("append greeting").unwrap()).unwrap(),
        );
        assert!(matches!(
            append.native_compilation_selection(),
            tcl_registry::native_compilation::NativeCompilationSelection::Generic
        ));
        assert_eq!(
            append.proved_execution_target().unwrap().kind,
            tcl_names::command::BindingKind::Builtin
        );
        let dialect = tcl_native_model::InvocationDialect::of_profile(
            tcl_dialect::DialectProfile::find(engine).unwrap(),
        );
        let resolved = registry
            .resolve_invocation("append", &["greeting", "!"], dialect.authoring_query())
            .unwrap();
        assert_eq!(
            resolved.facts().successful_handler,
            Some(tcl_registry::native_compilation::SuccessfulHandlerSpec::VariableStringAppend)
        );
        let point = bindings.invocation_at_source(
            "string",
            u32::try_from(source.rfind("string length").unwrap()).unwrap(),
        );
        let context = &point.variable_context;
        let place = tcl_compiler::var_resolve::resolve_literal_access(
            "greeting",
            context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert_eq!(
            context.contents_representation_at(&place),
            tcl_syntax::value::ValueRepresentation::Unknown
        );
        assert!(
            context
                .contents_native_numeric_category_at(&place, registry.facts())
                .is_none()
        );
    }
}

#[test]
fn unknown_component_and_observers_cannot_launder_a_string_result_receipt() {
    crate::install_surfaces();
    for source in [
        r#"set name [external_factory]; set greeting "hello, $name"; append greeting !; string length $greeting"#,
        r#"set name world; trace add variable name read external_callback; set greeting "hello, $name"; append greeting !; string length $greeting"#,
        r#"set name world; set greeting "hello, $name"; trace add variable greeting write external_callback; append greeting !; string length $greeting"#,
        r#"set auto_index(external_callback) {source lib.tcl}; external_callback; set name world; set greeting "hello, $name"; append greeting !; string length $greeting"#,
        r#"set name world; set greeting "hello, $name"; trace add execution append enter external_callback; append greeting !; string length $greeting"#,
    ] {
        let bindings = analyse(source, "tcl9.0");
        let registry = tcl_registry::model::ingress::static_context_for("tcl9.0").commands();
        let point = bindings.invocation_at_source(
            "string",
            u32::try_from(source.rfind("string length").unwrap()).unwrap(),
        );
        let context = &point.variable_context;
        let place = tcl_compiler::var_resolve::resolve_literal_access(
            "greeting",
            context,
            false,
            registry.facts(),
            tcl_registry::TraceOperation::Read,
        );
        assert!(
            !context.contents_native_string_access_closed_at(&place, registry.facts()),
            "{source}"
        );
    }
}
