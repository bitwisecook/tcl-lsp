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

#[allow(unused_imports)]
use tcl_codegen::codegen::emit::Emit;
#[allow(unused_imports)]
use tcl_compiler::codegen_helpers::command_text;
#[allow(unused_imports)]
use tcl_compiler::ir::{IfClause, Script, Statement};
#[allow(unused_imports)]
use tcl_lexer::{LexerConfig, SourceImage, Span};

use tcl_codegen::codegen::structured::*;
use tcl_compiler::lowering::{Lowerer, lower_to_ir_with};
use tcl_registry::CommandRegistry;

/// A backend-free [`Emit`] that records each call as a string, so the
/// driver's decisions can be asserted in isolation (independent of any
/// target). This is the contract test for the "common emitter layer".
#[derive(Default)]
struct Recorder(Vec<String>);

impl Emit for Recorder {
    fn refuse_native_compilation_admission(&mut self) {
        self.0.push("native-admission-refused".to_owned());
    }

    fn emit_command_image(&mut self, source: &tcl_lexer::SourceImage) {
        match source.try_text() {
            Ok(text) => self.0.push(format!("cmd({text})")),
            Err(_) => self.0.push(format!("command-bytes({:?})", source.bytes())),
        }
    }
    fn begin_if(&mut self, c: &str) {
        self.0.push(format!("if({c})"));
    }
    fn begin_else(&mut self) {
        self.0.push("else".into());
    }
    fn end_if(&mut self) {
        self.0.push("endif".into());
    }
    fn begin_loop(&mut self) {
        self.0.push("loop{".into());
    }
    fn loop_test(&mut self, c: Option<&str>) {
        self.0.push(format!("test({})", c.unwrap_or("-")));
    }
    fn begin_loop_body(&mut self) {
        self.0.push("body{".into());
    }
    fn end_loop_body(&mut self) {
        self.0.push("}body".into());
    }
    fn end_loop(&mut self) {
        self.0.push("}loop".into());
    }
    fn emit_break(&mut self) {
        self.0.push("break".into());
    }
    fn emit_continue(&mut self) {
        self.0.push("continue".into());
    }
    fn emit_return(&mut self) {
        self.0.push("return".into());
    }
}

fn original_module(
    src: &str,
) -> crate::test_support::RetainedNativeFixture<tcl_compiler::ir::Module> {
    let profile = tcl_dialect::DialectProfile::find("tcl9.0")
        .expect("selected native structured-walk fixture");
    let registry =
        std::sync::Arc::new(CommandRegistry::build_default().project_for_profile(profile));
    let mut prepared = tcl_compiler::analyser::Analyser::new();
    let prepared_input = prepared.prepare_analysis_input(profile.name).unwrap();
    let context = std::sync::Arc::new(
        prepared_input
            .context_registry()
            .with_command_store(registry.clone()),
    );
    let input = tcl_compiler::analyser::ResolvedAnalysisInput::new(
        prepared_input.analyser_profile(),
        prepared_input.unit_profile(),
        context,
        prepared_input.lexer_config(),
    );
    let entry = crate::test_support::captured_native_entry(profile);
    // Native entry and complete conditional metadata retain their own owners.
    let mut lowerer = Lowerer::with_config(&registry, input.lexer_config())
        .with_dialect(Some(profile))
        .with_resolved_analysis_input(input);
    lowerer.set_source_analysis_options(tcl_compiler::command_binding::SourceAnalysisOptions {
        native_entry: Some(entry.as_entry()),
        invocation_dialect: Some(tcl_native_model::InvocationDialect::of_profile(profile)),
        native_compilation: tcl_compiler::environment_ingress::authoring_native_compilation(),
        ..Default::default()
    });
    let module = lower_to_ir_with(lowerer, src);
    entry.retain(module)
}

/// Lower `src` and record the structured-walk event sequence.
fn events(src: &str) -> Vec<String> {
    let module = original_module(src);
    let mut rec = Recorder::default();
    walk(
        &mut rec,
        &module.top_level,
        src,
        &module.source,
        module.lexer_config,
    );
    rec.0
}

/// The `for`-*next* clause has no `next_base`, so `walk_stmt` drives it
/// from the lowerer's `raw_args[2]`. Proven end-to-end through the real
/// lowering so the argument index is checked against the IR, not assumed.
#[test]
fn for_step_clause_is_emitted_whole() {
    crate::install_surfaces();
    let ev = events("for {set i 0} {$i<2} {set x ${i}} {puts a}\n");
    assert!(
        ev.iter().any(|e| e == "cmd(set x ${i})"),
        "the `for` step must be emitted whole: {ev:?}"
    );
    assert!(
        ev.iter().any(|e| e == "test($i<2)"),
        "the `for` condition must be emitted whole: {ev:?}"
    );
}

/// The `while` and `if` clause sites, through the real lowering.
#[test]
fn while_and_if_conditions_are_emitted_whole() {
    crate::install_surfaces();
    let ev = events("while {${x}} {puts hi}\n");
    assert!(
        ev.iter().any(|e| e == "test(${x})"),
        "the `while` condition must be emitted whole: {ev:?}"
    );
    let ev = events("if {$x eq {a}} {puts a}\n");
    assert!(
        ev.iter().any(|e| e == "if($x eq {a})"),
        "the `if` condition must be emitted whole: {ev:?}"
    );
}

/// `walk_stmt`/`emit_if`/`emit_loop`'s
/// recursion over nested `if`/`while`/`for` (and `emit_if`'s own
/// self-recursive `elseif`-chain walk) is capped at
/// `MAX_STRUCTURED_DEPTH` (256). `lower_to_ir` (called by `events`) has
/// its own matching cap and barriers past it first in this end-to-end
/// path, so this proves the *whole* pipeline survives deep nesting
/// rather than isolating this module's cap specifically — same caveat
/// as the optimiser passes' equivalent test
/// (`optimiser::manager::tests::deeply_nested_if_survives_full_optimiser_pipeline`).
/// Spawns its own big-stack thread since `structured::walk` has no
/// production caller yet to inherit a big stack from — matching that
/// test's rationale too.
#[test]
fn deeply_nested_if_survives_structured_walk() {
    crate::install_surfaces();
    const DEPTH: usize = 400;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("if {1} {\n");
    }
    src.push_str("set done 1\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = events(&src);
        })
        .unwrap()
        .join()
        .unwrap();
}

/// A long `elseif` chain is a *different* recursion shape from nested
/// bodies: `emit_if` recurses once per `elseif` link via a self-call,
/// independently of `MAX_LOWER_NEST_DEPTH` (which bounds source
/// *nesting* depth, not chain *length* — `lowering` does not barrier
/// this). Confirms `emit_if`'s own chain-position depth budget catches
/// this shape too, not just nested bodies.
#[test]
fn very_long_elseif_chain_survives_structured_walk() {
    crate::install_surfaces();
    const LINKS: usize = 2000;
    const STACK_SIZE: usize = 64 * 1024 * 1024;
    let mut src = "if {0} {\n    set done 1\n}".to_owned();
    for _ in 0..LINKS {
        src.push_str(" elseif {0} {\n    set done 1\n}");
    }
    src.push_str(" else {\n    set done 1\n}\n");
    std::thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(move || {
            let _ = events(&src);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn linear_emits_commands_in_order() {
    crate::install_surfaces();
    assert_eq!(
        events("set x 5\nputs $x\n"),
        ["cmd(set x 5)", "cmd(puts $x)"]
    );
}

#[test]
fn if_else_two_arms() {
    crate::install_surfaces();
    assert_eq!(
        events("if {1} {puts a} else {puts b}\n"),
        ["if(1)", "cmd(puts a)", "else", "cmd(puts b)", "endif"],
    );
}

#[test]
fn if_without_else_has_no_else_arm() {
    crate::install_surfaces();
    assert_eq!(
        events("if {1} {puts a}\n"),
        ["if(1)", "cmd(puts a)", "endif"]
    );
}

#[test]
fn elseif_desugars_to_nested_if() {
    crate::install_surfaces();
    // `elseif` becomes a nested two-armed `if` in the `else` arm.
    assert_eq!(
        events("if {$a} {puts a} elseif {$b} {puts b} else {puts c}\n"),
        [
            "if($a)",
            "cmd(puts a)",
            "else",
            "if($b)",
            "cmd(puts b)",
            "else",
            "cmd(puts c)",
            "endif",
            "endif",
        ],
    );
}

#[test]
fn while_drives_the_loop_protocol() {
    crate::install_surfaces();
    assert_eq!(
        events("while {$x} {puts hi}\n"),
        [
            "loop{",
            "test($x)",
            "body{",
            "cmd(puts hi)",
            "}body",
            "}loop"
        ],
    );
}

#[test]
fn for_runs_init_then_loop_with_step() {
    crate::install_surfaces();
    // init runs once before the loop; the `next` clause is one eval after
    // the body scope closes (so a `continue` would run it).
    assert_eq!(
        events("for {set i 0} {$i < 3} {incr i} {puts $i}\n"),
        [
            "cmd(set i 0)",
            "loop{",
            "test($i < 3)",
            "body{",
            "cmd(puts $i)",
            "}body",
            "cmd(incr i)",
            "}loop",
        ],
    );
}

#[test]
fn break_outside_a_loop_is_an_ordinary_command() {
    crate::install_surfaces();
    // No enclosing loop ⇒ `break` is eval-fallback'd (the runtime raises).
    assert_eq!(events("break\n"), ["cmd(break)"]);
}

#[test]
fn reported_loop_control_names_cannot_replace_an_original_call() {
    crate::install_surfaces();
    let source = "while {1} {puts original; puts after}";
    for reported in ["break", "continue"] {
        let mut module = original_module(source);
        let Statement::While { body, .. } = &mut module.top_level.statements[0] else {
            panic!("original typed loop");
        };
        let Statement::Call { command, .. } = &mut body.statements[0] else {
            panic!("original leaf call");
        };
        *command = reported.to_owned();
        let mut recorder = Recorder::default();
        walk(
            &mut recorder,
            &module.top_level,
            source,
            &module.source,
            module.lexer_config,
        );
        assert!(recorder.0.contains(&"cmd(puts original)".to_owned()));
        assert!(recorder.0.contains(&"cmd(puts after)".to_owned()));
        assert!(!recorder.0.iter().any(|event| event == reported));
    }
}

#[test]
fn return_diverges_and_suppresses_dead_code() {
    crate::install_surfaces();
    // The `return` command is eval'd (sets the result), then the function
    // returns; the following statement is unreachable and not emitted.
    assert_eq!(
        events("return 1\nputs after\n"),
        ["cmd(return 1)", "return"]
    );
}

#[test]
fn foreach_is_one_opaque_command() {
    crate::install_surfaces();
    assert_eq!(
        events("foreach x {a b c} {puts $x}\n"),
        ["cmd(foreach x {a b c} {puts $x})"],
    );
}

#[test]
fn empty_for_condition_means_no_guard() {
    crate::install_surfaces();
    // `for {} {} {} {body}` — empty condition ⇒ `test(-)` (unconditional).
    let ev = events("for {} {} {} {puts hi}\n");
    assert!(ev.contains(&"test(-)".to_string()), "{ev:?}");
}
