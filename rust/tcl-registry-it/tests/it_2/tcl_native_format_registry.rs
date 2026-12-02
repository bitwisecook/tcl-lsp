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
use tcl_registry::NativeCompiledBodySelection;
use tcl_registry::NativeCompilerNameEffectSelection;
use tcl_registry::NativeWordSelection;
use tcl_registry::SemanticOperationId;
use tcl_registry::native_compilation::{
    NativeCompilationContext, NativeCompilationFrame, NativeCompilationMode,
    NativeCompilationSelection,
};

fn context() -> NativeCompilationContext {
    NativeCompilationContext {
        mode: NativeCompilationMode::BytecodeObject,
        frame: NativeCompilationFrame::ProcedureCode,
        ..NativeCompilationContext::default()
    }
}

#[test]
fn retained_original_words_keep_value_operand_visits_and_no_body_visits() {
    use tcl_registry::native_compilation::{
        NativeBodyCompilation, NativeCompilationGrammar, NativeCompilationSpec,
        NativeCompilationSteps, NativeOriginalCompilerNameEffects,
    };
    use tcl_registry::native_compiler_word_projection::NativeCompilerWordOperand;
    use tcl_registry::native_compiler_words::NativeCompilerWords;
    use tcl_registry::native_control_compilation::NativeControlPreparationStep;
    crate::install_surfaces();
    let version = TclVersion::V9_0;
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let source = tcl_lexer::SourceImage::native(b"format {%s%s} literal $cmd".as_slice());
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let parsed = tcl_lexer::native_script_words_in(
        source.clone(),
        tcl_lexer::Span::new(0, u32::try_from(source.len()).unwrap()),
        tcl_lexer::LexerConfig::from_grammar(profile.grammar),
    )
    .unwrap();
    assert!(parsed.fatal_tail.is_none());
    assert_eq!(parsed.commands.len(), 1);
    let words = NativeCompilerWords::capture(
        &parsed.commands[0].words,
        tcl_syntax::native_string::NativeStringProtocol::C(version),
    )
    .unwrap();
    let spec = NativeCompilationSpec {
        grammar: NativeCompilationGrammar::FormatStringConcat,
        operation: SemanticOperationId::Invoke,
        body: NativeBodyCompilation::Inherit,
    };
    let selection = spec.select_native_words(&words, 1, Some(dialect), context());
    assert!(matches!(
        selection,
        NativeCompilationSelection::Inline { .. }
    ));
    let effects =
        spec.original_argument_name_effects_in_context(&words, 1, Some(dialect), context());
    let NativeOriginalCompilerNameEffects::Visits(visits) = effects else {
        panic!("missing original format compiler visits");
    };
    assert!(matches!(
        visits.as_slice(),
        [
            NativeControlPreparationStep::Word(NativeCompilerWordOperand::Original(2)),
            NativeControlPreparationStep::Word(NativeCompilerWordOperand::Original(3))
        ]
    ));
    let arguments = [
        tcl_registry::InvocationWord::Literal("%s%s"),
        tcl_registry::InvocationWord::Literal("literal"),
        tcl_registry::InvocationWord::Dynamic,
    ];
    let invocation = tcl_registry::InvocationWords::structured(
        tcl_registry::InvocationWord::Literal("format"),
        &arguments,
    );
    let shapes = &words.shapes()[1..];
    assert_eq!(
        spec.select(invocation, shapes, Some(dialect), context()),
        selection
    );
    let registry = tcl_registry::CommandRegistry::build_default();
    let facts = registry
        .resolve_structured_invocation(invocation.with_dialect(dialect), dialect.authoring_query())
        .resolved()
        .expect("actual format invocation")
        .facts();
    assert!(
        matches!(spec.compilation_steps(selection, invocation, shapes, &facts, Some(dialect)), NativeCompilationSteps::Known(steps) if steps.is_empty())
    );
    assert!(spec.requires_original_word_preparation());
    assert_eq!(
        registry.native_compilation_for_registration("::format", dialect),
        Some(spec)
    );
    assert!(
        registry
            .native_compilation_for_registration("::renamedFormat", dialect)
            .is_none()
    );
    for version in [TclVersion::V8_4, TclVersion::V8_5] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        assert_eq!(spec.compiler_hook_presence(dialect), Some(false));
        assert_eq!(
            spec.select(invocation, shapes, Some(dialect), context()),
            NativeCompilationSelection::Generic
        );
    }
    assert_eq!(
        spec.select(invocation, shapes, None, context()),
        NativeCompilationSelection::Unknown
    );
}
