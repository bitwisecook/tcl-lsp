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

//! Moved from `rust/tcl-compiler/src/lowering/tests/const_map.rs` (item 264a, package P08).

//! Literal bodies held in locals: propagation into `eval` and `uplevel`, retention and invalidation.

use super::*;
use tcl_compiler::command_binding::ir_facts::ModuleBinding;

#[test]
fn const_prop_uplevel_resolves_set_var_body() {
    crate::install_surfaces();
    // ``set body {set x 1}; uplevel 1 $body`` inside a
    // proc — the const-map records ``body`` and the uplevel
    // folds in the literal as an UpFrame.
    let m = lower_to_ir(
        "proc f {} { set body {set x 1}\n uplevel 1 $body }",
        reg().facts(),
    );
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    // proc body: [AssignConst(body), UpFrame { body: [...] }]
    let last = proc.body.statements.last().expect("body has statements");
    match last {
        Statement::UpFrame { body, .. } => {
            assert!(!body.statements.is_empty(), "expected lowered body");
        }
        other => panic!("expected UpFrame, got {other:?}"),
    }
}

#[test]
fn const_prop_eval_resolves_set_var_body() {
    crate::install_surfaces();
    // ``eval $body`` with const-mapped body folds to a
    // Statement::Block.
    let m = lower_to_ir(
        "proc f {} { set body {set x 1}\n eval $body }",
        reg().facts(),
    );
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    let last = proc.body.statements.last().expect("body has statements");
    match last {
        Statement::Block { body, .. } => {
            assert!(!body.statements.is_empty(), "expected lowered block");
        }
        other => panic!("expected Block, got {other:?}"),
    }
}

#[test]
fn const_prop_eval_brace_body_emits_block() {
    crate::install_surfaces();
    // ``eval {body}`` in a proc context lowers to Block.
    let m = lower_to_ir("proc f {} { eval {set x 1} }", reg().facts());
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    assert!(matches!(proc.body.statements[0], Statement::Block { .. }));
}

#[test]
fn const_prop_disabled_at_top_level() {
    crate::install_surfaces();
    // The const-map is gated on ``proc_depth > 0``. At
    // top-level, ``set body {set x 1}; uplevel 1 $body``
    // does NOT relax — the uplevel falls back to default
    // dispatch (Call / Barrier).
    let m = lower_to_ir("set body {set x 1}\nuplevel 1 $body", reg().facts());
    // statements[0] = AssignConst(body), [1] = uplevel call
    assert!(matches!(
        m.top_level.statements[1],
        Statement::Call { .. } | Statement::Barrier { .. }
    ));
}

#[test]
fn const_prop_invalidated_on_reassignment() {
    crate::install_surfaces();
    // ``set body {a}; set body $other; uplevel 1 $body`` — the
    // second ``set`` invalidates the binding (RHS is a $var,
    // not a brace literal), so the uplevel can't fold.
    let m = lower_to_ir(
        "proc f {} { set body {a}\n set body $other\n uplevel 1 $body }",
        reg().facts(),
    );
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    let last = proc.body.statements.last().expect("body");
    assert!(
        !matches!(last, Statement::UpFrame { .. }),
        "expected fallback after re-assignment, got {last:?}",
    );
}

#[test]
fn const_prop_eval_list_literal() {
    crate::install_surfaces();
    // ``eval [list set x 42]`` recognised as static body.
    let m = lower_to_ir("proc f {} { eval [list set x 42] }", reg().facts());
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    assert!(matches!(proc.body.statements[0], Statement::Block { .. }));
}

#[test]
fn const_prop_eval_list_with_dynamic_arg_rejected() {
    crate::install_surfaces();
    // ``eval [list set x $v]`` — dynamic ``\$v`` rejects the
    // list-literal shape. Falls back to runtime barrier.
    let m = lower_to_ir("proc f {} { eval [list set x $v] }", reg().facts());
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    assert!(!matches!(proc.body.statements[0], Statement::Block { .. }));
}

#[test]
fn const_prop_eval_non_list_command_rejected() {
    crate::install_surfaces();
    // ``eval [foo arg]`` — inner command isn't ``list``;
    // can't synthesise a body. Falls back to runtime barrier.
    let m = lower_to_ir("proc f {} { eval [foo arg] }", reg().facts());
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    assert!(!matches!(proc.body.statements[0], Statement::Block { .. }));
}

#[test]
fn const_prop_does_not_leak_into_nested_proc() {
    crate::install_surfaces();
    // A ``set body {literal}`` in the outer proc must
    // NOT appear to a nested ``proc inner``'s
    // barrier-relaxation gate as a tracked literal.
    let m = lower_to_ir(
        "proc outer {} {\n  set body {set x 1}\n  proc inner {} { uplevel 1 $body }\n}",
        reg().facts(),
    );
    let inner = fixture_id_if_present(&m.procedures, "::inner")
        .and_then(|id| m.procedures.get(&id))
        .expect("inner registered");
    // The inner uplevel must remain a Call/Barrier — NOT an
    // UpFrame. If the const-map leaked, the inner body would
    // be folded as UpFrame { body: [set x 1], .. }.
    let last = inner.body.statements.last().expect("body");
    assert!(
        !matches!(last, Statement::UpFrame { .. }),
        "outer scope's const-map must not leak into nested proc, got {last:?}",
    );
}

#[test]
fn const_prop_inherited_into_catch_body() {
    crate::install_surfaces();
    // Child scope (catch body) inherits parent's const-map.
    let m = lower_to_ir(
        "proc f {} { set body {set x 1}\n catch { uplevel 1 $body } }",
        reg().facts(),
    );
    let proc = fixture_id_if_present(&m.procedures, "::f")
        .and_then(|id| m.procedures.get(&id))
        .expect("proc registered");
    // Look for a Catch wrapping an UpFrame.
    let catch_stmt = proc
        .body
        .statements
        .iter()
        .find(|s| matches!(s, Statement::Catch { .. }))
        .expect("expected Catch");
    if let Statement::Catch { body, .. } = catch_stmt {
        assert!(
            body.statements
                .iter()
                .any(|s| matches!(s, Statement::UpFrame { .. })),
            "expected UpFrame inside catch body, got {body:?}",
        );
    }
}

#[test]
fn local_body_literal_quiet_logical_source_retains_factory_names_and_bodies() {
    crate::install_surfaces();
    let context =
        tcl_registry::model::ingress::resolve_environment("tcl8.6").default_context_registry();
    let profile = tcl_dialect::DialectProfile::plain_tcl();
    let input = tcl_model::input::ResolvedAnalysisInput::new(
        profile,
        profile,
        std::sync::Arc::clone(&context),
        tcl_lexer::LexerConfig::for_file_grammar(profile.grammar),
    );
    let source = "proc factory {} {set name {LiteralChild}; set body {return original}; proc $name {} $body}";
    let mut lowerer = Lowerer::with_config(context.commands().facts(), input.lexer_config())
        .with_resolved_analysis_input(input);
    lowerer.lower(source);
    let module = lowerer.finish_module(source);
    let child = fixture_id_if_present(&module.procedures, "::LiteralChild")
        .and_then(|id| module.procedures.get(&id))
        .expect("genuine quiet Logical source retains the original child");
    assert_eq!(child.body_source.as_deref(), Some("return original"));
    assert!(module.source_entry().native_entry.is_none());
}
