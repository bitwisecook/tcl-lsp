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
use tcl_lexer::{LexerConfig, SourceImage, Span, native_script_words_in};
use tcl_registry::NativeWordSelection;
use tcl_registry::native_compilation::{NativeCompilationContext, NativeCompilationFrame};
use tcl_registry::native_compiler_words::NativeCompilerWords;
use tcl_registry::native_mathop_compilation::{
    NativeMathOperator, NativeMathopStep, compile_native_mathop,
};
use tcl_syntax::native_string::NativeStringProtocol;

#[test]
fn registry_mathop_registration_retains_operator_identity_and_hook_floor() {
    crate::install_surfaces();
    let registry = tcl_registry::CommandRegistry::build_default();
    for version in [
        TclVersion::V8_5,
        TclVersion::V8_6,
        TclVersion::V9_0,
        TclVersion::V9_1,
    ] {
        let dialect = tcl_native_model::InvocationDialect::for_version(version);
        for spelling in [
            "~", "!", "+", "*", "&", "|", "^", "**", "<<", ">>", "%", "!=", "ne", "in", "ni", "-",
            "/", "<", "<=", ">", ">=", "==", "eq", "lt", "le", "gt", "ge",
        ] {
            let operator = NativeMathOperator::from_spelling(spelling).unwrap();
            let spec = registry.native_compilation_for_registration(
                &format!("::tcl::mathop::{spelling}"),
                dialect,
            );
            if version < operator.first_version() {
                assert!(spec.is_none());
                continue;
            }
            let spec = spec.unwrap();
            assert_eq!(
                spec.grammar,
                tcl_registry::native_compilation::NativeCompilationGrammar::MathOperator(operator)
            );
            assert_eq!(spec.compiler_hook_presence(dialect), Some(true));
            assert_eq!(
                spec.compiler_hook_presence(tcl_native_model::InvocationDialect::for_version(
                    TclVersion::V8_4
                )),
                Some(false)
            );
        }
    }
    assert!(NativeMathOperator::from_spelling("&&").is_none());
}

#[test]
fn shared_mathop_factory_keeps_original_operator_after_command_rename() {
    crate::install_surfaces();
    let source = b"{odd name} [one] [two] [three]";
    let version = TclVersion::V9_1;
    let profile = tcl_dialect::DialectProfile::find(version.dialect_profile_name()).unwrap();
    let native = native_script_words_in(
        SourceImage::native(source.as_slice()),
        Span::new(0, u32::try_from(source.len()).unwrap()),
        LexerConfig::from_grammar(profile.grammar),
    )
    .unwrap()
    .commands
    .remove(0)
    .words;
    let words = NativeCompilerWords::capture(&native, NativeStringProtocol::C(version)).unwrap();
    let dialect = tcl_native_model::InvocationDialect::for_version(version);
    let spec = tcl_registry::CommandRegistry::build_default()
        .native_compilation_for_registration("::tcl::mathop::+", dialect)
        .unwrap();
    let context = NativeCompilationContext {
        mode: tcl_registry::native_compilation::NativeCompilationMode::BytecodeObject,
        frame: NativeCompilationFrame::ProcedureCode,
        ..NativeCompilationContext::default()
    };
    let selection = spec.select_native_words(&words, 1, Some(dialect), context);
    let plan = tcl_registry::native_instruction_plan::native_instruction_plan(
        spec, selection, &words, 1, dialect, context,
    )
    .unwrap();
    let tcl_registry::native_instruction_plan::NativeInstructionPlan::MathOperator(recipe) = plan
    else {
        panic!("genuine mathop original instruction");
    };
    assert_eq!(
        recipe,
        compile_native_mathop(&words, 1, NativeMathOperator::Add, version, context)
            .unwrap()
            .unwrap()
    );
    assert!(recipe.steps.contains(&NativeMathopStep::Reverse(3)));
}
