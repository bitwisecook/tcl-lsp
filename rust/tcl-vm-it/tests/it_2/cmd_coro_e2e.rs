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

//! End-to-end coroutine tests for the bytecode VM.
//!
//! Every expectation is the output of the same script under a locally-built
//! **tclsh 9.0.4** (the truth oracle). Coroutines are implemented by capturing
//! the explicit activation stack (no OS threads); a `yield` crosses the compiled
//! stack (proc bodies, inline loops, nested proc calls) **and command
//! substitution** — the `set arg [yield $result]` resume-value idiom and
//! `cmd [yield]` argument position both stay on the explicit stack (a whole-word
//! `[…]` compiles to an inline `INVOKE`, not a runtime `subst_word` re-entry).
//!
//! `yield` also crosses `eval`, `uplevel` (at any level: `uplevel_coro_e2e.rs`),
//! `catch`, a straight-line `lmap`,
//! `subst`, `try` (body/handler/`finally`, each its own explicit-stack
//! phase), a value-consuming `lmap`/`foreach` runtime fallback (the
//! `each_loop` activation), and a bare `apply` call (bound to a temporary
//! proc run via `pending_eval`, mirroring how `coroutine … apply {lambda}`
//! already runs the lambda on the coroutine's own stack), and `package
//! require`'s discovery scripts (`package_coro_e2e.rs`). Each of these runs
//! its body on the explicit stack (a transparent script / catch / try-phase /
//! each-loop activation, the inline collecting loop, or the scanner-driven
//! subst frame) rather than through a nested `Vm::eval_source` drive on the
//! native Rust stack. A `yield` reached across a genuine host re-entry
//! (`lsort -command`'s comparator, an `invoke_command` re-entry from outside
//! the trampoline) still errors `cannot yield: C stack busy` — C Tcl refuses
//! that one too, so `lsort -command` is parity, not a gap.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use tcl_codegen::compile_service::BytecodeCompileService;
// `lower_to_ir_for_bytecode`, not the analysis-oriented `lower_to_ir` (which
// e.g. emits `beginCatch`-shaped IR for `try` instead of the runtime-call
// shape `tcl-vm-cli` actually compiles). The analysis-oriented lowering does
// not matter for eval/lmap/subst/catch's IR shape, but gives a *different,
// wrong* compiled shape for `try`'s handler/`finally` phases:
// `yield_across_try_handler` would silently run the whole coroutine to
// completion in one resume instead of suspending in the handler, because
// that lowering does not go through `cmd_try` the way the real VM does. See
// `cmd_control_e2e.rs`'s identical import for the precedent.

#[derive(Clone)]
struct Capture(Rc<RefCell<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Compile and run `src`; return `(ok, result-string, captured-stdout)`.
fn run(src: &str) -> (bool, String, String) {
    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm = tcl_vm::test_support::native_vm_with_output(Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let completion = vm.try_eval_source(src).expect("the VM's own compile entry");

    let out = String::from_utf8(buf.borrow().clone()).expect("utf-8 output");
    (
        completion.code.is_ok(),
        completion.result.to_str().to_string(),
        out,
    )
}

/// The trimmed result string of a script expected to succeed.
fn result(src: &str) -> String {
    let (ok, res, _) = run(src);
    assert!(ok, "script errored: {res}");
    res
}

// Generators / yield round-trip

#[test]
fn proc_generator() {
    crate::install_surfaces();
    // tclsh 9.0.4: `coroutine` consumes the first yield ("a"); each `[c]` then
    // yields the next -> "b" "c", then the body ends -> "".
    assert_eq!(
        result("proc g {} { foreach x {a b c} { yield $x } }; coroutine c g; list [c] [c] [c]"),
        "b c {}"
    );
}

#[test]
fn native_control_conditions_and_expression_requests_suspend() {
    crate::install_surfaces();
    // C Tcl 8.6.18, 9.0.4 and 9.1.0 agree. Dynamic heads force generic
    // command dispatch; expressions never call a potentially shadowed expr.
    let cases = [
        (
            r"proc g {} {set w while; set i 0; $w {[yield condition]} {yield body; incr i}; return $i}; list [coroutine c g] [c 1] [c] [c 0]",
            "condition body condition 1",
        ),
        (
            r"proc h {} {set f for; $f {set i 0} {[yield test]} {incr i} {yield $i}; return $i}; list [coroutine c h] [c 1] [c] [c 0]",
            "test 0 test 1",
        ),
        (
            r"proc k {} {set f if; $f {[yield first]} {return yes} elseif {[yield second]} {return later} else {return no}}; list [coroutine c k] [c 0] [c 1]",
            "first second later",
        ),
        (
            r"proc tcl::mathfunc::pause {x} {yield math; return $x}; proc e {} {set exprcmd expr; $exprcmd {pause(6) + [yield command]}}; list [coroutine c e] [c] [c 4]",
            "math command 10",
        ),
        (
            r#"proc q {} {set exprcmd expr; $exprcmd {"prefix[yield string]" eq {prefixDONE}}}; list [coroutine c q] [c DONE]"#,
            "string 1",
        ),
    ];
    for (script, expected) in cases {
        assert_eq!(result(script), expected, "{script}");
    }
}

#[test]
fn expression_array_indices_and_nested_subst_suspend_without_replaying() {
    crate::install_surfaces();
    // C Tcl 8.6.18, 9.0.4 and 9.1.0: index scripts suspend; a braced
    // variable name keeps its index text literal; abrupt codes propagate.
    for (script, expected) in [
        (
            r#"set ::a(k) VALUE; proc g {} {set e expr; $e {$::a([yield INDEX]) eq "VALUE"}}; list [coroutine c g] [c k]"#,
            "INDEX 1",
        ),
        (
            r#"set ::outer(v) YES; set ::inner(k) v; proc h {} {set e expr; $e {$::outer($::inner([yield NESTED])) eq "YES"}}; list [coroutine c h] [c k]"#,
            "NESTED 1",
        ),
        (
            r#"set {::a([yield])} BRACED; proc q {} {set e expr; $e {${::a([yield])} eq "BRACED"}}; coroutine c q"#,
            "1",
        ),
        (
            r"set ::a(k) VALUE; proc r {} {set s subst; $s {$::a([yield SUBST])}}; list [coroutine c r] [c k]",
            "SUBST VALUE",
        ),
        (
            r"proc bad {} {return -code break}; set e expr; list [catch {$e {$::a([bad])}} msg] $msg",
            "3 {}",
        ),
        (
            r#"proc bad {} {return -code break}; set e expr; list [catch {$e {"before[bad]after"}} msg] $msg"#,
            "3 {}",
        ),
    ] {
        assert_eq!(result(script), expected, "{script}");
    }
}

#[test]
fn native_control_bodies_suspend_on_the_interpreter_stack() {
    crate::install_surfaces();
    // Measured with C Tcl 8.6.18, 9.0.4 and 9.1.0. Dynamic heads exercise
    // native dispatch rather than the compiler's literal control opcodes.
    assert_eq!(
        result(
            "proc g {} {set w while; set i 0; $w {$i < 3} {yield $i; incr i}; return $i}; list [coroutine c g] [c] [c] [c]"
        ),
        "0 1 2 3"
    );
    assert_eq!(
        result(
            "proc h {} {set f for; $f {set i [yield start]} {$i < 2} {yield next; incr i} {yield body-$i}; return $i}; list [coroutine c h] [c 0] [c] [c] [c] [c]"
        ),
        "start body-0 next body-1 next 2"
    );
    assert_eq!(
        result(
            "proc k {} {set f if; $f 1 {yield body; return finish} elseif {[error should-skip]} {error bad}; error after}; list [coroutine c k] [c]"
        ),
        "body finish"
    );
}

#[test]
fn yield_in_while_loop_with_state() {
    crate::install_surfaces();
    // tclsh 9.0.4: a stateful generator over an inline `while` loop. `coroutine`
    // consumes the first yield (5), so the three resumes give 6, 7, 8.
    assert_eq!(
        result(
            "proc counter {start} { set i $start; while 1 { yield $i; incr i } }; \
             coroutine c counter 5; list [c] [c] [c]"
        ),
        "6 7 8"
    );
}

#[test]
fn yield_across_nested_proc_call() {
    crate::install_surfaces();
    // tclsh 9.0.4: `yield` inside a proc the coroutine body called stays on the
    // explicit stack -> works. `coroutine` consumes the first yield ("deep").
    assert_eq!(
        result(
            "proc inner {} { yield deep } ; proc g {} { inner; yield back }; \
             coroutine c g; list [c] [c]"
        ),
        "back {}"
    );
}

#[test]
fn yield_resume_value_via_command_substitution() {
    crate::install_surfaces();
    // tclsh 9.0.4: the canonical resume-value idiom `set x [yield]`. `coroutine`
    // runs the body to the first `yield` (returning ""); each resume delivers its
    // argument as that `yield`'s result, which the body echoes on the next yield.
    // A whole-word `[yield]` compiles to an inline INVOKE, so the yield stays on
    // the explicit stack (a runtime `subst_word` re-entry could not cross it).
    assert_eq!(
        result(
            "proc g {} { while 1 { set x [yield]; puts \"got=$x\" } }; \
             coroutine c g; c one; c two"
        ),
        ""
    );
    assert_eq!(
        run("proc g {} { while 1 { set x [yield]; puts \"got=$x\" } }; \
             coroutine c g; c one; c two")
        .2,
        "got=one\ngot=two\n"
    );
}

#[test]
fn accumulator_generator_yield_expression() {
    crate::install_surfaces();
    // tclsh 9.0.4: `set n [yield $sum]` both yields a value and receives the
    // resume value in one command substitution — the generator's core pattern.
    assert_eq!(
        result(
            "proc acc {} { set sum 0; while 1 { set n [yield $sum]; incr sum $n } }; \
             coroutine a acc; list [a 5] [a 10] [a 3]"
        ),
        "5 15 18"
    );
}

// yield across `catch`

#[test]
fn yield_inside_catch_body_round_trips() {
    crate::install_surfaces();
    // tclsh 9.0.4: a `yield` inside a `catch {…}` body runs on the explicit
    // stack, so the coroutine suspends *through* the catch and, on resume, the
    // resume value becomes the catch body's result (status 0).
    assert_eq!(
        result(
            "proc g {} { set r [catch {yield inner} m]; yield \"done:$r:$m\" }; \
             coroutine c g; list [c] [c foo]"
        ),
        "done:0: foo"
    );
}

#[test]
fn yield_in_catch_inside_a_generator_loop() {
    crate::install_surfaces();
    // A generator whose loop body wraps each `yield` in `catch`: the three
    // resumes see 2, 3, then the body returns.
    assert_eq!(
        result(
            "proc g {} { foreach n {1 2 3} { catch {yield $n} }; return finished }; \
             coroutine c g; list [c] [c] [c]"
        ),
        "2 3 finished"
    );
}

#[test]
fn catch_captures_a_post_resume_error_across_yield() {
    crate::install_surfaces();
    // tclsh 9.0.4: the body yields inside the catch, then (after resume) raises an
    // error — which the *same* catch captures (status 1, message), proving the
    // catch context survives the suspend/resume.
    assert_eq!(
        result(
            "proc g {} { set c [catch { set x [yield a]; error \"boom-$x\" } m]; yield \"$c/$m\" }; \
             coroutine c g; list [c] [c Z]"
        ),
        "1/boom- Z"
    );
}

#[test]
fn nested_catch_try_multicommand_phases_survive_yields() {
    crate::install_surfaces();
    // tclsh 9.0.4: the try body resumes, errors into its handler, and the
    // multi-command handler itself suspends/resumes before returning through
    // the still-live outer catch.
    assert_eq!(
        result(
            "proc g {} { set c [catch {try {set x [yield a]; error \"boom-$x\"} on error m {set y [yield handled]; set m \"$m/$y\"}} r]; yield \"$c/$r\" }; \
             list [coroutine c g] [c Z] [c Y]"
        ),
        "a handled 0/boom-Z/Y"
    );
}

#[test]
fn dynamic_catch_try_phase_words_survive_yields_on_runtime_path() {
    crate::install_surfaces();
    // tclsh 9.0.4: dynamic phase words decline literal inline emission, while
    // catch and try's explicit-stack runtime paths preserve both suspensions
    // and the two-element handler variable-list binding.
    assert_eq!(
        result(
            "proc g {} { set body {set x [yield a]; error \"boom-$x\"}; set handler {set y [yield handled]; list \"$m/$y\" [dict get $o -code]}; set c [catch {try $body on error {m o} $handler} r]; yield [list $c $r] }; \
             list [coroutine c g] [c Z] [c Y]"
        ),
        "a handled {0 {boom-Z/Y 1}}"
    );
}

// yield across `lmap`

#[test]
fn yield_across_lmap_generator_collects() {
    crate::install_surfaces();
    // tclsh 9.0.4: a straight-line `lmap` body lowers to the inline collecting
    // loop, so `yield` crosses it on the explicit stack. `coroutine` consumes the
    // first yield (1); the resumes see 2, 3, and the loop then returns the mapped
    // list of the three resume values.
    assert_eq!(
        result(
            "proc g {} { lmap n {1 2 3} {yield $n} }; \
             coroutine c g; list [c A] [c B] [c C]"
        ),
        "2 3 {A B C}"
    );
}

#[test]
fn yield_across_multivar_lmap_generator() {
    crate::install_surfaces();
    // A two-variable `lmap` (2 groups over 4 elements = 2 iterations): the first
    // yield ("12") is consumed by creation, `[c P]` yields the second ("34"), then
    // the loop returns the collected resume values `{P Q}`.
    assert_eq!(
        result(
            "proc g {} { lmap {a b} {1 2 3 4} {yield $a$b} }; \
             coroutine c g; list [c P] [c Q]"
        ),
        "34 {P Q}"
    );
}

#[test]
fn yield_across_value_consumed_lmap_generator() {
    crate::install_surfaces();
    // `set r [lmap x {1 2} { yield $x }]` reaches `lmap` through
    // generic command dispatch (a value-consuming position, not a bare
    // statement); running that through `Vm::eval_source`'s nested drive would
    // reject the `yield` with "cannot yield: C stack busy". tclsh 9.0.4:
    // creation consumes the first yield (1, whose resume value "A" becomes
    // the first iteration's collected element); `[c A]` yields the second
    // (2); `[c B]`'s resume value "B" becomes the second iteration's
    // collected element, and the proc then returns the collected list.
    assert_eq!(
        result(
            "proc g {} { set r [lmap x {1 2} { yield $x }]; return $r }; \
             coroutine c g; list [c A] [c B]"
        ),
        "2 {A B}"
    );
}

// yield across `subst`

#[test]
fn yield_across_subst_command_substitutions() {
    crate::install_surfaces();
    // tclsh 9.0.4: a `subst` whose template has yielding `[…]` brackets runs on a
    // scanner-driven subst frame, so `yield` crosses it. `coroutine` consumes the
    // first yield (1); `[c P]` resumes it (folding "P" into the output) and yields
    // the second bracket's 2; `[c Q]` resumes that and the scan finishes with the
    // fully-substituted template.
    assert_eq!(
        result(
            "proc g {} { subst {a=[yield 1]b=[yield 2]} }; \
             coroutine c g; list [c P] [c Q]"
        ),
        "2 a=Pb=Q"
    );
}

#[test]
fn subst_generator_of_bracket_values() {
    crate::install_surfaces();
    // Two adjacent yielding brackets: the resume values concatenate into the subst
    // result once the scan completes.
    assert_eq!(
        result(
            "proc g {} { subst {[yield a][yield b]} }; \
             coroutine c g; list [c X] [c Y]"
        ),
        "b XY"
    );
}

#[test]
fn catch_absorbs_subst_bracket_error_across_yield() {
    crate::install_surfaces();
    // A `subst` bracket yields, then (after resume) a later bracket errors; the
    // error propagates out of the subst and is caught by the enclosing `catch`,
    // proving the subst frame's state survived the suspend and its error unwinds
    // cleanly (status 1, message).
    assert_eq!(
        result(
            "proc g {} { set r [catch {subst {v=[yield 1][error boom]}} m]; yield \"$r/$m\" }; \
             coroutine c g; list [c A] [c B]"
        ),
        "1/boom B"
    );
}

#[test]
fn yield_in_command_argument_position() {
    crate::install_surfaces();
    // tclsh 9.0.4: `[yield a]` as a command argument stays on the explicit stack.
    // `coroutine` consumes the first yield ("a"); the resume value ("X") is what
    // `set` stores and the body returns.
    assert_eq!(
        result(
            "proc g {} { set r [string cat [yield a]]; return $r }; \
             coroutine c g; c X"
        ),
        "X"
    );
}

// coroutine … apply {lambda}

#[test]
fn coroutine_apply_generator() {
    crate::install_surfaces();
    // tclsh 9.0.4: `coroutine c apply {lambda}` — the canonical anonymous
    // generator. The lambda body runs on the coroutine's explicit stack, so
    // `yield` in its loop works. Creation consumes the first yield ("hi"); the
    // four resumes give 1, 2, 3, then "" as the body ends.
    assert_eq!(
        run(
            "coroutine c apply {{} { yield hi; foreach x {1 2 3} { yield $x } }}; \
             puts [c]; puts [c]; puts [c]; puts [c]"
        )
        .2,
        "1\n2\n3\n\n"
    );
}

#[test]
fn coroutine_apply_with_parameter() {
    crate::install_surfaces();
    // tclsh 9.0.4: the lambda's formal parameter is bound from the extra
    // `coroutine` arguments. Creation consumes the first yield (10).
    assert_eq!(
        result(
            "coroutine c apply {{start} { set i $start; while 1 { yield $i; incr i } }} 10; \
             list [c] [c] [c]"
        ),
        "11 12 13"
    );
}

#[test]
fn coroutine_apply_lambda_proc_is_cleaned_up() {
    crate::install_surfaces();
    // tclsh 9.0.4: deleting the coroutine drops it; the VM additionally tears
    // down the internal proc the lambda was bound to (no leak). Observing "1"
    // here (the `catch` on the now-gone `c`) matches C's post-delete behaviour.
    assert_eq!(
        result("coroutine c apply {{} { yield a; yield b }}; rename c {}; catch {c}"),
        "1"
    );
}

#[test]
fn yield_across_bare_apply_call() {
    crate::install_surfaces();
    // `apply {{} { yield a }}` called *from inside* a coroutine
    // body (not as the coroutine's own initial command, which
    // `coroutine_apply_generator` above already covers via a dedicated
    // internal-proc binding) must not run the lambda body through a
    // host-stack re-entry, where `yield` could not cross it. tclsh 9.0.4:
    // the bare `apply` call yields once ("a", consumed by creation); the
    // proc then continues past it and returns "done".
    assert_eq!(
        result(
            "proc g {} { apply {{} { yield a }}; return done }; \
             coroutine c g; c"
        ),
        "done"
    );
}

// yield across `try`

#[test]
fn yield_across_try_body() {
    crate::install_surfaces();
    // tclsh 9.0.4: running `try`'s body through `Vm::eval_source`'s
    // nested drive (`cmd_try.rs`'s `eval_body`) would reject a `yield` inside
    // it with "cannot yield: C stack busy". Creation consumes the first
    // yield ("a"); `[c]` resumes it, runs the second `yield b`, and returns
    // "b" (the resume value from creation, "a", is discarded — nothing reads
    // it).
    assert_eq!(
        result(
            "proc g {} { try { yield a; yield b } finally {}; return done }; \
             coroutine c g; c"
        ),
        "b"
    );
}

#[test]
fn yield_across_try_handler() {
    crate::install_surfaces();
    // A matched `on ok` handler's script also runs on the explicit stack:
    // the body yields once (consumed by creation), the resume value becomes
    // the body's result, the handler matches (`on ok`) and itself yields.
    assert_eq!(
        result(
            "proc g {} { try { yield a } on ok {v} { yield \"h:$v\" }; return done }; \
             coroutine c g; c X"
        ),
        "h:X"
    );
}

#[test]
fn yield_across_try_finally() {
    crate::install_surfaces();
    // `finally` runs as its own phase on the explicit stack too: the body
    // completes without yielding, `finally` itself yields (creation consumes
    // it — "mid"), and once resumed `finally`'s own `Ok` completion does not
    // override the `try`'s result — the body's original outcome ("done")
    // does.
    assert_eq!(
        result(
            "proc g {} { set r [try { set x done } finally { yield mid }]; return $r }; \
             list [coroutine c g] [c]"
        ),
        "mid done"
    );
}

#[test]
fn independent_coroutines_interleave() {
    crate::install_surfaces();
    // tclsh 9.0.4: two coroutines keep separate state.
    assert_eq!(
        result(
            "proc g {n} { while 1 { yield $n; incr n } }; \
             coroutine a g 10; coroutine b g 20; string cat [a] [b] [a] [b]"
        ),
        "11211222"
    );
}

// Introspection: coroprobe / coroinject / corotype, and multi-arg yieldto

#[test]
fn coroprobe_reads_suspended_context() {
    crate::install_surfaces();
    // tclsh 9.0.4: `coroprobe` evaluates a command in the *suspended* coroutine's
    // own frame without resuming it — here reading its `foreach` loop variable.
    assert_eq!(
        result(
            "coroutine c apply {{} { foreach i {1 2} yield }}; \
             list [coroprobe c set i] [c] [coroprobe c set i]"
        ),
        "1 {} 2"
    );
}

#[test]
fn coroinject_runs_at_next_resume() {
    crate::install_surfaces();
    // tclsh 9.0.4: an injected command runs in the coroutine's context at its next
    // resume, receiving the suspend kind and resume value.
    assert_eq!(
        result(
            "set ::log {}; coroutine c apply {{} { foreach i {1 2} { yield $i } }}; \
             coroinject c apply {{o v} {lappend ::log $o $v; return $v}}; \
             c X; c Y; set ::log"
        ),
        "yield X"
    );
}

#[test]
fn corotype_reports_suspend_kind() {
    crate::install_surfaces();
    // tclsh 9.0.4: `::tcl::unsupported::corotype` reports how a coroutine is
    // parked; a bare `yield` reads "yield".
    assert_eq!(
        result(
            "coroutine c apply {{} { yield; yield 1 }}; c; \
             ::tcl::unsupported::corotype c"
        ),
        "yield"
    );
    let (ok, msg, _) = run("catch {::tcl::unsupported::corotype nope} e; set e");
    assert!(ok);
    assert_eq!(msg, "can only get coroutine type of a coroutine");
}

#[test]
fn yieldto_delivers_all_resume_args_as_a_list() {
    crate::install_surfaces();
    // tclsh 9.0.4: a `yieldto`-suspended coroutine accepts any number of resume
    // arguments, delivered to the `yieldto` as a list (a `yield` takes at most
    // one).
    assert_eq!(
        result(
            "proc g {} { set a 1; while 1 { set a [yieldto return -level 0 $a] } }; \
             coroutine c g; c; c a b c"
        ),
        "a b c"
    );
}

// info coroutine

#[test]
fn info_coroutine_inside_and_outside() {
    crate::install_surfaces();
    // tclsh 9.0.4: the running coroutine's fully-qualified name inside (the first
    // yield, which `coroutine` returns); "" at top level.
    assert_eq!(
        result("proc g {} { yield [info coroutine] }; coroutine c g"),
        "::c"
    );
    assert_eq!(result("info coroutine"), "");
}

// Errors / guards

#[test]
fn yield_outside_coroutine_errors() {
    crate::install_surfaces();
    // tclsh 9.0.4.
    let (ok, msg, _) = run("catch {yield} e; set e");
    assert!(ok);
    assert_eq!(msg, "yield can only be called in a coroutine");
}

#[test]
fn yieldto_outside_coroutine_errors() {
    crate::install_surfaces();
    let (ok, msg, _) = run("catch {yieldto set x 1} e; set e");
    assert!(ok);
    assert_eq!(msg, "yieldto can only be called in a coroutine");
}

#[test]
fn resuming_a_running_coroutine_errors() {
    crate::install_surfaces();
    // tclsh 9.0.4: a coroutine that resumes itself -> already running (caught and
    // yielded back as the first-yield value).
    assert_eq!(
        result("proc g {} { catch c e; yield $e }; coroutine c g"),
        "coroutine \"c\" is already running"
    );
}

// Teardown: completion, delete, rename

#[test]
fn completed_coroutine_command_is_removed() {
    crate::install_surfaces();
    // tclsh 9.0.4: once the body returns, the command is gone.
    assert_eq!(
        result("proc g {} { yield a; return done }; coroutine c g; c; catch {c}"),
        "1"
    );
}

#[test]
fn coroutine_replaces_a_proc_and_removes_its_command_on_completion() {
    crate::install_surfaces();
    // Tcl 9.0.4: creation replaces the proc before running the coroutine; a
    // coroutine that immediately completes returns its result and removes its
    // own command rather than restoring the replaced proc.
    assert_eq!(
        result("proc foo {} {return OLD}; list [coroutine foo list OK] [info commands foo]"),
        "OK {}"
    );
}

#[test]
fn coroutine_replacing_its_initial_command_detects_self_resume() {
    crate::install_surfaces();
    // Tcl 9.0.4: the newly-published coroutine command is what its body resolves
    // `foo` to, so the initial call attempts to resume itself while running.
    let (ok, msg, _) = run("coroutine foo foo");
    assert!(!ok);
    assert_eq!(msg, "coroutine \"foo\" is already running");
}

#[test]
fn coroutine_replacing_a_specialised_builtin_deopts_before_self_resume() {
    crate::install_surfaces();
    // Tcl 9.0.4: the initial body may have compiled `llength` to a specialised
    // opcode before the resume command replaced it. Its first tick must observe
    // that replacement, redispatch to the coroutine, and report re-entry.
    assert_eq!(
        result(
            "set code [catch {coroutine llength llength {a b}} msg]; \
             list $code $msg [info commands llength]"
        ),
        "1 {coroutine \"llength\" is already running} {}"
    );
}

#[test]
fn completed_hidden_coroutine_is_retired_from_hidden_state() {
    crate::install_surfaces();
    // Tcl 9.0.4: completing through invokehidden consumes the hidden token;
    // neither a second resume nor a later expose can resurrect it. Exposing a
    // vanished hidden token is itself a structured lookup error.
    assert_eq!(
        result(
            "proc g {} {yield a; return done}; coroutine c g; interp hide {} c held; \
             list [interp invokehidden {} held] [interp hidden {}] \
             [catch {interp invokehidden {} held}] [catch {interp expose {} held again}]"
        ),
        "done {} 1 1"
    );
}

#[test]
fn completed_hidden_coroutine_fires_its_delete_trace_once() {
    crate::install_surfaces();
    assert_eq!(
        result(
            "proc g {} {yield a; return done}; proc cb args {lappend ::events [lindex $args end]}; \
             coroutine c g; trace add command c delete cb; interp hide {} c held; \
             list [interp invokehidden {} held] $::events [interp hidden {}]"
        ),
        "done delete {}"
    );
}

#[test]
fn equal_visible_and_hidden_tokens_keep_distinct_traces_and_coroutines() {
    crate::install_surfaces();
    // Tcl 9.0.4 oracle: `visible visible-enter visible-leave hidden-enter
    // hidden-delete b`. The visible `b` survives retirement of the hidden
    // coroutine whose token is also `b`.
    assert_eq!(
        result(
            "set ev {}; proc g {} {yield first; return hiddenDone}; coroutine a g; \
             proc b {} {return visible}; \
             trace add command a delete {apply {{args} {lappend ::ev hidden-delete}}}; \
             trace add execution a {enter leave} {apply {{args} {lappend ::ev hidden-[lindex $args end]}}}; \
             trace add command b delete {apply {{args} {lappend ::ev visible-delete}}}; \
             trace add execution b {enter leave} {apply {{args} {lappend ::ev visible-[lindex $args end]}}}; \
             interp hide {} a b; set visible [b]; set hidden [interp invokehidden {} b]; \
             list $visible $hidden $::ev [info commands b] [interp hidden {}]"
        ),
        "visible hiddenDone {visible-enter visible-leave hidden-enter hidden-delete} b {}"
    );
}

#[test]
fn equal_hidden_tokens_hold_independent_coroutines_in_distinct_interpreters() {
    crate::install_surfaces();
    assert_eq!(
        result(
            "proc g {tag} {yield $tag; return $tag-done}; \
             coroutine a g root; proc b {} {return root-visible}; interp hide {} a b; \
             interp create child; child eval {proc g {tag} {yield $tag; return $tag-done}; \
                 coroutine a g child; proc b {} {return child-visible}}; \
             interp hide child a b; \
             list [b] [child eval b] [interp invokehidden {} b] \
                  [interp invokehidden child b] [b] [child eval b]"
        ),
        "root-visible child-visible root-done child-done root-visible child-visible"
    );
}

#[test]
fn errored_hidden_coroutine_retires_without_touching_equal_visible_command() {
    crate::install_surfaces();
    assert_eq!(
        result(
            "set ev {}; proc g {} {yield first; error boom}; coroutine a g; \
             proc b {} {return visible}; \
             trace add command a delete {apply {{args} {lappend ::ev hidden-delete}}}; \
             trace add command b delete {apply {{args} {lappend ::ev visible-delete}}}; \
             interp hide {} a b; catch {interp invokehidden {} b} message; \
             list $message [b] $::ev [interp hidden {}]"
        ),
        "boom visible hidden-delete {}"
    );
}

#[test]
fn hidden_alias_to_equal_visible_coroutine_uses_target_domain() {
    crate::install_surfaces();
    assert_eq!(
        result(
            "proc g {} {yield first; return done}; coroutine b g; \
             interp alias {} a {} b; interp hide {} a b; \
             list [interp invokehidden {} b] [info commands b] [interp hidden {}]"
        ),
        "done {} b"
    );
}

#[test]
fn deleting_a_suspended_coroutine() {
    crate::install_surfaces();
    // tclsh 9.0.4: `rename $coro {}` drops a suspended coroutine.
    assert_eq!(
        result("proc g {} { yield; yield }; coroutine c g; rename c {}; catch {c}"),
        "1"
    );
}

#[test]
fn renaming_a_coroutine_keeps_it_working() {
    crate::install_surfaces();
    // tclsh 9.0.4: a renamed coroutine keeps its continuation under the new name
    // (created -> yield 1; `c` -> yield 2; rename; `d` -> return 3).
    assert_eq!(
        result("proc g {} { yield 1; yield 2; return 3 }; coroutine c g; c; rename c d; d"),
        "3"
    );
}

#[test]
fn body_returning_a_custom_code_propagates_it() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-2.4): a coroutine whose body finishes with a
    // non-standard `return -code 100` surfaces code 100 to the resumer, so
    // `catch` reports 100 (not 0). Wrapped in `apply` for a proc-level context.
    assert_eq!(
        result(
            "apply {{} { coroutine foo ::apply [list {} {yield;yield 1; return -code 100 ouch!}]; \
             list [foo] [catch foo msg] $msg [catch foo msg] $msg }}"
        ),
        "1 100 ouch! 1 {invalid command name \"foo\"}"
    );
}

#[test]
fn info_coroutine_is_empty_after_self_deletion() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-3.5): once a coroutine deletes its own command,
    // `[info coroutine]` reports empty even though its driver is still running.
    assert_eq!(
        result(
            "proc a {} {info coroutine}; proc b {} {rename [info coroutine] {}; a}; \
             coroutine foo b"
        ),
        ""
    );
}

#[test]
fn completing_coroutine_fires_local_unset_traces() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-4.1): the coroutine's frame is destroyed when its
    // body finishes, so the traced local `v` gets its unset trace (after the two
    // writes across the two resumes).
    assert_eq!(
        result(
            "proc foo {} { set v 1; trace add variable v {write unset} bar; \
             yield; set v 2; yield; set v 3 }; \
             proc bar args {lappend ::res $args}; coroutine a foo; \
             apply {{} { list [a] [a] $::res }}"
        ),
        "{} 3 {{v {} write} {v {} write} {v {} unset}}"
    );
}

#[test]
fn deleting_a_suspended_coroutine_fires_local_unset_traces() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-4.3 tail): deleting a *suspended* coroutine unsets
    // its parked locals, firing their unset traces even though the frame never
    // returns normally.
    assert_eq!(
        result(
            "proc foo {} { set v 1; trace add variable v {write unset} bar; \
             yield; set v 2; yield; set v 3 }; \
             proc bar args {lappend ::res $args}; \
             apply {{} { coroutine a foo; a; rename a {}; set ::res }}"
        ),
        "{v {} write} {v {} unset}"
    );
}

#[test]
fn coroutine_cleanup_preserves_a_callback_created_replacement() {
    crate::install_surfaces();
    // Destroying the parked frame fires arbitrary variable-unset callbacks.
    // A command installed by that callback is a newer generation and must not
    // be removed by the outer coroutine deletion. Exact Tcl 9.0.4 oracle.
    assert_eq!(
        result(
            "set log {}
             proc u {n1 n2 op} {
                 lappend ::log [list $n1 $n2 $op]
                 proc co {} {return NEW}
             }
             proc body {} {
                 set x 1
                 trace add variable x unset u
                 yield ready
             }
             coroutine co body
             rename co {}
             list [info commands co] [catch {co} m] $m $log"
        ),
        "co 0 NEW {{x {} unset}}"
    );
}

#[test]
fn coroutine_cleanup_retires_a_callback_renamed_generation() {
    crate::install_surfaces();
    // Moving the dying command from its local-unset callback does not rescue
    // it: final unlink follows the original generation to the destination.
    // Exact Tcl 9.0.4 oracle.
    assert_eq!(
        result(
            "set log {}
             proc u {n1 n2 op} {
                 lappend ::log [list $n1 $n2 $op]
                 rename co moved
             }
             proc body {} {
                 set x 1
                 trace add variable x unset u
                 yield ready
             }
             coroutine co body
             rename co {}
             list [info commands co] [info commands moved] \
                  [catch {moved} m] $m $log"
        ),
        "{} {} 1 {invalid command name \"moved\"} {{x {} unset}}"
    );
}

#[test]
fn retained_namespace_teardown_retires_its_suspended_coroutine() {
    crate::install_surfaces();
    // Exact Tcl 9.0.4 oracle. The parked frame and its namespace-owned resume
    // command retain one another; namespace deferral breaks that lifecycle
    // cycle and runs the local unset trace before the last owner returns.
    assert_eq!(
        result(
            "set log {}
             proc rec {n1 n2 op} {lappend ::log [list $n1 $n2 $op]}
             namespace eval N {
                 proc coBody {} {
                     set x value
                     trace add variable x unset ::rec
                     yield parked
                 }
                 proc hold {} {
                     coroutine c coBody
                     namespace delete ::N
                 }
             }
             ::N::hold
             set log"
        ),
        "{x {} unset}"
    );
}

#[test]
fn initial_command_resolves_in_the_creation_namespace() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-4.4): the coroutine's initial command is resolved
    // in the namespace where `coroutine` was called, so the namespace-local `a`
    // (not the global one) runs.
    assert_eq!(
        result(
            "proc a {} {return global}; namespace eval b {proc a {} {return local}}; \
             namespace eval b {coroutine foo a}"
        ),
        "local"
    );
}

#[test]
fn resume_validates_a_coroutine_against_its_parked_namespace() {
    crate::install_surfaces();
    // Tcl 9.0.4: the global resume command restores the suspended ::a frame;
    // freshness validation must inspect that parked flow, not the resumer's
    // ambient global namespace.
    assert_eq!(
        result(
            "namespace eval ::a {proc gen {} {yield READY; return [namespace current]}}; \
             coroutine c ::a::gen; c"
        ),
        "::a"
    );
}

#[test]
fn yield_across_eval() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-1.9/1.10): a `yield` reached through `eval` (the
    // list form, run on the explicit stack) crosses the boundary — creation
    // consumes 0, then each resume yields the next.
    assert_eq!(
        result(
            "proc gen {} {set i 0; while {$i<3} {eval yield [expr {$i*10}]; incr i}}; \
             coroutine c gen; list [c] [c] [c]"
        ),
        "10 20 {}"
    );
}

#[test]
fn yield_across_uplevel_0() {
    crate::install_surfaces();
    // tclsh 9.0.4 (coroutine-1.7/1.8/1.12): a `yield` reached through `uplevel 0`
    // (same frame, run on the explicit stack) crosses the boundary.
    assert_eq!(
        result(
            "proc gen {} {set i 0; while {$i<3} {uplevel 0 yield [expr {$i*10}]; incr i}}; \
             coroutine c gen; list [c] [c] [c]"
        ),
        "10 20 {}"
    );
}
