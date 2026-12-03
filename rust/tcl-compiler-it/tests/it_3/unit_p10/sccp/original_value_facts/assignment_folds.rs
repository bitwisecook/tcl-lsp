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

//! Folding an assigned value word: literals, variable references, pure command substitutions and quoted or braced `expr`.

use super::*;
use tcl_compiler::command_binding::ir_facts::CommandTokensBinding;
use tcl_values::expr::FoldPolicy;

#[test]
fn evaluate_def_assign_value_folds_list_cmd() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "x", "[list a b c]", 1);
    let result = evaluate_pristine(&stmt, &HashMap::new(), &ssa, FoldPolicy::default());
    match result {
        LatticeValue::Const(ConstValue::String(s)) => assert_eq!(s.as_str(), "a b c"),
        other => panic!("expected Const(String), got {other:?}"),
    }
}

#[test]
fn evaluate_def_assign_value_folds_llength_literal() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "n", "[llength {a b c d}]", 1);
    assert_eq!(
        evaluate_pristine(&stmt, &HashMap::new(), &ssa, FoldPolicy::default()),
        LatticeValue::Const(ConstValue::int(4))
    );
}

#[test]
fn evaluate_def_assign_value_folds_string_length() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "n", "[string length \"hello\"]", 1);
    assert_eq!(
        evaluate_pristine(&stmt, &HashMap::new(), &ssa, FoldPolicy::default()),
        LatticeValue::Const(ConstValue::int(5))
    );
}

#[test]
fn evaluate_def_assign_value_folds_expr_cmd_subst() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "x", "[expr {1 + 2}]", 1);
    assert_eq!(
        evaluate_pristine(&stmt, &HashMap::new(), &ssa, FoldPolicy::default()),
        LatticeValue::Const(ConstValue::int(3))
    );
}

#[test]
fn evaluate_def_assign_value_folds_format_literal() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let stmt = assign_value_stmt(&mut ssa, "s", "[format \"%d-%d\" 1 2]", 1);
    match evaluate_pristine(&stmt, &HashMap::new(), &ssa, FoldPolicy::default()) {
        LatticeValue::Const(ConstValue::String(s)) => assert_eq!(s.as_str(), "1-2"),
        other => panic!("expected Const(String), got {other:?}"),
    }
}

#[test]
fn quoted_expr_with_numeric_var_retains_known_contents() {
    crate::install_surfaces();
    let unit = cu(r#"set a 3; set b 4; set r [expr "$a + $b"]"#);
    let facts = unit.top_level.semantic_values().unwrap();
    let known_seven = facts
        .contents_iter()
        .any(|(_, value)| *value == LatticeValue::Const(ConstValue::int(7)));
    if !known_seven {
        eprintln!(
            "quoted expr statement kinds={:?} failure={} admission={}",
            unit.ir_module
                .top_level
                .statements
                .iter()
                .map(std::mem::discriminant)
                .collect::<Vec<_>>(),
            unit.ir_module
                .top_level
                .facts
                .native_compilation_failure
                .is_some(),
            unit.ir_module
                .top_level
                .facts
                .native_compilation_admission
                .is_some()
        );
        let show = |binding: &tcl_compiler::command_binding::SourceInvocationBinding| {
            format!(
                "targets={:?} unknown={} absent={} residual={:?} handler={:?} bindings={} traces={} argv={:?} compiled={:?}",
                binding
                    .targets
                    .iter()
                    .map(|target| (&target.command, target.registry_backed))
                    .collect::<Vec<_>>(),
                binding.unknown,
                binding.may_be_absent,
                binding.compiled_execution_residual,
                binding
                    .native_handler_envelope
                    .as_ref()
                    .map(|target| &target.command),
                binding.variable_context.dynamic_bindings,
                binding.variable_context.dynamic_traces,
                binding.evaluated_argument_values,
                binding
                    .compiled_candidates
                    .iter()
                    .map(|proof| (proof.operation, proof.certainty))
                    .collect::<Vec<_>>()
            )
        };
        for site in unit.ir_module.top_level.command_binding_sites.iter() {
            if let Some(tokens) = &site.source_tokens {
                eprintln!(
                    "quoted expr point {:?} argv={:?} proof={:?}",
                    site.span,
                    tokens.argv_texts,
                    tokens.source_binding().map(show)
                );
                for (offset, binding) in tokens.nested_bindings() {
                    eprintln!("quoted expr nested {offset} {}", show(binding));
                }
            }
        }
        for proof in &unit.top_level.cfg.facts.expression_preparations {
            eprintln!(
                "quoted expr preparation site={} base={} bytes={:?} axes={:?}",
                proof.invocation.offset,
                proof.source.base(),
                proof.witness.source(),
                proof.witness.context()
            );
        }
    }
    assert!(
        known_seven,
        "textual substitution computes native contents 7: {facts:#?}"
    );
    assert!(
        !unit
            .top_level
            .sccp
            .values
            .values()
            .any(|value| { *value == LatticeValue::Const(ConstValue::int(7)) }),
        "unproved preparation/producer effects do not license erasure"
    );
}

#[test]
fn braced_expr_with_string_var_retains_numeric_comparison_obligations() {
    crate::install_surfaces();
    let unit = cu("set a alpha; set b beta; set r [expr {$a == $b}]");
    let facts = unit.top_level.semantic_values().unwrap();
    let analysis = facts
        .expression_iter()
        .find_map(|(_, analysis)| {
            (analysis.evaluation.value == TclValue::Int(0)).then_some(analysis)
        })
        .expect("the actual prepared string comparison computes false");
    assert_ne!(
        analysis.evaluation.coercions,
        [] as [tcl_values::expr::NativeCoercionObligation; 0]
    );
    assert!(
        !unit
            .top_level
            .sccp
            .values
            .values()
            .any(|value| { *value == LatticeValue::Const(ConstValue::int(0)) }),
        "numeric comparison may change shared string representations"
    );
}

#[test]
fn evaluate_def_assign_value_llength_via_lattice_var() {
    crate::install_surfaces();
    let mut ssa = bare_ssa();
    let mut stmt = assign_value_stmt(&mut ssa, "n", "[llength $lst]", 1);
    let lst = ssa.intern_var("lst");
    stmt.uses.insert(lst, 1);
    let mut values = HashMap::new();
    values.insert(
        (lst, 1),
        LatticeValue::Const(ConstValue::String("a b c".into())),
    );
    assert_eq!(
        evaluate_pristine(&stmt, &values, &ssa, FoldPolicy::default()),
        LatticeValue::Const(ConstValue::int(3))
    );
}

/// The value a top-level unit under `dialect`'s registry (no selected release
/// for `None`) settles for the last definition of `n`; `None` when it settles
/// none.
fn settled_n(dialect: Option<&str>, source: &str) -> Option<LatticeValue> {
    let unit = match dialect {
        Some(dialect) => {
            let registry = tcl_registry::model::ingress::static_context_for(dialect).commands();
            tcl_compiler::compilation_unit::CompilationUnit::build_for_dialect(
                source,
                registry.facts(),
                false,
                dialect,
            )
        }
        None => tcl_compiler::compilation_unit::CompilationUnit::build_for(
            source,
            CommandRegistry::build_default().facts(),
            false,
        ),
    };
    let function = &unit.top_level;
    let symbol = function.ssa.var_symbol("n")?;
    function
        .sccp
        .values
        .iter()
        .filter(|((held, _), _)| *held == symbol)
        .max_by_key(|((_, version), _)| *version)
        .map(|(_, value)| value.clone())
}

/// Rewritten (item 264a): the private per-statement evaluator is replaced by
/// the value a real unit settles. U+1D11E written in a UTF-8 source file:
/// tclsh 9.0 and 9.1 count one scalar; 8.6 counts 4 under `encoding system
/// iso8859-1` and 2 under utf-8, so an 8.x fold declines, as does no
/// selected release.
#[test]
fn string_length_fold_counts_in_the_selected_dialects_character_model() {
    crate::install_surfaces();
    let wide = "set n [string length \"\u{1D11E}\"]";
    assert_eq!(
        settled_n(Some("tcl9.0"), wide),
        Some(LatticeValue::Const(ConstValue::int(1)))
    );
    for dialect in [Some("tcl8.6"), None] {
        assert!(
            !matches!(settled_n(dialect, wide), Some(LatticeValue::Const(_))),
            "{dialect:?} leaves a supplementary width ambiguous"
        );
    }
    // A string both models count identically still folds with no selected
    // release; settled through the public SCCP (`evaluate_pristine`).
    let mut ssa = bare_ssa();
    let ascii = assign_value_stmt(&mut ssa, "n", "[string length \"hello\"]", 1);
    assert_eq!(
        evaluate_pristine(
            &ascii,
            &HashMap::new(),
            &ssa,
            FoldPolicy::for_profile(Some(false), None)
        ),
        LatticeValue::Const(ConstValue::int(5))
    );
}

#[test]
fn materialised_condition_values_do_not_license_branch_erasure() {
    crate::install_surfaces();
    let unit = cu("set n 1; if $n {set result YES} else {set result NO}");
    let function = &unit.top_level;
    let known = function.semantic_values().unwrap();
    let n = function.ssa.var_symbol("n").expect("n");
    assert!(
        known
            .contents_iter()
            .any(|((symbol, _), value)| *symbol == n
                && *value == LatticeValue::Const(ConstValue::int(1))),
        "the semantic facts know the condition operand"
    );
    assert_eq!(function.sccp.constant_branches, [] as [ConstantBranch; 0]);
    let analysis = known
        .expression_iter()
        .find_map(|(point, analysis)| {
            matches!(point, ExpressionEvaluationPoint::Branch { .. }).then_some(analysis)
        })
        .expect("the reached condition retains its actual preparation");
    assert_eq!(analysis.required_expression_preparations.len(), 1);
    assert_eq!(
        analysis.required_expression_preparations[0]
            .witness
            .source(),
        "1"
    );
}
