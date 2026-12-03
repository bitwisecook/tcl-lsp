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

use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::registry_invocation::source_structure::{
    OriginalRegistrySource, source_registry_words,
};
use tcl_compiler::value_transfer::OriginalDiagnosticValues;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;

fn logical_word_contents(
    unit: &CompilationUnit,
    registry: &CommandRegistry,
    span: Span,
) -> Option<String> {
    unit.functions().find_map(|function| {
        let values = OriginalDiagnosticValues::for_module_function(
            &unit.ir_module,
            function,
            registry.facts(),
        )?;
        let (statement, word) = values.word_at(span)?;
        values.word_contents(statement, word)
    })
}

#[test]
fn original_source_words_share_roles_and_original_geometry() {
    crate::install_surfaces();
    // naming.core.original-command-source-schema
    // docs/design/analysis/name-resolution-proofs/original-command-source-schema.md
    let source = "set first 1\nset second 2\n";
    let mut analysis = tcl_compiler::analyser::Analyser::new().analyse(source, "tcl8.6");
    analysis.command_invocations.clear();
    analysis.all_procs.clear();
    let config = analysis.body_lexer_config.unwrap();
    let commands = tcl_source::segment::segment_commands_with_offset_and_config(source, 0, config);
    let words = source_registry_words(source, &analysis, &commands[1]).unwrap();
    assert_eq!(words.arguments().len(), 2);
    assert!(
        words
            .roles()
            .unwrap()
            .contains(&(0, tcl_registry::ArgRole::VarWrite))
    );
    assert_eq!(
        words.operands()[0].as_ref().unwrap().span(),
        commands[1].argv[1].span
    );
    assert_eq!(
        words.operands()[0]
            .as_ref()
            .unwrap()
            .word()
            .unwrap()
            .image(),
        &tcl_lexer::SourceImage::document(source)
    );
    match words.source() {
        OriginalRegistrySource::Selected => {}
        OriginalRegistrySource::ConditionalNativeSource(_) => {
            panic!("direct invocation acquired conditional case-only syntax")
        }
        OriginalRegistrySource::Conditional(metadata) => {
            assert_eq!(metadata.original_words().len(), 3);
        }
        OriginalRegistrySource::SourceTransitions(_) => {
            panic!("direct literal borrowed transition advice")
        }
        OriginalRegistrySource::ProducedPrefix(_) => {
            panic!("direct invocation acquired produced-prefix syntax")
        }
        OriginalRegistrySource::Vendor(_) => panic!("Native input acquired hosted policy"),
        OriginalRegistrySource::Scoped(_) => {
            panic!("root Native input acquired scoped body policy")
        }
        OriginalRegistrySource::DefinitionMember(_) => {
            panic!("root input acquired a document parent")
        }
    }
    assert!(
        source_registry_words(&source.replace("second", "absent"), &analysis, &commands[1])
            .is_none()
    );
}

#[test]
fn original_core_word_contents_use_logical_advice_without_executable_constants() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let config = tcl_lexer::LexerConfig::for_file_grammar(profile.grammar);
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        config,
    );
    let source = "proc f {} {set p literal.txt; open $p}";
    let unit = tcl_compiler::compilation_unit::CompilationUnit::build_with_analysis_input(
        source,
        tcl_compiler::compilation_unit::UnitBuildOptions {
            registry: context.commands().facts(),
            defer_top_level: false,
            config,
            dialect: Some(profile),
            external_call_sites: None,
            declared_commands: None,
        },
        None,
        &input,
    );
    let start = u32::try_from(source.rfind("$p").unwrap()).unwrap();
    let span = tcl_lexer::Span::new(start, start + 2);
    assert_eq!(
        logical_word_contents(&unit, context.commands(), span).as_deref(),
        Some("literal.txt")
    );
    let mut declarations = unit.ir_module.procedures.iter().filter(|(_, procedure)| {
        procedure.declaration_site.as_ref().is_some_and(|site| {
            site.offset == 0 && site.source.source_image().bytes() == source.as_bytes()
        })
    });
    let (&body_id, _) = declarations.next().expect("original authored declaration");
    assert!(declarations.next().is_none());
    let function = unit.function_for_body(Some(body_id)).unwrap();
    let (statement, word) = function.word_at(span).unwrap();
    assert!(
        tcl_compiler::value_transfer::proven_word_value(function, statement, word, config)
            .is_none()
    );
    let mut missing = unit.clone();
    missing.ir_module.source_metadata_input = None;
    assert!(logical_word_contents(&missing, context.commands(), span).is_none());
    let mut stale = unit.clone();
    stale.ir_module.lexer_config.strict_quoting = !stale.ir_module.lexer_config.strict_quoting;
    assert!(logical_word_contents(&stale, context.commands(), span).is_none());
    let foreign =
        tcl_registry::model::ingress::resolve_environment("tcl9.0").default_context_registry();
    assert!(logical_word_contents(&unit, foreign.commands(), span).is_none());
}
