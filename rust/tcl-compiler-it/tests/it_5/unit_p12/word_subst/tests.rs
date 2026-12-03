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
use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::compilation_unit::CompilationUnit;
use tcl_compiler::word_subst::*;
use tcl_registry::model::DocumentCommandSurface;
use tcl_source::words::WordExpr;

#[test]
fn single_command_parts_keep_selected_grammar_and_original_word_geometry() {
    crate::install_surfaces();
    let tcl = tcl_lexer::LexerConfig::default();
    let jim = tcl_lexer::LexerConfig::for_file_grammar(
        tcl_registry::model::ingress::static_context_for("jimtcl")
            .commands()
            .profile()
            .expect("selected Jim fixture profile")
            .grammar,
    );
    let tcl_parts = single_command_source_parts(
        "[list a\u{b}b]",
        tcl,
        SingleCommandSourcePurpose::CommandSubstitution,
    )
    .unwrap();
    let jim_parts = single_command_source_parts(
        "[list a\u{b}b]",
        jim,
        SingleCommandSourcePurpose::CommandSubstitution,
    )
    .unwrap();
    assert_eq!(
        tcl_parts
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>(),
        ["list", "a", "b"]
    );
    assert_eq!(
        jim_parts
            .iter()
            .map(|part| part.text.as_str())
            .collect::<Vec<_>>(),
        ["list", "a\u{b}b"]
    );
    let parts = single_command_source_parts(
        r#"[list {a [inert]} "prefix[set x {]}]suffix" {*}$args]"#,
        tcl,
        SingleCommandSourcePurpose::CommandSubstitution,
    )
    .unwrap();
    assert_eq!(
        parts,
        vec![
            SingleCommandSourcePart {
                text: "list".into(),
                braced: false,
                expand: false
            },
            SingleCommandSourcePart {
                text: "a [inert]".into(),
                braced: true,
                expand: false
            },
            SingleCommandSourcePart {
                text: "prefix[set x {]}]suffix".into(),
                braced: false,
                expand: false
            },
            SingleCommandSourcePart {
                text: "$args".into(),
                braced: false,
                expand: true
            },
        ]
    );
    assert!(
        single_command_source_parts(
            "[list {missing]",
            tcl,
            SingleCommandSourcePurpose::CommandSubstitution
        )
        .is_none()
    );
    assert!(
        single_command_source_parts(
            "[list a; list b]",
            tcl,
            SingleCommandSourcePurpose::CommandSubstitution
        )
        .is_none()
    );
    assert!(
        single_command_source_parts(
            r#"[list "a"b]"#,
            tcl,
            SingleCommandSourcePurpose::CommandSubstitution
        )
        .is_none()
    );
    let script =
        single_command_source_parts("[set x]", tcl, SingleCommandSourcePurpose::Script).unwrap();
    assert_eq!(script[0].text, "[set x]");
    let substitution = single_command_source_parts(
        "[set x]",
        tcl,
        SingleCommandSourcePurpose::CommandSubstitution,
    )
    .unwrap();
    assert_eq!(substitution[0].text, "set");
}

#[test]
fn original_extracted_surface_keeps_bom_before_comment_and_no_point_receipt() {
    crate::install_surfaces();
    // naming.source.original-configured-script-completeness
    // docs/design/analysis/name-resolution-proofs/source-original-configured-script-completeness.md
    // Lexical extracted-surface utility; no original point/ExprBool/Normal receipt.
    let mut prepared = tcl_compiler::analyser::Analyser::new();
    let input = prepared.prepare_analysis_input("tcl9.1").unwrap();
    let registry = input.borrowed_context_registry().commands();
    let surface = DocumentCommandSurface::new(registry.facts(), None);
    let whole = "expr {\u{feff}# [dict size DATA]}";
    let text = whole
        .strip_prefix("expr {")
        .unwrap()
        .strip_suffix('}')
        .unwrap();
    let calls = lifted_calls_in_text(text, Some(6), input.lexer_config(), &surface);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].command, "dict");
    assert_eq!(calls[0].args, ["size", "DATA"]);
    assert_eq!(
        whole.get(calls[0].span.as_range()),
        Some("[dict size DATA]")
    );
    assert!(
        calls[0]
            .tokens
            .as_ref()
            .unwrap()
            .facts
            .source_binding
            .is_none()
    );
}

#[test]
fn actual_entry_grammar_precedes_assistance_during_lowering_and_nested_lifting() {
    crate::install_surfaces();
    let registry = registry();
    let assistance = tcl_lexer::LexerConfig::for_dialect("tcl8.6");
    let jim = tcl_native_model::InvocationDialect::of_point(
        tcl_dialect::model::DialectPoint::canonical(tcl_dialect::model::Release::JIM_0_84),
    );
    let mut lowerer = tcl_compiler::lowering::Lowerer::with_config(registry.facts(), assistance);
    lowerer.set_source_analysis_options(tcl_compiler::command_binding::SourceAnalysisOptions {
        invocation_dialect: Some(jim),
        ..tcl_compiler::command_binding::SourceAnalysisOptions::default()
    });
    let module = lowerer.lower("puts $café [puts $café]");
    assert_eq!(
        module.native_lexer_config(),
        assistance.with_grammar(jim.lexer_grammar)
    );
    let tokens = module.top_level.statements[0]
        .tokens()
        .expect("original words");
    assert_eq!(
        tokens.words()[1]
            .sole_variable_substitution()
            .map(|(text, _)| text),
        Some("$café")
    );
    let lifted = tcl_compiler::word_subst::lifted_calls(Some(tokens), assistance);
    assert_eq!(lifted.len(), 1);
    assert_eq!(
        lifted[0].arg_words[0]
            .sole_variable_substitution()
            .map(|(text, _)| text),
        Some("$café")
    );
    let nested = lifted[0].tokens.as_ref().expect("nested source carrier");
    assert_eq!(
        nested.native_lexer_config(assistance),
        assistance.with_grammar(jim.lexer_grammar)
    );
}

#[test]
fn unknown_execution_dialect_keeps_the_supplied_lexical_policy() {
    crate::install_surfaces();
    let registry = registry();
    let config = tcl_lexer::LexerConfig::for_dialect("jim");
    let mut lowerer = tcl_compiler::lowering::Lowerer::with_config(registry.facts(), config);
    lowerer.set_source_analysis_options(
        tcl_compiler::command_binding::SourceAnalysisOptions::default(),
    );
    let module = lowerer.lower("puts $café");
    assert_eq!(module.native_lexer_config(), config);
    let tokens = module.top_level.statements[0]
        .tokens()
        .expect("original words");
    assert_eq!(tokens.native_lexer_config(config), config);
    assert_eq!(
        tokens.words()[1]
            .sole_variable_substitution()
            .map(|(text, _)| text),
        Some("$café")
    );
}

fn registry() -> tcl_registry::CommandRegistry {
    tcl_registry::CommandRegistry::build_default()
}

/// Every substitution lifted from the single `Call` in a one-statement proc.
fn lift_calls(body: &str) -> Vec<LiftedCall> {
    let reg = registry();
    let src = format!("proc f {{x}} {{\n {body}\n}}");
    let cu = CompilationUnit::build_for(&src, reg.facts(), false);
    let fu = cu.function("::f").expect("proc lowered");
    let config = tcl_lexer::LexerConfig::for_profile(reg.profile());
    let mut out = Vec::new();
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            if let Statement::Call { tokens, .. } = stmt {
                out.extend(lifted_calls(tokens.as_ref(), config));
            }
        }
    }
    out
}

/// Lift the substitutions of the single `Call` in a one-statement proc.
fn lift(body: &str) -> Vec<(String, Vec<String>)> {
    lift_calls(body)
        .into_iter()
        .map(|c| (c.command, c.args))
        .collect()
}

/// The whole point of reading `word_exprs` rather than the argument text:
/// Tcl substitutes `[…]` in a bare or quoted word and **not** in a braced
/// one, but `Statement::Call::args` renders all three identically as
/// `[lindex $x 0]`. Lifting from that text would report a command Tcl
/// never runs.
#[test]
fn braced_word_is_not_a_substitution() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts [lindex $x 0]"),
        vec![("lindex".to_owned(), vec!["$x".to_owned(), "0".to_owned()])],
        "a bare `[…]` word runs"
    );
    assert_eq!(
        lift("puts \"[lindex $x 0]\""),
        vec![("lindex".to_owned(), vec!["$x".to_owned(), "0".to_owned()])],
        "a quoted `[…]` runs too"
    );
    assert_eq!(
        lift("puts {[lindex $x 0]}").len(),
        0,
        "a braced `[…]` is literal text, never run"
    );
}

/// Lift with a registry, so brace-quoted expression words are descended.
fn lift_with_registry(body: &str) -> Vec<(String, Vec<String>)> {
    let reg = registry().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("tcl9.0").unit_profile(),
    );
    lift_with_selected_registry(body, &reg)
}

fn lift_with_selected_registry(
    body: &str,
    reg: &tcl_registry::CommandRegistry,
) -> Vec<(String, Vec<String>)> {
    let surface = tcl_registry::model::DocumentCommandSurface::new(reg.facts(), None);
    let src = format!("proc f {{x}} {{\n {body}\n}}");
    let cu = CompilationUnit::build_for(&src, reg.facts(), false);
    let fu = cu.function("::f").expect("proc lowered");
    let config = tcl_lexer::LexerConfig::for_profile(reg.profile());
    let mut out = Vec::new();
    for block in fu.cfg.blocks.values() {
        for stmt in &block.statements {
            let tokens = match stmt {
                Statement::Call { tokens, .. }
                | Statement::Barrier { tokens, .. }
                | Statement::AssignValue { tokens, .. } => tokens.as_ref(),
                _ => None,
            };
            out.extend(
                lifted_calls_with_surface(tokens, config, &surface)
                    .into_iter()
                    .map(|c| (c.command, c.args)),
            );
        }
    }
    out
}

/// A brace-quoted word is inert to the command parser but not to `expr`,
/// which re-parses it as an expression and runs the `[…]` in it. Which
/// words those are is the registry's answer, so only the registry-aware
/// lift takes them — `lifted_calls` has no way to tell `puts {[f]}` from
/// `expr {[f]}`.
#[test]
fn a_braced_expression_word_runs_its_substitutions() {
    crate::install_surfaces();
    assert_eq!(
        lift_with_registry("puts [expr {$x + [incr x]}]"),
        vec![
            ("incr".to_owned(), vec!["x".to_owned()]),
            ("expr".to_owned(), vec!["{$x + [incr x]}".to_owned()]),
        ],
        "the `incr` runs, and innermost-first puts it before its `expr`"
    );
    assert!(
        lift("puts [expr {$x + [incr x]}]")
            .iter()
            .all(|(command, _)| command != "incr"),
        "without a registry the braced word stays literal"
    );
}

/// `expr` concatenates its words into one expression before parsing it, so
/// a braced word anywhere in the list contributes to it. tclsh 8.6.18 and
/// 9.0.4 both print `3` then `2` for
/// `set x 1; puts [expr 1 + {[incr x]}]; puts $x`.
#[test]
fn a_concatenated_expression_word_runs_its_substitutions() {
    crate::install_surfaces();
    assert_eq!(
        lift_with_registry("puts [expr 1 + {[incr x]}]"),
        vec![
            ("incr".to_owned(), vec!["x".to_owned()]),
            (
                "expr".to_owned(),
                vec!["1".to_owned(), "+".to_owned(), "{[incr x]}".to_owned()],
            ),
        ]
    );
}

#[test]
fn jim_does_not_evaluate_a_rejected_variadic_expression_word() {
    crate::install_surfaces();
    let reg = registry().project_for_profile(
        tcl_registry::model::ingress::resolve_environment("jim").unit_profile(),
    );
    assert_eq!(
        lift_with_selected_registry("puts [expr 1 + {[incr x]}]", &reg),
        vec![(
            "expr".to_owned(),
            vec!["1".to_owned(), "+".to_owned(), "{[incr x]}".to_owned()],
        )],
    );
}

/// The descent is the registry's rule and not the brace: a braced word a
/// command does *not* evaluate as an expression is still literal text.
#[test]
fn a_braced_word_that_is_not_an_expression_stays_literal() {
    crate::install_surfaces();
    assert_eq!(
        lift_with_registry("puts {[lindex $x 0]}").len(),
        0,
        "`puts` reads its word as a value, so the `[…]` never runs"
    );
    assert!(
        lift_with_registry("puts [list {[lindex $x 0]}]")
            .iter()
            .all(|(command, _)| command != "lindex"),
        "nor does `list`'s"
    );
}

/// A `"…"` operand substitutes inside an expression; a `{…}` one does
/// not. Reading every [`tcl_compiler::expr_ast::ExprNode::String`] as inert
/// missed the call in `set r [expr {"[id 9]"}]`: tclsh 8.6.18 prints
/// `7` then `9` and `--profile standard` folded `id`'s body to
/// `return 7`, printing `7` twice.
#[test]
fn a_quoted_expression_operand_runs_its_substitutions() {
    crate::install_surfaces();
    let reg = registry();
    let surface = tcl_registry::model::DocumentCommandSurface::new(reg.facts(), None);
    let config = tcl_lexer::LexerConfig::for_profile(reg.profile());
    for (why, source, expected) in [
        (
            "a quoted operand substitutes",
            r#""[id 9]""#,
            vec!["id".to_owned()],
        ),
        ("a braced one does not", "{[id 9]}", Vec::new()),
        (
            "and so does one welded into a larger expression",
            r#""[id 9]" eq "9""#,
            vec!["id".to_owned()],
        ),
    ] {
        let expr = tcl_syntax::expr::parser::parse_expr_for_profile(source, reg.profile());
        assert_eq!(
            lifted_calls_in_expr(&expr, None, config, &surface)
                .iter()
                .map(|c| c.command.clone())
                .collect::<Vec<_>>(),
            expected,
            "{why}"
        );
    }
}

/// A substitution recovered from inside a brace-quoted word is anchored
/// back to the real source byte it came from.
///
/// Two offsets have to be right at once and neither shows up as wrong
/// behaviour, only as a wrong position: the word's site covers the `{…}`
/// that quoted it, so its content starts one byte in, and a lexer `Cmd`
/// token's span stops at the last byte *inside* the brackets, so the
/// closing `]` is taken back before parsing. The second was load-bearing
/// — without it the spelling came back as `[id 9` and every such
/// substitution was silently declined — and the first is invisible until
/// a consumer reports a position.
#[test]
fn a_substitution_inside_a_braced_word_keeps_its_source_offset() {
    crate::install_surfaces();
    let reg = registry();
    let surface = tcl_registry::model::DocumentCommandSurface::new(reg.facts(), None);
    let config = tcl_lexer::LexerConfig::for_profile(reg.profile());
    // `puts [expr {…}]` rather than a bare `expr {…}`: the latter fuses
    // into an `ExprEval` that keeps no words at all, which is the
    // `lifted_calls_in_expr` path rather than this one.
    let src = "proc f {x} {\n puts [expr {[id 9] > 5}]\n}";
    let want = src.find("[id 9]").expect("the call is in the source");
    let cu = CompilationUnit::build_for(src, reg.facts(), false);
    let fu = cu.function("::f").expect("proc lowered");
    let lifted: Vec<LiftedCall> = fu
        .cfg
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .filter_map(|stmt| match stmt {
            Statement::Call { tokens, .. } => tokens.as_ref(),
            _ => None,
        })
        .flat_map(|tokens| lifted_calls_with_surface(Some(tokens), config, &surface))
        .collect();

    // Both are real: `[expr …]` is a substitution the `puts` word runs,
    // and `id` is one the expression inside it runs.
    let mut names: Vec<String> = lifted.iter().map(|c| c.command.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["expr".to_owned(), "id".to_owned()]);
    let span = lifted
        .iter()
        .find(|c| c.command == "id")
        .expect("the nested call is lifted")
        .span;
    assert_eq!(
        (span.start() as usize, span.end() as usize),
        (want, want + "[id 9]".len()),
        "the span covers `[id 9]` exactly, brackets included: src[{}..{}] is {:?}",
        span.start(),
        span.end(),
        src.get(span.start() as usize..span.end() as usize)
    );
}

/// An expression surface with no words of its own — what a fused
/// `AssignExpr` or a `Branch` terminator keeps — still runs its `[…]`.
#[test]
fn an_expression_surface_runs_its_substitutions() {
    crate::install_surfaces();
    let reg = registry();
    let config = tcl_lexer::LexerConfig::for_profile(reg.profile());
    let expr = tcl_syntax::expr::parser::parse_expr_for_profile("[id 9] > 5", reg.profile());
    let surface = tcl_registry::model::DocumentCommandSurface::new(reg.facts(), None);
    let lifted = lifted_calls_in_expr(&expr, Some(100), config, &surface);
    assert_eq!(
        lifted
            .iter()
            .map(|c| (c.command.clone(), c.args.clone()))
            .collect::<Vec<_>>(),
        vec![("id".to_owned(), vec!["9".to_owned()])]
    );
    assert_eq!(
        lifted[0].span,
        tcl_lexer::Span::new(100, 106),
        "the base anchors the substitution back to its source offset"
    );
    assert_eq!(
        lifted_calls_in_text("[id 9] > 5", Some(100), config, &surface)
            .iter()
            .map(|c| c.command.clone())
            .collect::<Vec<_>>(),
        vec!["id".to_owned()],
        "the same holds for a surface read as raw text"
    );
}

/// Substitutions come back innermost-first — Tcl's evaluation order, so a
/// consumer replaying them moves its state exactly as the runtime does.
#[test]
fn nested_substitutions_are_innermost_first() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts [list [lindex $x 0]]"),
        vec![
            ("lindex".to_owned(), vec!["$x".to_owned(), "0".to_owned()]),
            ("list".to_owned(), vec!["[lindex $x 0]".to_owned()]),
        ]
    );
}

/// A substitution embedded in a larger word is still evaluated.
#[test]
fn substitution_inside_a_compound_word_is_lifted() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts a[lindex $x 0]b"),
        vec![("lindex".to_owned(), vec!["$x".to_owned(), "0".to_owned()])]
    );
}

/// A word with nothing to run costs nothing.
#[test]
fn words_without_substitutions_lift_nothing() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts $x"),
        [] as [(std::string::String, std::vec::Vec<std::string::String>); 0]
    );
    assert_eq!(
        lift("puts plain"),
        [] as [(std::string::String, std::vec::Vec<std::string::String>); 0]
    );
}

/// A substitution nested in a *quoted* word of another substitution still
/// runs — Tcl substitutes inside `"…"`. Recovering the nested command's
/// own words is what sees it; the argument text `"[lindex $x 0]"` starts
/// with a quote, so no `[`-prefix test over that text ever could.
///
/// Asserted on the commands and the inner call's own arguments; the outer
/// `list`'s argument *text* keeps the raw spelling.
#[test]
fn substitution_inside_a_quoted_nested_word_is_lifted() {
    crate::install_surfaces();
    let calls = lift_calls("puts [list \"[lindex $x 0]\"]");
    assert_eq!(
        calls.iter().map(|c| c.command.as_str()).collect::<Vec<_>>(),
        vec!["lindex", "list"]
    );
    assert_eq!(calls[0].args, vec!["$x".to_owned(), "0".to_owned()]);
}

/// The same for a substitution welded into a larger nested word.
#[test]
fn substitution_welded_into_a_nested_word_is_lifted() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts [list a[lindex $x 0]b]"),
        vec![
            ("lindex".to_owned(), vec!["$x".to_owned(), "0".to_owned()]),
            ("list".to_owned(), vec!["a[lindex $x 0]b".to_owned()]),
        ]
    );
}

/// …and the brace rule holds one level down too: a braced argument of a
/// nested command is literal text, not a command to run.
#[test]
fn braced_word_of_a_nested_substitution_is_not_run() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts [list {[lindex $x 0]}]"),
        vec![("list".to_owned(), vec!["{[lindex $x 0]}".to_owned()])]
    );
}

/// A substitution in the *command* position runs before the command it
/// spells is looked up.
#[test]
fn substitution_in_the_command_word_is_lifted() {
    crate::install_surfaces();
    assert_eq!(
        lift("puts [[lindex $x 0] 1]"),
        vec![
            ("lindex".to_owned(), vec!["$x".to_owned(), "0".to_owned()]),
            ("[lindex $x 0]".to_owned(), vec!["1".to_owned()]),
        ]
    );
}

/// `arg_words` is the segmenter's structure for the same words `args`
/// spells, index-aligned, so a consumer can tell a braced literal from a
/// word that substitutes without re-deciding it from the text.
#[test]
fn arg_words_align_with_args() {
    crate::install_surfaces();
    let calls = lift_calls("puts [list {a b} $x [set y] plain]");
    // `[set y]` is evaluated first, so the outer `list` is lifted last.
    let [_, lifted] = calls.as_slice() else {
        panic!("expected the inner `set` then the outer `list`, got {calls:?}");
    };
    assert_eq!(lifted.command, "list");
    assert_eq!(lifted.arg_words.len(), lifted.args.len());
    assert!(matches!(
        lifted.arg_words.as_slice(),
        [
            WordExpr::BracedLiteral { .. },
            WordExpr::Variable { .. },
            WordExpr::CommandSubstitution { .. },
            WordExpr::Literal { .. },
        ]
    ));
}

#[test]
fn whole_word_command_tokens_preserve_nested_word_forms() {
    crate::install_surfaces();
    let reg = registry();
    let config = tcl_lexer::LexerConfig::for_profile(reg.profile());
    for (body, expected) in [
        ("puts [info exists {p\\x75b}]", "p\\x75b"),
        ("puts \"[info exists pub]\"", "pub"),
    ] {
        let src = format!("proc f {{}} {{{body}}}");
        let cu = CompilationUnit::build_for(&src, reg.facts(), false);
        let fu = cu.function("::f").expect("proc lowered");
        let word = fu
            .cfg
            .blocks
            .values()
            .flat_map(|block| &block.statements)
            .find_map(|stmt| match stmt {
                Statement::Call {
                    tokens: Some(tokens),
                    ..
                } => tokens.words().get(1),
                _ => None,
            })
            .expect("puts argument word");
        let nested = whole_word_command_tokens(word, config).expect("nested command words");
        assert_eq!(
            nested.argv_texts,
            vec!["info".to_owned(), "exists".to_owned(), expected.to_owned()]
        );
    }

    let src = "proc f {} {puts {[info exists pub]}}";
    let cu = CompilationUnit::build_for(src, reg.facts(), false);
    let fu = cu.function("::f").expect("proc lowered");
    let word = fu
        .cfg
        .blocks
        .values()
        .flat_map(|block| &block.statements)
        .find_map(|stmt| match stmt {
            Statement::Call {
                tokens: Some(tokens),
                ..
            } => tokens.words().get(1),
            _ => None,
        })
        .expect("puts argument word");
    assert!(whole_word_command_tokens(word, config).is_none());
}
