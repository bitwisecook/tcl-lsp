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

//! Moved from `tcl-compiler/src/var_escape/walker.rs` (item 264a): these tests read the
//! command registry, so they run here with the shipped surfaces installed.

use tcl_compiler::command_binding::ir::Statement;
use tcl_compiler::interprocedural::test_body_identity::fixture_id;
use tcl_compiler::lowering::lower_to_ir;
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
// p10-parent-use
use tcl_compiler::var_escape::types::ProcEscapeSummary; // p10-parent-use
use tcl_compiler::var_escape::walker::*;
use tcl_registry::CommandRegistry;

fn reg() -> CommandRegistry {
    CommandRegistry::build_default()
}

fn analyse(src: &str) -> ProcEscapeSummary {
    let m = lower_to_ir(src, reg().facts());
    let registry = m
        .registry_snapshot
        .as_ref()
        .expect("actual lowered command store")
        .registry();
    analyse_script_with_registry(&m.top_level, std::iter::empty::<String>(), registry.facts())
}

#[test]
fn deeply_nested_if_survives_escape_walk() {
    const DEPTH: usize = 1000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    crate::install_surfaces();
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("set x 1\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = analyse(&src);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn pure_set_does_not_escape() {
    crate::install_surfaces();
    let s = analyse("set x 1");
    assert!(!s.dynamic_barrier());
    assert!(!s.is_frame("x"));
}

#[test]
fn upvar_escapes_local_alias() {
    crate::install_surfaces();
    let s = analyse("upvar 1 caller_x x");
    assert!(s.is_frame("x"));
    assert!(s.upvar_source_names.contains("caller_x"));
}

#[test]
fn global_escapes_named_var_in_an_actual_procedure_frame() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let module = lower_to_ir("proc p {} {global g}", registry.facts());
    let summary = analyse_script_with_registry(
        &module
            .procedures
            .get(&fixture_id(&module.procedures, "::p"))
            .expect("authored fixture body")
            .body,
        std::iter::empty::<String>(),
        registry.facts(),
    );
    assert!(summary.is_frame("g"));
    assert!(
        !analyse("global g").is_frame("g"),
        "global frame declaration is a no-op"
    );
}

#[test]
fn variable_escapes_named_vars() {
    crate::install_surfaces();
    let s = analyse("variable a 1 b 2");
    assert!(s.is_frame("a"));
    assert!(s.is_frame("b"));
}

#[test]
fn info_level_marks_pessimistic() {
    crate::install_surfaces();
    let s = analyse("info level");
    assert!(s.dynamic_barrier());
}

#[test]
fn info_exists_literal_escapes_target() {
    crate::install_surfaces();
    let s = analyse("info exists myvar");
    assert!(s.is_frame("myvar"));
}

#[test]
fn upvar_with_dynamic_level_marks_pessimistic() {
    crate::install_surfaces();
    let s = analyse("upvar $lvl src dst");
    assert!(s.dynamic_barrier());
}

#[test]
fn frameless_runtime_call_does_not_set_call_fallback() {
    crate::install_surfaces();
    let s = analyse("string length foo");
    assert!(!s.has_call_fallback());
}

#[test]
fn unknown_command_sets_call_fallback() {
    crate::install_surfaces();
    let s = analyse("some_user_proc arg");
    assert!(s.has_call_fallback());
}

#[test]
fn dynamic_command_sets_record_fallback() {
    crate::install_surfaces();
    let s = analyse("$cmd arg");
    assert!(s.has_fallback());
}

#[test]
fn descends_into_if_body() {
    crate::install_surfaces();
    let s = analyse("if {1} { upvar 1 caller_x x }");
    assert!(s.is_frame("x"));
}

/// A name mentioned only inside a *brace-quoted* word of an `eval` body
/// must still escape.
///
/// `if`'s condition is brace-quoted, so Tcl's own word-splitting
/// suppresses substitution at this level — but the expression is
/// re-parsed and `$x` substituted when the inner `if` runs, so `x` is
/// genuinely reachable from another frame. Believing it frame-local is
/// unsound in the direction that matters: the optimiser may keep such a
/// variable in a register.
///
/// Today this holds because `is_dynamic_token` sends *any* body
/// containing `$` or `[` down the pessimistic barrier path before the
/// pre-scan runs — which is why the assertion below is on the barrier as
/// well as the name. The pre-scan's own mode (`scan_word`, the
/// over-approximating one) is the second line of defence should that
/// guard ever be narrowed; the mode contract itself is pinned by
/// `var_refs`' `scan_word_finds_a_var_inside_braces_within_a_value_body`.
#[test]
fn eval_body_escapes_a_name_inside_a_brace_quoted_word() {
    crate::install_surfaces();
    let s = analyse("eval {if {$x > 1} { set y 2 }}");
    assert!(
        s.is_frame("x"),
        "a brace-quoted expression inside an eval body still escapes its names",
    );
    assert!(
        s.dynamic_barrier(),
        "and the substitution-bearing body is what makes it pessimistic today",
    );
}

#[test]
fn uplevel_zero_walks_body_like_eval() {
    crate::install_surfaces();
    // `uplevel 0` runs the body in the *current* frame, so
    // it must escape the same names `eval` does — not be treated as
    // global-safe like `#0`. The body's `set x` reaches our proc's local.
    let eval = analyse("eval {set x 2}");
    let up0 = analyse("uplevel 0 {set x 2}");
    assert_eq!(
        up0.is_frame("x"),
        eval.is_frame("x"),
        "uplevel 0 must escape the same names as eval",
    );
    assert!(
        up0.is_frame("x"),
        "uplevel 0 body must escape the current-frame local `x`",
    );
}

#[test]
fn uplevel_global_does_not_escape_current_frame_local() {
    crate::install_surfaces();
    // TN for: `uplevel #0` runs at *global* scope — our
    // local `x` is not visible there, so a literal body's `set x` must NOT
    // mark our local frame-escaping.
    let up_global = analyse("uplevel #0 {set x 2}");
    assert!(
        !up_global.is_frame("x"),
        "uplevel #0 runs globally and must not escape our local `x`",
    );
}

// `barriers` and `tag_reasons`
// are populated by the handlers, not synthesised on demand.

#[test]
fn population_info_level_records_info_barrier() {
    use tcl_compiler::var_escape::types::BarrierKind;
    crate::install_surfaces();
    let s = analyse("info level");
    assert!(s.dynamic_barrier());
    assert_eq!(s.barriers.len(), 1, "barriers={:?}", s.barriers);
    assert_eq!(s.barriers[0].kind, BarrierKind::Info);
    assert!(s.barriers[0].detail.contains("info level"));
}

#[test]
fn population_info_exists_records_per_name_reason() {
    use tcl_compiler::var_escape::types::EscapeReasonKind;
    crate::install_surfaces();
    let s = analyse("info exists myvar");
    assert!(s.is_frame("myvar"));
    let reasons = s.tag_reasons.get("myvar").expect("myvar reasons");
    assert_eq!(reasons.len(), 1);
    assert_eq!(reasons[0].kind, EscapeReasonKind::InfoExists);
    assert!(reasons[0].detail.contains("info exists myvar"));
}

#[test]
fn population_upvar_records_upvar_source_reason() {
    use tcl_compiler::var_escape::types::EscapeReasonKind;
    crate::install_surfaces();
    let s = analyse("upvar 1 caller_x x");
    assert!(s.is_frame("x"));
    let reasons = s.tag_reasons.get("x").expect("x reasons");
    assert!(
        reasons
            .iter()
            .any(|r| r.kind == EscapeReasonKind::UpvarSource),
        "expected UpvarSource reason, got {reasons:?}",
    );
}

#[test]
fn population_dynamic_upvar_records_upvar_barrier() {
    use tcl_compiler::var_escape::types::BarrierKind;
    crate::install_surfaces();
    let s = analyse("upvar $level caller_x x");
    assert!(s.dynamic_barrier());
    assert!(
        s.barriers.iter().any(|b| b.kind == BarrierKind::Upvar),
        "expected Upvar barrier, got {:?}",
        s.barriers,
    );
}

#[test]
fn population_eval_dynamic_records_eval_barrier() {
    use tcl_compiler::var_escape::types::BarrierKind;
    crate::install_surfaces();
    let s = analyse("eval $body");
    assert!(s.dynamic_barrier());
    assert!(
        s.barriers.iter().any(|b| b.kind == BarrierKind::Eval),
        "expected Eval barrier, got {:?}",
        s.barriers,
    );
}

/// Rewritten (item 264a): the original drove the private
/// `walk_assign_or_incr` on a statement relabelled by hand; this relabels the
/// lowered statement in the procedure body and runs the public
/// `analyse_script_with_registry` over the whole body. A name the retained
/// source does not carry is refused: the body spills, and the earlier
/// literal assignment is not adopted as a guess.
#[test]
fn original_scalar_owner_refusal_cannot_use_standalone_alias_hints() {
    crate::install_surfaces();
    let registry = tcl_registry::model::ingress::static_context_for("tcl8.6").commands();
    let profile = registry.profile().unwrap();
    let mut module = tcl_compiler::lowering::lower_to_ir_for_bytecode_with_dialect(
        "proc p {} {set selector guessed_target; set protected 1; set original 1}",
        registry.facts(),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
        Some(profile),
    );
    let body = &mut module.procedures.values_mut().next().unwrap().body;
    let Statement::AssignConst { name, .. } = &mut body.statements[2] else {
        panic!("actual original scalar producer");
    };
    *name = "$selector".to_owned();
    let summary =
        analyse_script_with_registry(body, std::iter::empty::<String>(), registry.facts());
    assert!(summary.dynamic_barrier());
    assert!(summary.tags.contains_key("protected"), "{:?}", summary.tags);
    assert!(
        !summary.tags.contains_key("guessed_target"),
        "{:?}",
        summary.tags
    );
}

/// Rewritten (item 264a): a literal empty or `$`-led scalar name is an
/// exact statement name, so `set`/`incr` of it spill nothing. The private
/// `original_assignment_name_operand` check is dropped.
#[test]
fn scalar_transfers_reborrow_actual_statement_name_words() {
    crate::install_surfaces();
    for body in ["set {} 1; incr {}", "set {$literal} 1; incr {$literal}"] {
        let summary = crate::unit_p10::support::procedure_escape(
            &format!("proc p {{untouched}} {{{body}}}"),
            "tcl8.6",
            "::p",
        );
        assert!(!summary.dynamic_barrier(), "{body}");
        assert!(
            !summary.tags.contains_key("untouched"),
            "{body}: {:?}",
            summary.tags
        );
    }
}
