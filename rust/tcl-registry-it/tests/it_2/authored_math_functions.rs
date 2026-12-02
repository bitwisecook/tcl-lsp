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

use tcl_registry::authored_math_functions::*;
use tcl_runtime_api::expression_policy::{
    AuthoredMathFunctionProvider, ExpressionEvaluationPolicy,
};

fn installed() -> ExpressionEvaluationPolicy {
    let mut policy =
        tcl_registry::native_expression_program::authored_expression_evaluation_policy(
            tcl_dialect::DialectProfile::irules(),
            tcl_native_model::LogicalExpressionParseProvider::Tcl84CoreSimulation,
            Some(
                tcl_syntax::logical_numeric_simulation::AuthoredLogicalNumericSimulation::Tcl84Core,
            ),
        )
        .unwrap();
    policy.authored_functions = Some(AuthoredMathFunctionProvider::Tcl84Core);
    policy
}

fn physical_program() -> tcl_registry::native_expression_program::NativeExpressionProgram {
    let dialect = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0);
    let image = tcl_lexer::SourceImage::native(b"expr {abs(077)}".as_slice());
    let command = tcl_lexer::native_script_words_in(
        image.clone(),
        tcl_lexer::Span::new(0, image.len().try_into().unwrap()),
        tcl_lexer::LexerConfig::from_grammar(dialect.lexer_grammar),
    )
    .unwrap()
    .commands
    .remove(0);
    let words = tcl_registry::native_compiler_words::NativeCompilerWords::capture(
        &command.words,
        dialect.native_source_string_protocol().unwrap(),
    )
    .unwrap();
    tcl_registry::native_expression_program::native_expression_instruction(&words, 1, dialect)
        .unwrap()
        .program
        .unwrap()
}

#[test]
fn authored_fixed_functions_have_separate_closed_lookup_and_source_emission() {
    super::install_surfaces();
    let mut policy = installed();
    assert!(provider(&policy).is_some());
    assert_eq!(
        arity(AuthoredMathFunctionProvider::Tcl84Core, "abs"),
        Some(1)
    );
    assert_eq!(
        arity(AuthoredMathFunctionProvider::Tcl84Core, "entier"),
        None
    );
    assert_eq!(
        tcl_registry::native_expression_program::expression_function_dispatch(
            Some(&policy),
            tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0)
        ),
        None
    );
    assert!(prepare(b"abs(077)", &policy).is_ok());
    let program = physical_program();
    let physical = tcl_native_model::InvocationDialect::for_version(tcl_dialect::TclVersion::V9_0);
    assert_eq!(
        tcl_registry::native_expression_program::expression_program_emission_for_policy(
            &program,
            Some(&policy),
            physical,
        ),
        tcl_registry::native_expression_program::ExpressionProgramEmission::AuthoredSource,
    );
    assert_eq!(
        program.context.native_syntax,
        tcl_syntax::expr::parser::NativeExprSyntax::Tcl(tcl_dialect::TclVersion::V9_0),
    );
    for source in [b"pow([set effect ENTERED])".as_slice(), b"0 && future(1)"] {
        assert!(matches!(
            prepare(source, &policy),
            Err(AuthoredFunctionPreparationError::Rejected(_))
        ));
    }
    policy.authored_functions = None;
    assert_eq!(provider(&policy), None);
    assert_eq!(
        tcl_registry::native_expression_program::expression_program_emission_for_policy(
            &program,
            Some(&policy),
            physical,
        ),
        tcl_registry::native_expression_program::ExpressionProgramEmission::Unavailable,
    );
    assert!(matches!(
        prepare(b"abs(1)", &policy),
        Err(AuthoredFunctionPreparationError::Unavailable)
    ));
}
