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

//! Moved from `tcl-compiler/src/registry_invocation/original_word_data.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_registry::CommandRegistry; // p07-parent-use
// p07-parent-use
use tcl_compiler::Module;
use tcl_compiler::Statement;
use tcl_compiler::ir::CommandTokens;
use tcl_compiler::registry_invocation::*;

fn original_module(source: &str) -> (std::sync::Arc<tcl_registry::model::ContextRegistry>, Module) {
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
    let config = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let mut lowerer =
        tcl_compiler::lowering::Lowerer::with_config(context.commands().facts(), config)
            .with_resolved_analysis_input(input);
    lowerer.lower(source);
    let module = lowerer.finish_module(source);
    (context, module)
}

fn tokens(module: &Module) -> &CommandTokens {
    module
        .top_level
        .statements
        .iter()
        .find_map(|statement| {
            module
                .top_level
                .retained_source_tokens_for_statement(statement)
        })
        .expect("retained complete original source vector")
}

#[test]
fn original_command_words_keep_actual_module_source_and_vector_owners() {
    crate::install_surfaces();
    let (context, module) = original_module("puts $value");
    let original = tokens(&module);
    let (config, words) =
        original_command_words_for_module(context.commands().facts(), &module, original)
            .expect("genuine original whole command");
    assert_eq!(config, module.native_lexer_config());
    assert_eq!(words.len(), original.words().len());
    assert!(
        words
            .iter()
            .all(|word| word.image() == &module.source && word.config() == config)
    );
    let mut changed = original.clone();
    changed.argv_texts[1] = "$other".into();
    assert!(
        original_command_words_for_module(context.commands().facts(), &module, &changed).is_none()
    );
    let (_, foreign) = original_module("puts $value");
    assert!(
        original_command_words_for_module(context.commands().facts(), &foreign, original).is_none()
    );
    let mut changed = module.clone();
    changed.source = tcl_lexer::SourceImage::document("puts $other");
    assert!(
        original_command_words_for_module(context.commands().facts(), &changed, original).is_none()
    );
    let mut changed = module.clone();
    changed.lexer_config = tcl_lexer::LexerConfig::for_dialect("tcl9.1");
    assert!(
        original_command_words_for_module(context.commands().facts(), &changed, original).is_none()
    );
    let foreign = CommandRegistry::build_default();
    assert!(original_command_words_for_module(foreign.facts(), &module, original).is_none());
}

#[test]
fn original_name_data_keeps_empty_sigils_and_literal_element_keys() {
    crate::install_surfaces();
    for (source, expected) in [
        ("set {} 1", Some("")),
        ("set {$name} 1", Some("$name")),
        ("set {[name]} 1", Some("[name]")),
        (r"set \$name 1", Some("$name")),
        (r"set a\x62 1", Some("ab")),
        ("set {a($key)} 1", Some("a($key)")),
        ("set {($key)} 1", Some("($key)")),
        ("set $name 1", None),
        ("set [name] 1", None),
        ("set a($key) 1", None),
        (r"set \x00 1", None),
    ] {
        let (context, module) = original_module(source);
        let value = original_literal_argument_data_for_module(
            context.commands().facts(),
            &module,
            tokens(&module),
            0,
        );
        assert_eq!(value.as_deref(), expected, "{source}");
        assert!(module.source_entry.native_entry.is_none());
    }
}

#[test]
fn original_name_data_refuses_foreign_or_changed_whole_source_owners() {
    crate::install_surfaces();
    let (context, module) = original_module("set {a($key)} 1");
    let original = tokens(&module);
    assert_eq!(
        original_literal_argument_data_for_module(context.commands().facts(), &module, original, 0,)
            .as_deref(),
        Some("a($key)")
    );
    let mut missing = module.clone();
    missing.retained_source_bindings = None;
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &missing,
            original,
            0
        )
        .is_none()
    );
    let mut changed = module.clone();
    changed.source = tcl_lexer::SourceImage::document("set other 1");
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &changed,
            original,
            0
        )
        .is_none()
    );
    let mut grammar = module.clone();
    grammar.lexer_config.strict_quoting = !grammar.lexer_config.strict_quoting;
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &grammar,
            original,
            0
        )
        .is_none()
    );
    let (_, foreign_module) = original_module("set {a($key)} 1");
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &module,
            tokens(&foreign_module),
            0
        )
        .is_none()
    );
    let foreign_registry = CommandRegistry::build_default();
    assert!(
        original_literal_argument_data_for_module(foreign_registry.facts(), &module, original, 0)
            .is_none()
    );
    let mut no_input = module.clone();
    no_input.source_metadata_input = None;
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &no_input,
            original,
            0
        )
        .is_none()
    );
    let mut synthetic = original.clone();
    synthetic.synthetic = Some(tcl_compiler::ir::SyntheticMarker::EvaluatedWrapper);
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &module,
            &synthetic,
            0
        )
        .is_none()
    );
    let mut detached = original.clone();
    detached.source_binding = None;
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &module,
            &detached,
            0
        )
        .is_none()
    );
    let mut stale = original.clone();
    stale.argv_texts[1] = "OTHER".to_owned();
    assert!(
        original_literal_argument_data_for_module(context.commands().facts(), &module, &stale, 0)
            .is_none()
    );
    assert!(
        original_literal_argument_data_for_module(
            context.commands().facts(),
            &module,
            original,
            usize::MAX
        )
        .is_none()
    );
}

#[test]
fn script_arguments_require_the_actual_statement_and_unchanged_body() {
    crate::install_surfaces();
    let fixture = crate::unit_support::provider_fixtures::original_native_module(
        r#"set result "$input""#,
        "tcl8.6",
    );
    let (_, module) = &*fixture;
    let script = &module.top_level;
    let statement = script.statements.last().unwrap();
    let Statement::AssignValue { value, .. } = statement else {
        panic!("actual source variable assignment");
    };
    assert!(original_source_argument_for_script(script, statement, 1, "OTHER").is_none());
    let copy = statement.clone();
    assert!(original_source_argument_for_script(script, &copy, 1, value).is_none());
    let mut missing = script.clone();
    missing.executed_source = None;
    assert!(
        original_source_argument_for_script(&missing, &missing.statements[0], 1, value).is_none()
    );
    let mut changed = script.clone();
    std::sync::Arc::make_mut(changed.executed_source.as_mut().unwrap()).text =
        tcl_lexer::SourceImage::native(b"set result CHANGED".as_slice());
    assert!(
        original_source_argument_for_script(&changed, &changed.statements[0], 1, value).is_none()
    );
    let mut changed = script.clone();
    let Statement::AssignValue {
        value: changed_value,
        ..
    } = &mut changed.statements[0]
    else {
        unreachable!();
    };
    *changed_value = "OTHER".to_owned();
    assert!(
        original_source_argument_for_script(&changed, &changed.statements[0], 1, "OTHER").is_none()
    );
}
