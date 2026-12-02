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

use tcl_dialect::TclVersion;
use tcl_registry::InvocationWords;
use tcl_registry::NativeWordSelection;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationSelection,
    NativeCompilationSpec,
};
use tcl_registry::native_dictionary::NativeDictionaryCommand;

fn assert_dictionary_named_fallback(
    source: &str,
    spec: NativeCompilationSpec,
    from: usize,
    selectors: usize,
    expected: Vec<usize>,
    dialect: tcl_native_model::InvocationDialect,
    context: NativeCompilationContext,
) {
    use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand as Word;
    use tcl_registry::native_compiler_words::NativeCompilerWords;
    use tcl_registry::native_instruction_plan::{
        NativeNamedInvocationWord, native_named_invocation_instruction,
    };
    let version = dialect.tcl_version.unwrap();
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let image = tcl_lexer::SourceImage::native(source.as_bytes());
    let parsed = tcl_lexer::native_script_words_in(
        image,
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    )
    .unwrap();
    let words = NativeCompilerWords::capture(
        &parsed.commands[0].words,
        dialect.native_string_protocol().unwrap(),
    )
    .unwrap();
    let selection = spec.select_native_words(&words, from, Some(dialect), context);
    let NativeCompilationSelection::NamedInvocation {
        lookup,
        arguments_from,
        protocol,
    } = selection
    else {
        panic!("{version:?} {source}: {selection:?}");
    };
    assert_eq!(arguments_from, selectors, "{version:?} {source}");
    let recipe = native_named_invocation_instruction(
        &words,
        dialect,
        lookup.slot.as_bytes(),
        arguments_from,
        protocol,
        &[],
    )
    .unwrap();
    let expected: Vec<_> = expected
        .into_iter()
        .map(|index| NativeNamedInvocationWord::Original(Word::Original(index)))
        .collect();
    assert_eq!(recipe.words, expected, "{version:?} {source}");
}

fn assert_dictionary_named_fallback_refusals(
    version: TclVersion,
    dialect: tcl_native_model::InvocationDialect,
    context: NativeCompilationContext,
) {
    use tcl_registry::native_compiler_words::NativeCompilerWords;
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    for source in [
        "dict incr d a {*}$arguments",
        "dict incr d",
        "dict incr d a 1 extra",
    ] {
        let image = tcl_lexer::SourceImage::native(source.as_bytes());
        let parsed = tcl_lexer::native_script_words_in(
            image,
            tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
            tcl_lexer::LexerConfig::from_grammar(profile.grammar),
        )
        .unwrap();
        let words = NativeCompilerWords::capture(
            &parsed.commands[0].words,
            dialect.native_string_protocol().unwrap(),
        )
        .unwrap();
        assert!(
            !matches!(
                NativeDictionaryCommand::Incr
                    .spec(true)
                    .select_native_words(&words, 1, Some(dialect), context),
                NativeCompilationSelection::NamedInvocation { .. }
            ),
            "{version:?} {source}"
        );
    }
}

#[test]
fn original_dictionary_named_fallback_counts_selectors_not_operands() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [TclVersion::V8_6, TclVersion::V9_0, TclVersion::V9_1] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        let context = NativeCompilationContext {
            mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
            frame: NativeCompilationFrame::ScriptCode,
            ..NativeCompilationContext::default()
        };
        let arguments = ["incr", "d", "a", "5"];
        let invocation = InvocationWords::literals("dict", &arguments).with_dialect(dialect);
        let facts = registry
            .resolve_structured_invocation(invocation, dialect.authoring_query())
            .resolved()
            .unwrap()
            .facts();
        assert_eq!(
            NativeDictionaryCommand::Incr
                .spec(true)
                .original_operand_from_for_facts(&facts),
            Some(1)
        );
        for (source, command, ensemble, from, selectors, expected) in [
            (
                "dict incr $d [side_effect] 5",
                NativeDictionaryCommand::Incr,
                true,
                1,
                1,
                vec![2, 3, 4],
            ),
            (
                "dict incr d a 5",
                NativeDictionaryCommand::Incr,
                false,
                2,
                1,
                vec![2, 3, 4],
            ),
            (
                "::tcl::dict::incr d a 5",
                NativeDictionaryCommand::Incr,
                false,
                1,
                0,
                vec![1, 2, 3],
            ),
            (
                "dict with d {set a 1}",
                NativeDictionaryCommand::With,
                true,
                1,
                1,
                vec![2, 3],
            ),
            (
                "dict keys $d",
                NativeDictionaryCommand::Keys,
                true,
                1,
                1,
                vec![2],
            ),
        ] {
            if command == NativeDictionaryCommand::Keys && version < TclVersion::V9_1 {
                continue;
            }
            assert_dictionary_named_fallback(
                source,
                command.spec(ensemble),
                from,
                selectors,
                expected,
                dialect,
                context,
            );
        }
        assert_dictionary_named_fallback_refusals(version, dialect, context);
    }
}
