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

//! Dialect threading through lowering and the compilation unit.
//!
//! The document's dialect has to reach three layers before a dialect-only
//! operator behaves like an operator: the lexer config (word tokenisation),
//! the *expression* grammar the lowering parses conditions with, and the fold
//! policy the lattice pipeline runs under. The lowering layer must parse
//! every `if` / `while` / `for` / `expr` condition under that dialect rather
//! than a hardcoded `None`: otherwise an iRules word operator reaches the IR
//! as an opaque `ExprNode::Raw` that no fold can evaluate, and the
//! constant-condition diagnostic (I230) can't fire even with an explicit
//! `--dialect`.
//!
//! The cases below pin the four corners for I230 on a word-operator condition:
//! it fires under `f5-irules` when the subject is constant (TP), stays silent
//! in plain Tcl where `contains` is not an operator at all (TN), stays silent
//! under `f5-irules` when the subject is *not* constant (FP guard), and the
//! pre-existing plain-Tcl constant condition still fires (FN guard).

use tcl_binding::command_binding::ir::Statement;
use tcl_expr::ast::{BinOp, ExprNode};
use tcl_lowering::lowering::{lower_to_ir_with_config, lower_to_ir_with_dialect};
use tcl_registry::model::ingress::static_context_for;
use tcl_unit::api::CompilationUnit;

const IRULES: &str = "f5-irules";
const TCL: &str = "tcl8.6";

/// A constant subject tested with an iRules word operator.
const CONSTANT_WORD_OP: &str = "when HTTP_REQUEST {\n    set x \"abcdef\"\n    if {$x contains \"cd\"} { HTTP::respond 200 }\n}\n";

/// The same shape with a non-constant right-hand side — nothing to fold.
const DYNAMIC_WORD_OP: &str = "when HTTP_REQUEST {\n    set y [HTTP::uri]\n    set x [HTTP::host]\n    if {$x contains $y} { HTTP::respond 200 }\n}\n";

/// Every analyser diagnostic code for `src` under `dialect`.
fn codes(src: &str, dialect: &str) -> Vec<String> {
    tcl_irules::analyser()
        .analyse(src, dialect)
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect()
}

fn fires(src: &str, dialect: &str, code: &str) -> bool {
    codes(src, dialect).iter().any(|c| c == code)
}

/// The condition of the first `if` clause in the first `when` handler.
fn first_if_condition(module: &tcl_binding::command_binding::ir::Module) -> ExprNode {
    for proc in module.procedures.values() {
        for stmt in &proc.body.statements {
            if let Statement::If { clauses, .. } = stmt
                && let Some(first) = clauses.first()
            {
                return first.condition.clone();
            }
        }
    }
    panic!("no `if` statement lowered from the source");
}

// Lowering

/// Lowering under `f5-irules` parses the word operator as the operator it is;
/// the dialect-blind lowering degrades it to `ExprNode::Raw`, which is exactly
/// what stopped the fold.
#[test]
fn lowering_parses_a_word_operator_condition_under_the_irules_dialect() {
    crate::install_surfaces();
    let registry = static_context_for(IRULES).commands();
    let config = tcl_lexer::LexerConfig::for_dialect(IRULES);

    let with_dialect = lower_to_ir_with_dialect(
        CONSTANT_WORD_OP,
        registry.facts(),
        config,
        Some(tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile()),
    );
    assert!(
        matches!(
            first_if_condition(&with_dialect),
            ExprNode::Binary {
                op: BinOp::Contains,
                ..
            }
        ),
        "an iRules `contains` condition must lower to a Contains comparison"
    );

    let dialect_blind = lower_to_ir_with_config(CONSTANT_WORD_OP, registry.facts(), config);
    assert!(
        matches!(first_if_condition(&dialect_blind), ExprNode::Raw { .. }),
        "without the dialect the same condition is only an opaque Raw node"
    );
}

/// Plain Tcl must keep treating `contains` as a function-call word, not an
/// operator — the condition stays `Raw` there, which is what leaves W003 to
/// report the unavailable operator.
#[test]
fn lowering_leaves_a_word_operator_raw_in_plain_tcl() {
    crate::install_surfaces();
    let registry = static_context_for(TCL).commands();
    let module = lower_to_ir_with_dialect(
        "set x \"abcdef\"\nif {$x contains \"cd\"} { puts hit }\n",
        registry.facts(),
        tcl_lexer::LexerConfig::for_dialect(TCL),
        Some(tcl_registry::model::ingress::resolve_environment(TCL).analyser_profile()),
    );
    let condition = module
        .top_level
        .statements
        .iter()
        .find_map(|stmt| match stmt {
            Statement::If { clauses, .. } => clauses.first().map(|c| c.condition.clone()),
            _ => None,
        })
        .expect("an `if` statement");
    assert!(
        matches!(condition, ExprNode::Raw { .. }),
        "plain Tcl has no `contains` operator, so the condition must stay Raw"
    );
}

// The compilation unit

/// `build_for_dialect` folds the constant word-operator branch; the
/// dialect-blind `build_for` on the same source does not.
#[test]
fn build_for_dialect_folds_a_word_operator_branch() {
    crate::install_surfaces();
    let registry = static_context_for(IRULES).commands();
    let with_dialect =
        CompilationUnit::build_for_dialect(CONSTANT_WORD_OP, registry.facts(), false, IRULES);
    let folded: usize = with_dialect
        .functions()
        .map(|fu| fu.sccp.constant_branches.len())
        .sum();
    assert!(
        folded > 0,
        "the constant `contains` branch must fold under an iRules build"
    );

    let blind = CompilationUnit::build_for(CONSTANT_WORD_OP, registry.facts(), false);
    let blind_folded: usize = blind
        .functions()
        .map(|fu| fu.sccp.constant_branches.len())
        .sum();
    assert_eq!(
        blind_folded, 0,
        "a dialect-blind build has no word operator to fold"
    );
}

/// The resolved-profile entry point must carry the same iRules fold policy as
/// the string compatibility entry point.  This is the path used by CLI/LSP
/// callers after dialect detection and guards against a profile being reduced
/// to the plain fallback between registry construction and SCCP.
#[test]
fn build_for_profile_folds_a_word_operator_branch() {
    crate::install_surfaces();
    let registry = static_context_for(IRULES).commands();
    let profile = tcl_registry::model::ingress::resolve_environment(IRULES).analyser_profile();
    let unit =
        CompilationUnit::build_for_profile(CONSTANT_WORD_OP, registry.facts(), false, profile);
    assert!(
        unit.functions()
            .any(|function| !function.sccp.constant_branches.is_empty()),
        "a resolved f5-irules profile must retain the word-operator fold policy"
    );
}

/// `tk` is an additive command-surface bit rather than a catalogue profile.
/// The compatibility entry point must retain it in the unit instead of
/// canonicalising the input to the plain fallback profile's `tcl` name.
#[test]
fn build_for_dialect_retains_the_tk_set_only_bit() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let registry = static_context_for("tk").commands();
    let unit = CompilationUnit::build_for_dialect("button .b\n", registry.facts(), false, "tk");

    assert_eq!(unit.ir_module.dialect.as_deref(), Some("tk"));
    assert!(unit.top_level.semantic_facts.context().is_none());
    assert!(std::ptr::eq(
        unit.top_level.semantic_facts.metadata_context().unwrap(),
        unit.top_level
            .source_metadata_input()
            .unwrap()
            .availability_context(),
    ));
    assert_eq!(
        unit.top_level.semantic_facts.metadata_context(),
        Some(static_context_for("tk").context())
    );
}

/// The resolved-profile mirror of the case above, and the one that actually
/// runs for `tcl minify --dialect tk` and for LSP optimise on a `tk` document.
///
/// `tk` is the one catalogue name where `by_name(profile.name)` is not the
/// identity: it has no catalogue entry of its own, so the round trip sinks it
/// to the plain fallback and the unit loses both the `tk` spelling and the TK
/// semantic bit. `build_for_profile` must carry the caller's already-resolved
/// profile through untouched.
#[test]
fn build_for_profile_retains_the_tk_set_only_bit() {
    crate::install_surfaces();
    // naming.compiler.original-analysis-metadata-context
    // docs/design/analysis/name-resolution-proofs/original-analysis-metadata-context.md
    let registry = static_context_for("tk").commands();
    let profile = tcl_registry::model::ingress::resolve_known_environment("tk")
        .expect("`tk` is a recognised additive dialect ingress")
        .unit_profile();
    let unit = CompilationUnit::build_for_profile("button .b\n", registry.facts(), false, profile);

    assert_eq!(
        unit.ir_module.dialect.as_deref(),
        Some("tk"),
        "the resolved-profile entry point must not canonicalise `tk` away"
    );
    assert_eq!(
        unit.top_level.semantic_facts.metadata_context(),
        Some(static_context_for("tk").context()),
        "the `tk` environment must survive the resolved-profile entry point"
    );
    assert!(unit.top_level.semantic_facts.context().is_none());
    assert!(std::ptr::eq(
        unit.top_level.semantic_facts.metadata_context().unwrap(),
        unit.top_level
            .source_metadata_input()
            .unwrap()
            .availability_context(),
    ));
}

// I230 — TP / TN / FP / FN

/// TP: a constant iRules word-operator condition draws I230 under `f5-irules`.
#[test]
fn i230_fires_on_a_constant_word_operator_condition_under_irules() {
    crate::install_surfaces();
    assert!(
        fires(CONSTANT_WORD_OP, IRULES, "I230"),
        "codes: {:?}",
        codes(CONSTANT_WORD_OP, IRULES)
    );
}

/// TN: the same shape in plain Tcl draws no I230 — `contains` is not an
/// operator there, so there is no constant condition. W003 reports the
/// unavailable operator instead.
#[test]
fn i230_stays_silent_on_a_word_operator_condition_in_plain_tcl() {
    crate::install_surfaces();
    let src = "set x \"abcdef\"\nif {$x contains \"cd\"} { puts hit }\n";
    let found = codes(src, TCL);
    assert!(
        !found.iter().any(|c| c == "I230"),
        "plain Tcl must not fold a word operator: {found:?}"
    );
    assert!(
        found.iter().any(|c| c == "W003"),
        "plain Tcl reports the unavailable operator instead: {found:?}"
    );
}

/// FP guard: a word-operator condition on values the lattice cannot resolve
/// must not draw I230 under `f5-irules` either — the fold has to be proven,
/// not assumed from the operator.
#[test]
fn i230_stays_silent_on_a_non_constant_word_operator_condition() {
    crate::install_surfaces();
    let found = codes(DYNAMIC_WORD_OP, IRULES);
    assert!(
        !found.iter().any(|c| c == "I230"),
        "neither operand is constant, so nothing folds: {found:?}"
    );
}

/// FN guard: the pre-existing plain-Tcl constant condition still fires, so the
/// dialect threading did not narrow I230's ordinary reach.
#[test]
fn i230_still_fires_on_a_plain_tcl_constant_condition() {
    crate::install_surfaces();
    let src = "set x 1\nif {$x == 1} { puts hit }\n";
    assert!(fires(src, TCL, "I230"), "codes: {:?}", codes(src, TCL));
}

// A `when` handler's own `set` reaches the advisory value lattice (#2528).
// `f5-irules` runs the F5 Tcl 8.4 core: the rule loader installs its
// expression parser explicitly, as the iRule harness does on its VM, and the
// handler body stays advice: its literal store and prepared condition are
// retained from the advisory walk, never an entered execution.

/// TP: a handler's literal `set` makes its numeric condition constant, in
/// either direction, under `f5-irules` (Tcl 8.4 core).
#[test]
fn i230_fires_on_a_constant_numeric_condition_in_an_irules_handler() {
    crate::install_surfaces();
    for (condition, verdict) in [("$x == 1", "always true"), ("$x == 2", "always false")] {
        let src = format!(
            "when HTTP_REQUEST {{\n    set x 1\n    if {{{condition}}} {{ HTTP::respond 200 content one }} else {{ HTTP::respond 200 content two }}\n}}\n"
        );
        let diagnostics = tcl_irules::analyser().analyse(&src, IRULES).diagnostics;
        assert!(
            diagnostics
                .iter()
                .any(|d| d.code.to_string() == "I230" && d.message.contains(verdict)),
            "{condition}: {:?}",
            codes(&src, IRULES)
        );
    }
}

/// Whether `src` draws W220 on its assignment to `local` under `f5-irules`.
fn dead_local_store(src: &str) -> bool {
    tcl_irules::analyser()
        .analyse(src, IRULES)
        .diagnostics
        .iter()
        .any(|d| d.code.to_string() == "W220" && d.message.contains("'local'"))
}

/// TP: a handler store overwritten before any read is a dead store under
/// `f5-irules` (Tcl 8.4 core).
#[test]
fn w220_fires_on_a_dead_store_in_an_irules_handler() {
    crate::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set local 1\n    set local 2\n    set reply $local\n}\n";
    assert!(dead_local_store(src), "codes: {:?}", codes(src, IRULES));
}

/// A handler that reads a variable ahead of its own store reads what the
/// request before left, so its last store is used.
#[test]
fn a_handlers_store_is_used_where_its_next_run_reads_it_first() {
    crate::install_surfaces();
    let carried = "when HTTP_REQUEST {\n    if {[info exists last]} { log local0. $last }\n    \
                   set last [HTTP::uri]\n}\n";
    let found = codes(carried, IRULES);
    assert!(
        !found.iter().any(|code| code == "W211" || code == "W220"),
        "codes: {found:?}"
    );
}

/// TN: the same handler reading the first value before overwriting it has no
/// dead store under `f5-irules` (Tcl 8.4 core).
#[test]
fn w220_stays_silent_on_a_read_store_in_an_irules_handler() {
    crate::install_surfaces();
    let src = "when HTTP_REQUEST {\n    set local 1\n    set reply $local\n    set local 2\n    set reply \"$reply $local\"\n}\n";
    assert!(!dead_local_store(src), "codes: {:?}", codes(src, IRULES));
}

// N5 — the F5 `if` else/elseif single-newline lookahead
// (`docs/design/f5/bigip-irule-parser-measurements.md` §2 N5, measured on TMM
// in a cli script reproducing the parser).

/// Under the F5 grammar, `else {…}` on the immediately following line is
/// the `if`'s own else branch: the lowered IR carries it as `else_body`, so
/// the CFG is correct and no `else` command exists.
#[test]
fn n5_else_line_lowers_into_the_if_under_the_f5_grammar() {
    crate::install_surfaces();
    let registry = static_context_for(IRULES).commands();
    let module = lower_to_ir_with_config(
        "if {0} {set a 1}\nelse {set a 2}\n",
        registry.facts(),
        tcl_lexer::LexerConfig::for_dialect(IRULES),
    );
    let statements = &module.top_level.statements;
    assert_eq!(statements.len(), 1, "one merged if, got {statements:?}");
    let Statement::If {
        clauses, else_body, ..
    } = &statements[0]
    else {
        panic!("expected an If statement, got {statements:?}");
    };
    assert_eq!(clauses.len(), 1);
    assert!(
        else_body.is_some(),
        "the else line must lower as the if's else branch (N5)"
    );
}

/// N5's other half: across a **blank** line the lookahead fails on TMM
/// (`undefined procedure: else`), so lowering stays exactly as stock — an
/// `if` with no else branch, followed by a standalone `else` command.
#[test]
fn n5_else_across_a_blank_line_stays_standalone_under_the_f5_grammar() {
    crate::install_surfaces();
    let registry = static_context_for(IRULES).commands();
    let module = lower_to_ir_with_config(
        "if {0} {set a 1}\n\nelse {set a 2}\n",
        registry.facts(),
        tcl_lexer::LexerConfig::for_dialect(IRULES),
    );
    let statements = &module.top_level.statements;
    let Some(Statement::If { else_body, .. }) = statements.first() else {
        panic!("expected an If statement first, got {statements:?}");
    };
    assert!(else_body.is_none(), "a blank line breaks the lookahead");
    assert!(
        statements.len() > 1,
        "the else line stays its own (invalid) command: {statements:?}"
    );
}

/// The analyser mirror: no unknown-command / orphaned-keyword diagnostic for
/// the single-newline case under `f5-irules`; the blank-line case keeps the
/// stock diagnosis.
#[test]
fn n5_analyser_accepts_single_newline_else_and_rejects_blank_line_else() {
    crate::install_surfaces();
    let single = "when RULE_INIT { if {0} {set static::a 1}\nelse {set static::a 2} }";
    let found = codes(single, IRULES);
    assert!(
        !found.iter().any(|c| c == "W123" || c == "W125"),
        "N5: a single-newline else belongs to the if: {found:?}"
    );
    let blank = "when RULE_INIT { if {0} {set static::a 1}\n\nelse {set static::a 2} }";
    let found = codes(blank, IRULES);
    assert!(
        found.iter().any(|c| c == "W123"),
        "blank line: `undefined procedure: else` stays diagnosed: {found:?}"
    );
    assert!(
        found.iter().any(|c| c == "W125"),
        "blank line: the orphaned-keyword warning stays: {found:?}"
    );
    // Plain Tcl keeps the stock diagnosis for the single-newline spelling.
    let found = codes("if {0} {set a 1}\nelse {set a 2}", TCL);
    assert!(
        found.iter().any(|c| c == "W125"),
        "plain Tcl: else after a newline stays orphaned: {found:?}"
    );
}
