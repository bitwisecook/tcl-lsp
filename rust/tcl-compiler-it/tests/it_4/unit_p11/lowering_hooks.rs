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

//! Moved from `tcl-compiler/src/lowering_hooks.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::alias::CommandAliasMap;
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::lowering_hooks::*;
use tcl_lexer::LexerConfig;
use tcl_lexer::Span;
use tcl_registry::CommandRegistry;
use tcl_registry::hooks::LoweringHookId;

/// The statement `src` lowers to under `dialect` — the configuration a
/// real host builds, so the `{*}` grammar matches the document's.
fn first_stmt_for_dialect(src: &str, dialect: &'static tcl_dialect::DialectProfile) -> Statement {
    let registry = tcl_registry::model::ingress::static_context_for_profile(dialect).commands();
    let m = tcl_compiler::lowering::lower_to_ir_with_config(
        src,
        registry.facts(),
        tcl_lexer::LexerConfig::from_grammar(dialect.grammar),
    );
    m.top_level.statements[0].clone()
}

/// A computed name may not wear a static-assign shape.
///
/// Under a grammar with no `{*}` expansion the word `{*}$n` is the literal
/// `*` welded to `$n`, whose *representative* token is the braced `{*}` —
/// literal enough to slip past the arg-kind check, computed enough that
/// `AssignConst`'s static-name contract is a lie.  It must stay a `Call`,
/// the form `dynamic_names::scan_command` inspects.
#[test]
fn lower_set_refuses_a_computed_name_under_an_expansionless_grammar() {
    crate::install_surfaces();
    for dialect in ["tcl8.4", "f5-irules"] {
        for src in ["set {*}$n 1", "set x$n 1", "set pre[f] 1"] {
            let stmt = first_stmt_for_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                matches!(&stmt, Statement::Call { command, .. } if command == "set"),
                "{dialect}: {src:?} must stay a Call, got {stmt:?}",
            );
        }
    }
}

/// The gate reads the *word*, not just its text: these names are spelled
/// out (a backslash-escaped `$`, a brace-quoted `$n`) or name a static
/// array whose key alone is computed, so they keep their typed assignment.
#[test]
fn lower_set_keeps_the_static_assign_for_a_spelled_out_name() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl8.6", "tcl8.4", "f5-irules"] {
        for src in ["set x 1", "set {$n} 1", "set \\$x 1", "set a($i) 1"] {
            let stmt = first_stmt_for_dialect(
                src,
                tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
            );
            assert!(
                matches!(
                    &stmt,
                    Statement::AssignConst { .. }
                        | Statement::AssignValue { .. }
                        | Statement::AssignExpr { .. }
                ),
                "{dialect}: {src:?} must keep its typed assignment, got {stmt:?}",
            );
        }
    }
}

/// Under 9.0 `{*}$n` is a real expansion, which `has_expansion` rejects —
/// the expansionless-name gate must not be what decides this case.
#[test]
fn lower_set_leaves_the_expanded_name_word_on_its_existing_path() {
    crate::install_surfaces();
    for dialect in ["tcl9.0", "tcl8.6"] {
        let stmt = first_stmt_for_dialect(
            "set {*}$n 1",
            tcl_registry::model::ingress::resolve_environment(dialect).analyser_profile(),
        );
        let Statement::Call {
            command, tokens, ..
        } = &stmt
        else {
            panic!("{dialect}: expected Call, got {stmt:?}");
        };
        assert_eq!(command, "set");
        assert_eq!(
            tokens.as_ref().and_then(|t| t.expand_word.clone()),
            Some(vec![false, true, false]),
            "{dialect}: the word must still be marked as expanded",
        );
    }
}

#[test]
fn lower_set_preserves_leading_zeros() {
    crate::install_surfaces();
    // ``set arg 0005`` must store ``0005`` verbatim — folding
    // to ``5`` would destroy the source-level repr that
    // ``puts $arg`` / ``string length $arg`` / ``expr "0005"``
    // depend on.
    // The leading-zero rejection in `parse_decimal_int` already
    // kicks the value to the `AssignValue` path; the
    // `int_val == value.trim()` guard is a redundant safety
    // check that catches any future loosening of
    // `parse_decimal_int`.
    let m = tcl_compiler::lowering::lower_to_ir(
        "set arg 0005",
        CommandRegistry::build_default()
            .project_for_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .facts(),
    );
    let value = match &m.top_level.statements[0] {
        Statement::AssignConst { value, .. } | Statement::AssignValue { value, .. } => {
            value.clone()
        }
        other => panic!("expected AssignConst or AssignValue, got {other:?}"),
    };
    assert_eq!(value, "0005");
}

#[test]
fn lower_set_preserves_leading_whitespace_in_value() {
    crate::install_surfaces();
    // ``parse_decimal_int`` trims its input, so the
    // ``int_val == value.trim()`` check in ``lower_set`` would
    // still accept leading-whitespace shapes; the tightened
    // ``value == int_val`` check rejects them and sends ``" 5"``
    // through the ``AssignValue`` path with the spelling
    // preserved.  Use the brace form so the segmenter passes the
    // literal text through without trimming on its end.
    let m = tcl_compiler::lowering::lower_to_ir(
        "set arg { 5}",
        CommandRegistry::build_default()
            .project_for_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .facts(),
    );
    let value = match &m.top_level.statements[0] {
        Statement::AssignConst { value, .. } | Statement::AssignValue { value, .. } => {
            value.clone()
        }
        other => panic!("expected AssignConst or AssignValue, got {other:?}"),
    };
    assert!(
        value.starts_with(' '),
        "expected leading whitespace preserved, got {value:?}",
    );
}

#[test]
fn lower_set_folds_canonical_decimal_form() {
    crate::install_surfaces();
    // Canonical decimal spelling — ``5`` parses to ``5`` and
    // can fold without losing repr fidelity.
    let m = tcl_compiler::lowering::lower_to_ir(
        "set arg 5",
        CommandRegistry::build_default()
            .project_for_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .facts(),
    );
    if let Statement::AssignConst { value, .. } = &m.top_level.statements[0] {
        assert_eq!(value, "5");
    } else {
        panic!("expected AssignConst");
    }
}

/// The concrete def names of the first lowered statement.
fn first_stmt_defs(src: &str) -> Vec<String> {
    let m = tcl_compiler::lowering::lower_to_ir(
        src,
        CommandRegistry::build_default()
            .project_for_profile(
                tcl_registry::model::ingress::resolve_environment("tcl8.6").analyser_profile(),
            )
            .facts(),
    );
    match &m.top_level.statements[0] {
        Statement::Call { defs, .. } => defs.clone(),
        other => panic!("expected Call, got {other:?}"),
    }
}

#[test]
fn append_literal_name_records_def() {
    crate::install_surfaces();
    // FP-guard for: a literal target still records a def.
    assert_eq!(first_stmt_defs("append x foo"), vec!["x".to_string()]);
    assert_eq!(
        first_stmt_defs("lappend items a b"),
        vec!["items".to_string()]
    );
}

#[test]
fn append_substituted_or_expanded_name_records_no_def() {
    crate::install_surfaces();
    // `append $x foo` writes through a substituted name —
    // recording defs=["x"] fabricates a def of the wrong variable. And
    // `append {*}$args` makes args[0] the expanded *read* list. Both must
    // record no concrete def (the registry side-effect model resolves the
    // real write, resolve_place → Unknown).
    assert!(
        first_stmt_defs("append $x foo").is_empty(),
        "substituted name must not record a concrete def",
    );
    assert!(
        first_stmt_defs("lappend {*}$args").is_empty(),
        "{{*}} expansion must not record a concrete def",
    );
    assert!(
        first_stmt_defs("append [pick] foo").is_empty(),
        "command-substituted name must not record a concrete def",
    );
}

/// Registry must drive the lowering-hook dispatch — `set`'s
/// hook ID must come from [`tcl_registry::CommandSpec`], not a
/// compiler-side name table.
#[test]
fn registry_set_spec_carries_lowering_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("set").expect("set is registered");
    assert_eq!(spec.lowering_hook, Some(LoweringHookId::Set));
}

/// Same check for `expr` — the registry-side hook ID must be
/// the canonical source of truth, not a compiler dispatch table.
#[test]
fn registry_expr_spec_carries_lowering_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("expr").expect("expr is registered");
    assert_eq!(spec.lowering_hook, Some(LoweringHookId::Expr));
}

/// `incr`'s hook is also stamped on the registry side.
#[test]
fn registry_incr_spec_carries_lowering_hook() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let spec = registry.get("incr").expect("incr is registered");
    assert_eq!(spec.lowering_hook, Some(LoweringHookId::Incr));
}

/// Structured-command specs declare their canonical
/// `LoweringHookId` so downstream consumers (LSP / compiler
/// explorer / coverage audit) can dispatch through the
/// registry-typed identifier rather than re-parsing names.
/// The dispatcher returns `None` for these hooks (the lowerer's
/// per-command methods need `&mut self`); runtime dispatch flows
/// through `lower_command`'s dispatch instead.
#[test]
fn structured_specs_declare_lowering_hook_ids() {
    crate::install_surfaces();
    let mut registry = CommandRegistry::build_default();
    registry.load_irules();
    let pairs: &[(&str, LoweringHookId)] = &[
        ("proc", LoweringHookId::Proc),
        ("when", LoweringHookId::When),
        ("if", LoweringHookId::If),
        ("switch", LoweringHookId::Switch),
        ("for", LoweringHookId::For),
        ("while", LoweringHookId::While),
        ("foreach", LoweringHookId::Foreach),
        ("lmap", LoweringHookId::Lmap),
        ("catch", LoweringHookId::Catch),
        ("try", LoweringHookId::Try),
        ("dict", LoweringHookId::Dict),
        ("eval", LoweringHookId::Eval),
        ("uplevel", LoweringHookId::Uplevel),
    ];
    for (name, hook) in pairs {
        let spec = registry.get(name).expect("registered");
        assert_eq!(
            spec.lowering_hook,
            Some(*hook),
            "{name} should declare {hook:?}",
        );
    }
    // `namespace eval` is subcommand-scoped.
    let ns = registry.get("namespace").expect("namespace registered");
    let eval_sub = ns.resolve_subcommand("eval").expect("namespace eval");
    assert_eq!(eval_sub.lowering_hook, Some(LoweringHookId::NamespaceEval),);
}

/// End-to-end: routing `set` through `try_lower_hook` returns
/// the typed `AssignConst` form via the registry-resolved hook.
#[test]
fn try_lower_hook_routes_set_via_registry() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let aliases = CommandAliasMap::new();
    let args = vec!["x".to_string(), "hello".to_string()];
    let single = vec![true, true, true];
    let kinds = vec![ArgTokenKind::Esc, ArgTokenKind::Str];
    let cmd = LoweringCommand {
        span: Span::new(0, 13),
        name: "set",
        resolution_namespace: "::",
        args: &args,
        single_token_word: &single,
        expand_word: None,
        tokens: None,
        arg_kinds: &kinds,
        dialect: None,
        lexer_config: LexerConfig::default(),
    };
    let result = try_lower_hook(&cmd, &aliases, registry.facts(), None, false);
    assert!(
        matches!(result, Some(Statement::AssignConst { .. })),
        "expected AssignConst from registry-driven dispatch; got {result:?}",
    );
}

/// A command with no `lowering_hook` must return `None` from
/// `try_lower_hook` so the caller falls through to the generic
/// `Statement::Call` path.
#[test]
fn try_lower_hook_returns_none_for_uncovered_command() {
    crate::install_surfaces();
    let registry = CommandRegistry::build_default();
    let aliases = CommandAliasMap::new();
    let args = vec!["greetings".to_string()];
    let single = vec![true, true];
    let kinds = vec![ArgTokenKind::Esc];
    let cmd = LoweringCommand {
        span: Span::new(0, 4),
        name: "puts",
        resolution_namespace: "::",
        args: &args,
        single_token_word: &single,
        expand_word: None,
        tokens: None,
        arg_kinds: &kinds,
        dialect: None,
        lexer_config: LexerConfig::default(),
    };
    assert!(try_lower_hook(&cmd, &aliases, registry.facts(), None, false).is_none());
}
#[test]
fn conditional_original_expression_topology_is_analysis_only() {
    crate::install_surfaces();
    for name in ["tcl8.4", "tcl8.5", "tcl8.6", "tcl9.0", "tcl9.1"] {
        let profile = tcl_dialect::DialectProfile::find(name).unwrap();
        let registry = tcl_registry::model::ingress::static_context_for_profile(profile).commands();
        let source = "proc add {b c} {set temporary [expr {$b+$c}]; return [expr {$b+$c}]}";
        let unit = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
            source,
            registry.facts(),
            false,
            profile,
        );
        let body = &unit
            .ir_module
            .procedures
            .get(&fixture_id(&unit.ir_module.procedures, "::add"))
            .expect("authored fixture body")
            .body;
        assert!(
            matches!(
                &body.statements[0],
                Statement::AssignExpr {
                    expr: tcl_compiler::expr_ast::ExprNode::Binary { .. },
                    ..
                }
            ),
            "{name}"
        );
        assert!(
            matches!(
                &body.statements[1],
                Statement::Return {
                    expr: Some(tcl_compiler::expr_ast::ExprNode::Binary { .. }),
                    ..
                }
            ),
            "{name}"
        );
        for site in body.command_binding_sites.iter() {
            let tokens = site.source_tokens.as_ref().unwrap();
            let binding = tokens.source_binding().unwrap();
            assert!(binding.proved_execution_target().is_none());
            assert!(!binding.original_invocation_completes_normally(tokens));
            assert!(binding.original_normal_result(tokens).is_none());
        }
        let changed = tcl_compiler::compilation_unit::CompilationUnit::build_for_profile(
            "rename expr original; proc expr args {return custom}; proc add {b c} {return [expr {$b+$c}]}",
            registry.facts(),
            false,
            profile,
        );
        assert!(
            !matches!(
                changed
                    .ir_module
                    .procedures
                    .get(&fixture_id(&changed.ir_module.procedures, "::add"))
                    .expect("authored fixture body")
                    .body
                    .statements[0],
                Statement::Return { expr: Some(_), .. }
            ),
            "{name}"
        );
    }
}

/// The statements `source` lowers to against the shipped registry projected
/// for `environment`'s analyser profile.
fn lowered(source: &str, environment: &str) -> Vec<Statement> {
    tcl_compiler::lowering::lower_to_ir(
        source,
        CommandRegistry::build_default()
            .project_for_profile(
                tcl_registry::model::ingress::resolve_environment(environment).analyser_profile(),
            )
            .facts(),
    )
    .top_level
    .statements
}

/// The statements `source` lowers to with `environment`'s resolved analysis
/// input (the context a document analysis lowers under).
fn lowered_in_context(source: &str, environment: &str) -> Vec<Statement> {
    let environment = tcl_compiler::environment_ingress::resolve_environment(environment);
    let context = environment.default_context_registry();
    let profile = environment.unit_profile();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        LexerConfig::for_file_grammar(profile.grammar),
    );
    tcl_compiler::lowering::lower_to_ir_with(
        tcl_compiler::lowering::Lowerer::with_config(
            context.commands().facts(),
            input.lexer_config(),
        )
        .with_resolved_analysis_input(input),
        source,
    )
    .top_level
    .statements
}

/// The expression `set x [WORD]` lowers to, when its bracketed word is a
/// single-argument `expr` (the public face of the private
/// `extract_single_expr_arg`), rendered as text; `None` otherwise.
fn bracketed_expr(prefix: &str, word: &str) -> Option<String> {
    let statements = lowered_in_context(&format!("{prefix}set x [{word}]"), "tcl8.6");
    match statements.last()? {
        Statement::AssignExpr { name, expr, .. } => {
            assert_eq!(name, "x");
            Some(tcl_compiler::expr_ast::expr_text(expr))
        }
        _ => None,
    }
}

fn expr_text_of(text: &str) -> String {
    tcl_compiler::expr_ast::expr_text(&tcl_compiler::parse_expr_for_profile(text, None))
}

#[test]
fn extract_expr_arg_basic() {
    crate::install_surfaces();
    assert_eq!(
        bracketed_expr("set a 1; set b 2\n", "expr {$a + $b}"),
        Some(expr_text_of("$a + $b"))
    );
}

#[test]
fn extract_expr_arg_too_many_words() {
    crate::install_surfaces();
    assert_eq!(bracketed_expr("", "expr $a + $b"), None);
}

#[test]
fn extract_expr_arg_refuses_a_second_command() {
    crate::install_surfaces();
    assert_eq!(bracketed_expr("", "expr; {1+2}"), None);
    assert_eq!(bracketed_expr("", "expr {1+2};"), Some(expr_text_of("1+2")));
}

#[test]
fn extract_expr_arg_rooted_head_uses_registry_identity() {
    crate::install_surfaces();
    assert_eq!(
        bracketed_expr("", "::expr {1+2}"),
        Some(expr_text_of("1+2"))
    );
}

#[test]
fn extract_expr_arg_refuses_a_computed_head() {
    crate::install_surfaces();
    assert_eq!(bracketed_expr("", "$expr {1+2}"), None);
    assert_eq!(bracketed_expr("", "[pick] {1+2}"), None);
}

#[test]
fn lower_set_const() {
    crate::install_surfaces();
    let result = lowered("set x {hello}", "tcl8.6").remove(0);
    assert!(
        matches!(result, Statement::AssignConst { .. }),
        "expected AssignConst; got {result:?}"
    );
}

#[test]
fn lower_set_int() {
    crate::install_surfaces();
    let result = lowered("set x 42", "tcl8.6").remove(0);
    assert!(
        matches!(result, Statement::AssignConst { .. }),
        "expected AssignConst for integer; got {result:?}"
    );
}
