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

//! Moved from `rust/tcl-compiler/src/lowering/hooks/control.rs`'s `tests` module (item 264a, package P08).

#![allow(unused_imports)]
pub(crate) use super::*;
pub(crate) use tcl_compiler::alias::CommandAliasMap;
pub(crate) use tcl_compiler::command_binding::ir::Statement;
pub(crate) use tcl_compiler::expr_parser::parse_expr_for_profile_with_lexer_config;
pub(crate) use tcl_compiler::lowering_hooks::{
    ArgTokenKind, LoweringCommand, extract_proved_expr_arg,
};
pub(crate) use tcl_runtime_api::CommandBindingIdentity;

mod tests {
    use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;

    use crate::body_identity::{fixture_id, fixture_id_if_present};

    use super::*;
    use tcl_compiler::lowering::lower_to_ir;
    use tcl_lexer::Span;
    use tcl_registry::CommandRegistry;

    fn reg() -> CommandRegistry {
        CommandRegistry::build_default().project_for_profile(
            tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
        )
    }

    fn native_return_module(
        source: &str,
    ) -> crate::unit_support::native_entry::RetainedNativeFixture<
        tcl_compiler::command_binding::ir::Module,
    > {
        let profile = tcl_dialect::DialectProfile::find("tcl8.6").unwrap();
        let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        let entry: crate::unit_support::native_entry::CapturedNativeEntry =
            crate::unit_support::native_entry::captured_native_entry(profile);
        let mut lowerer =
            tcl_compiler::lowering::Lowerer::new(registry.facts()).with_dialect(Some(profile));
        lowerer.set_source_analysis_options(tcl_compiler::command_binding::SourceAnalysisOptions {
            native_entry: Some(&entry),
            invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
            native_compilation: tcl_registry::native_compilation::NativeCompilationContext {
                mode: tcl_registry::native_compilation::NativeCompilationMode::Direct,
                ..Default::default()
            },
            ..Default::default()
        });
        let module = tcl_compiler::lowering::lower_to_ir_with(lowerer, source);
        entry.retain(module)
    }

    // expr — end-to-end via lower_to_ir

    #[test]
    fn nested_return_expression_retains_original_parser_source_base() {
        crate::install_surfaces();
        let source = "proc p {} {return [expr {abs(-3)}]}; p";
        let module = native_return_module(source);
        let statement = module
            .procedures
            .get(&fixture_id(&module.procedures, "::p"))
            .expect("authored fixture body")
            .body
            .statements
            .first()
            .unwrap();
        let Statement::Return {
            expr: Some(_),
            expr_base: Some(base),
            ..
        } = statement
        else {
            panic!(
                "missing exact returned expression: {:?}",
                std::mem::discriminant(statement)
            );
        };
        assert_eq!(
            source.get(*base as usize..*base as usize + 7),
            Some("abs(-3)")
        );
        assert!(
            module
                .procedures
                .get(&fixture_id(&module.procedures, "::p"))
                .expect("authored fixture body")
                .body
                .facts
                .implicit_math_invocations
                .iter()
                .any(|proof| proof.site == *base && proof.function == "abs")
        );
    }

    #[test]
    fn expr_braced_lowers_to_expr_eval() {
        crate::install_surfaces();
        let m = lower_to_ir("expr {$x + 1}", reg().facts());
        assert_eq!(m.top_level.statements.len(), 1);
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::ExprEval { command_binding, .. }
                if command_binding
                    == &CommandBindingIdentity::new("expr", "expr")
        ));
    }

    #[test]
    fn expr_multi_arg_falls_back_to_call() {
        crate::install_surfaces();
        let m = lower_to_ir("expr $x + 1", reg().facts());
        assert_eq!(m.top_level.statements.len(), 1);
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Call { command, .. } if command == "expr"
        ));
    }

    #[test]
    fn expr_zero_args_falls_back_to_call() {
        crate::install_surfaces();
        let m = lower_to_ir("expr", reg().facts());
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Call { command, .. } if command == "expr"
        ));
    }

    #[test]
    fn expr_with_expansion_falls_back_to_call() {
        crate::install_surfaces();
        let m = lower_to_ir("expr {*}$args", reg().facts());
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Call { command, .. } if command == "expr"
        ));
    }

    // return — end-to-end via lower_to_ir

    #[test]
    fn return_no_args_lowers_to_return() {
        crate::install_surfaces();
        let m = lower_to_ir("return", reg().facts());
        assert!(matches!(
            &m.top_level.statements[0],
            Statement::Return { value: None, .. }
        ));
    }

    #[test]
    fn return_value_lowers_to_return() {
        crate::install_surfaces();
        let m = lower_to_ir("return 42", reg().facts());
        match &m.top_level.statements[0] {
            Statement::Return {
                value,
                expr,
                braced,
                ..
            } => {
                assert_eq!(value.as_deref(), Some("42"));
                assert!(expr.is_none());
                assert!(!braced);
            }
            other => panic!("expected Return, got {other:?}"),
        }
    }

    #[test]
    fn return_braced_value_marks_braced() {
        crate::install_surfaces();
        let m = lower_to_ir("return {hello world}", reg().facts());
        match &m.top_level.statements[0] {
            Statement::Return { value, braced, .. } => {
                assert_eq!(value.as_deref(), Some("hello world"));
                assert!(*braced);
            }
            other => panic!("expected Return, got {other:?}"),
        }
    }

    #[test]
    fn return_with_expr_substitution_attaches_expr() {
        crate::install_surfaces();
        // `return [expr {$x + 1}]` should attach the parsed expression
        // so codegen can emit the value directly without re-eval.
        let m = native_return_module("proc p {x} {return [expr {$x + 1}]}; p 1");
        match &m
            .procedures
            .get(&fixture_id(&m.procedures, "::p"))
            .expect("authored fixture body")
            .body
            .statements[0]
        {
            Statement::Return { expr, .. } => {
                assert!(expr.is_some(), "expected expr attached, got None");
            }
            other => panic!("expected Return, got {:?}", std::mem::discriminant(other)),
        }
    }

    #[test]
    fn unentered_or_failed_return_value_does_not_gain_executable_expression_metadata() {
        crate::install_surfaces();
        for (source, preparation_reached) in [
            ("proc p {x} {return [expr {$x + 1}]}", false),
            ("proc p {} {return [expr {$missing + 1}]}; p", true),
            ("proc p {x} {return [expr {$x + 1}]}; mystery; p 1", false),
        ] {
            let module = native_return_module(source);
            let body = &module
                .procedures
                .get(&fixture_id(&module.procedures, "::p"))
                .expect("authored fixture body")
                .body;
            assert_eq!(
                body.facts.implicit_math_invocations,
                [] as [tcl_compiler::command_binding::SourceMathInvocation; 0]
            );
            // Reached preparation precedes the missing-variable failure; it
            // supplies neither a normal result nor admission of the Return.
            assert_eq!(
                !body.facts.expression_preparations.is_empty(),
                preparation_reached
            );
            assert!(body.statements.iter().all(|statement| {
                let Some(tokens) = statement.tokens() else {
                    return true;
                };
                tokens.source_binding().is_none_or(|binding| {
                    binding.proved_execution_target().is_none()
                        && !binding.original_arguments_complete_normally(tokens)
                        && binding.original_normal_result(tokens).is_none()
                })
            }));
        }
    }

    #[test]
    fn sole_return_option_spelling_is_original_result_data() {
        crate::install_surfaces();
        let module = lower_to_ir("return -code", reg().facts());
        assert!(
            matches!(&module.top_level.statements[0], Statement::Return { value: Some(value), .. } if value == "-code")
        );
    }

    #[test]
    fn return_with_options_emits_barrier() {
        crate::install_surfaces();
        let m = lower_to_ir("return -code error oops", reg().facts());
        match &m.top_level.statements[0] {
            Statement::Barrier {
                reason, command, ..
            } => {
                assert_eq!(reason, "return with options");
                assert_eq!(command, "return");
            }
            other => panic!("expected Barrier, got {other:?}"),
        }
    }

    /// The first statement of procedure `p` in `source` lowered under
    /// `dialect`.
    fn lowered_in_p(source: &str, dialect: &str) -> Statement {
        let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
        let m = lower_to_ir(source, registry.facts());
        fixture_id_if_present(&m.procedures, "::p")
            .and_then(|id| m.procedures.get(&id))
            .and_then(|p| p.body.statements.first())
            .cloned()
            .expect("the procedure's first statement")
    }

    /// A `return` with options lowers as the registry decodes it: at its own
    /// level `ok`, `error`, `break` and `continue` are a call the CFG reads
    /// through the same decoding, and options 8.4 rejects are one too; one
    /// that leaves the procedure is the `return with options` barrier, as one
    /// whose release is not named is, and a lone last word is the result
    /// whatever it starts with.
    #[test]
    fn return_options_lower_as_the_registry_decodes_them() {
        crate::install_surfaces();
        let call = |statement: &Statement| matches!(statement, Statement::Call { command, .. } if command == "return");
        let barrier = |statement: &Statement| matches!(statement, Statement::Barrier { reason, .. } if reason == "return with options");
        for body in [
            "return -level 0 -code ok x",
            "return -level 0 -code error boom",
            "return -level 0 -code break",
            "return -level 0 -code 4",
            "return -code ok -level 0 x",
        ] {
            let source = format!("proc p {{}} {{{body}}}");
            assert!(call(&lowered_in_p(&source, "tcl8.6")), "{body}");
        }
        for body in [
            "return -code error boom",
            "return -level 1 -code ok x",
            "return -level 0 -code return x",
            "return -level 0 -code 5 x",
            "return -level $l -code ok x",
            "return a b",
        ] {
            let source = format!("proc p {{}} {{{body}}}");
            assert!(barrier(&lowered_in_p(&source, "tcl8.6")), "{body}");
        }
        assert!(call(&lowered_in_p(
            "proc p {} {return -level 0 -code ok x}",
            "tcl8.4"
        )));
        let m = lower_to_ir("proc p {} {return -level 0 -code ok x}", reg().facts());
        assert!(barrier(
            &m.procedures
                .get(&fixture_id(&m.procedures, "::p"))
                .expect("authored fixture body")
                .body
                .statements[0]
        ));
        match lowered_in_p("proc p {} {return -code}", "tcl8.6") {
            Statement::Return { value, .. } => assert_eq!(value.as_deref(), Some("-code")),
            other => panic!("expected Return, got {other:?}"),
        }
    }

    #[test]
    fn return_with_expansion_emits_barrier() {
        crate::install_surfaces();
        // Native evaluation reads args before dispatch. An absent operand
        // reaches no Return handler; successful expansion still lacks the
        // original one-to-one slots required by structured Return lowering.
        for (source, entered) in [
            ("return {*}$args", false),
            ("set args {42}; return {*}$args", true),
        ] {
            let module = native_return_module(source);
            let statement = module.top_level.statements.last().unwrap();
            let Statement::Call {
                command,
                tokens: Some(tokens),
                ..
            } = statement
            else {
                panic!(
                    "expanded Return must retain generic original argv: {:?}",
                    std::mem::discriminant(statement)
                );
            };
            assert_eq!(command, "return");
            assert!(matches!(
                tokens.words().get(1),
                Some(tcl_source::words::WordExpr::Expand { .. })
            ));
            assert_eq!(
                tokens
                    .source_binding()
                    .unwrap()
                    .proved_execution_target()
                    .is_some(),
                entered
            );
        }
    }

    #[test]
    fn dispatcher_routes_return_through_try_lower_hook() {
        crate::install_surfaces();
        // The shared dispatcher in ``lowering_hooks::try_lower_hook``
        // must route ``return`` and ``expr`` to this module.
        let m = lower_to_ir("proc f {} { return 1 }\nexpr {1}", reg().facts());
        assert!(fixture_id_if_present(&m.procedures, "::f").is_some());
        let body = &m
            .procedures
            .get(&fixture_id(&m.procedures, "::f"))
            .expect("authored fixture body")
            .body
            .statements;
        assert!(body.iter().any(|s| matches!(s, Statement::Return { .. })));
        assert!(
            m.top_level
                .statements
                .iter()
                .any(|s| matches!(s, Statement::ExprEval { .. }))
        );
    }

    // The `return` hook's shapes, through real source lowered by the public
    // `lower_to_ir` (the in-crate originals called the private
    // `try_lower_return` on hand-built `LoweringCommand`s).

    /// The one statement `source` lowers to as the body of a tcl8.6
    /// procedure whose parameters it may read.
    fn lowered(source: &str) -> Statement {
        let module = lower_to_ir(
            &format!("proc p {{result args}} {{{source}}}"),
            reg().facts(),
        );
        let body = &module
            .procedures
            .get(&fixture_id(&module.procedures, "::p"))
            .expect("authored fixture body")
            .body;
        assert_eq!(body.statements.len(), 1, "{source}");
        body.statements[0].clone()
    }

    #[test]
    fn unit_return_simple_value() {
        crate::install_surfaces();
        match lowered("return $result") {
            Statement::Return {
                value,
                expr,
                braced,
                ..
            } => {
                // Lowering spells the variable reference in its braced form.
                assert_eq!(value.as_deref(), Some("${result}"));
                assert!(expr.is_none());
                assert!(!braced);
            }
            other => panic!("expected Return, got {other:?}"),
        }
    }

    #[test]
    fn unit_return_no_args() {
        crate::install_surfaces();
        match lowered("return") {
            Statement::Return { value, .. } => assert!(value.is_none()),
            other => panic!("expected Return, got {other:?}"),
        }
    }

    #[test]
    fn unit_return_extra_values_preserve_runtime_arity_error() {
        crate::install_surfaces();
        assert!(!matches!(
            lowered("return first second"),
            Statement::Return { .. }
        ));
    }

    #[test]
    fn unit_return_dash_first_arg_is_barrier() {
        crate::install_surfaces();
        assert!(matches!(
            lowered("return -code error"),
            Statement::Barrier { .. }
        ));
    }

    #[test]
    fn unit_return_expansion_is_barrier() {
        crate::install_surfaces();
        // An expanded value is never folded into a `Return` (the hook's
        // own barrier is not reached: lowering keeps the generic call).
        assert!(!matches!(
            lowered("return {*}$args"),
            Statement::Return { .. }
        ));
    }

    #[test]
    fn unit_return_braced_value_marks_braced() {
        crate::install_surfaces();
        match lowered("return {hello}") {
            Statement::Return { braced, .. } => assert!(braced),
            other => panic!("expected Return, got {other:?}"),
        }
    }
}
