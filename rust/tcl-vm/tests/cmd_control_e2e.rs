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

//! End-to-end coverage of the control-flow command implementations:
//! `try`/`throw` (`cmd_try.rs`), the `if`/`while`/`for`/`foreach`/`lmap`
//! runtime fallbacks (`cmd_control.rs`), and `switch`'s runtime path
//! (`cmd_switch.rs`).
//!
//! Each test compiles real Tcl via `tcl-compiler` and runs it through `tcl-vm`,
//! asserting the observable behaviour (result value, captured `puts` output, or
//! caught error message). Every expected value is the output of real `tclsh`
//! (8.6 and 9.0, which agree on all of these) — differential testing with tclsh
//! as the oracle. The `// tclsh:` comments cite that reference output.
//!
//! DRIVING THE RUNTIME PATH. The compiler inlines the static literal forms of
//! these constructs (e.g. `if {...} {...}`, `switch x {...}`, and — see the BUG
//! note on `try_literal_form_*` below — even some `try` forms compile to the
//! unimplemented `beginCatch` opcode). To exercise the *runtime command*
//! implementations in the three target files, every test invokes the command
//! through a computed name (`set c if; $c ...`), which defeats the inline fast
//! path and routes through the registered builtin. This is the same technique
//! the existing `run_script.rs`/`builtins_e2e.rs` suites use for fallback paths.

use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;

use tcl_compiler::cfg_builder::build_cfg_codegen;
use tcl_compiler::codegen::codegen_module;
use tcl_compiler::compile_service::BytecodeCompileService;
// Compile the way the real VM runtime does (`tcl-vm-cli`): the bytecode lowering
// turns constructs the backend can't compile correctly — a literal `try` with
// handlers, nested complex `foreach`/`lmap` — into runtime-command barriers,
// where the analysis-oriented `lower_to_ir` would instead emit `beginCatch`
// exception ranges the VM does not implement. Using the analysis lowering here
// would test bytecode the VM never actually runs.
use tcl_compiler::lowering::lower_to_ir_for_bytecode as lower_to_ir;
use tcl_registry::CommandRegistry;
use tcl_runtime_api::{
    CompileError, CompileService, ProcedureCompileTarget, ProcedureDispatch, ScriptCommandPlan,
};
use tcl_vm::Vm;

/// A `Write` sink backed by a shared buffer the test can read afterwards.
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
    let registry = CommandRegistry::build_default();
    let ir = lower_to_ir(src, &registry);
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, &registry);

    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm = Vm::with_output(Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    let completion = vm.run_module(&asm);

    let out = String::from_utf8(buf.borrow().clone()).expect("utf-8 output");
    (
        completion.code.is_ok(),
        completion.result.to_str().to_string(),
        out,
    )
}

/// Runtime compiler which deliberately emits ordinary command dispatch for
/// every dynamic script. This isolates the generic/plain `catch` and `try`
/// path without relying on execution-trace side effects to select it.
struct PlainRuntimeCompiler(BytecodeCompileService);

impl CompileService for PlainRuntimeCompiler {
    type Module = tcl_bytecode::ModuleAsm;

    fn compile(&self, src: &str) -> Result<Self::Module, CompileError> {
        self.0.compile_traced(src)
    }

    fn compile_for_profile(
        &self,
        src: &str,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> Result<Self::Module, CompileError> {
        self.0.compile_traced_for_profile(src, profile)
    }

    fn script_command_plan_for_profile(
        &self,
        src: &str,
        profile: &'static tcl_dialect::DialectProfile,
    ) -> ScriptCommandPlan {
        self.0.script_command_plan_for_profile(src, profile)
    }

    fn compile_procedure_for_profile(
        &self,
        target: ProcedureCompileTarget<'_>,
        profile: &'static tcl_dialect::DialectProfile,
        _dispatch: ProcedureDispatch,
    ) -> Result<Self::Module, CompileError> {
        self.0
            .compile_procedure_for_profile(target, profile, ProcedureDispatch::Plain)
    }
}

fn run_with_plain_runtime_compiler(src: &str) -> (bool, String, String) {
    let registry = CommandRegistry::build_default();
    let ir = lower_to_ir(src, &registry);
    let cfg = build_cfg_codegen(&ir, false);
    let asm = codegen_module(&cfg, &ir, &registry);

    let buf = Rc::new(RefCell::new(Vec::new()));
    let mut vm = Vm::with_output(Box::new(Capture(Rc::clone(&buf))));
    vm.set_compiler(Box::new(PlainRuntimeCompiler(
        BytecodeCompileService::default(),
    )));
    let completion = vm.run_module(&asm);
    let out = String::from_utf8(buf.borrow().clone()).expect("utf-8 output");
    (
        completion.code.is_ok(),
        completion.result.to_str().to_string(),
        out,
    )
}

/// A literal `catch` in a procedure may inline its exception range, but its
/// body is still a complete Tcl script. Commands after a separator must not be
/// folded into the first command's argument list; the first command's local
/// write is visible to the later error-producing command.
#[test]
fn literal_catch_multicommand_proc_body_executes_in_order() {
    // tclsh 9.0.4: `1 boom-ok`
    assert_eq!(
        run(
            "proc p {} {set code [catch {set x ok; error boom-$x} message]; list $code $message}; p"
        )
        .1,
        "1 boom-ok",
    );
}

/// The catch argument parser already removes its own outer word delimiters.
/// Braces at the beginning and end of the resulting script value belong to
/// command words and must survive inline lowering.
#[test]
fn literal_catch_preserves_braced_first_and_last_words() {
    // tclsh 9.0.4: `0 1 1`
    assert_eq!(
        run("proc p {} {set code [catch {{set} x {1}} r]; list $code $r $x}; p").1,
        "0 1 1",
    );
}

/// Each command in a segmented inline body owns its own replay text. If the
/// first command mutates the command table, deoptimising the second must not
/// replay the enclosing catch expression or run the mutation twice.
#[test]
fn literal_catch_replays_only_the_stale_nested_command_after_mutation() {
    // tclsh 9.0.4: `0 REPLACED 1`
    assert_eq!(
        run(
            "set ::runs 0; \
             proc mutate {} {incr ::runs; rename error saved_error; proc error args {return REPLACED}; return first}; \
             proc p {} {set code [catch {mutate; error \"boom\"} result]; list $code $result $::runs}; p"
        )
        .1,
        "0 REPLACED 1",
    );
}

/// Diagnostic line metadata changes as a multiline inline body advances, but
/// returning from its final nested command to the synthetic catch epilogue is
/// not a new execution of the enclosing source command. Only explicit command
/// boundaries may trigger stale-bytecode replay.
#[test]
fn multiline_catch_epilogue_does_not_replay_the_enclosing_command() {
    // tclsh 9.0.4: `0 REPLACED 1`
    assert_eq!(
        run(
            "set ::runs 0\n\
             proc mutate {} {incr ::runs; rename error saved_error; proc error args {return REPLACED}; return first}\n\
             proc p {} {\n\
                 set code [catch {\n\
                     mutate\n\
                     error boom\n\
                 } result]\n\
                 list $code $result $::runs\n\
             }\n\
             p"
        )
        .1,
        "0 REPLACED 1",
    );
}

#[test]
fn literal_catch_reports_incomplete_body_before_substitution_side_effects() {
    // tclsh 9.0.4: `1 0 {missing "}`
    assert_eq!(
        run(
            "proc p {} {set side 0; set code [catch {set x [incr side] \"} r]; list $code $side $r}; p"
        )
        .1,
        "1 0 {missing \"}",
    );
}

#[test]
fn literal_catch_executes_complete_prefix_before_later_parse_error() {
    // Tcl evaluates a script command at a time. A malformed later command is
    // caught only after every complete prefix command has already run.
    // tclsh 9.0.4: `1 1 {missing "}`
    assert_eq!(
        run(
            "proc p {} {set side 0; set code [catch {incr side; set x \"} r]; list $code $side $r}; p"
        )
        .1,
        "1 1 {missing \"}",
    );
}

#[test]
fn nested_try_executes_complete_phase_prefix_before_later_parse_error() {
    // The specialised try body reaches its handler only after the complete
    // prefix ran; the specialised handler likewise runs its complete prefix
    // before its malformed tail escapes to the enclosing catch.
    // tclsh 9.0.4: `0 1 {BODY:missing "}` / `1 1 {missing "}`
    assert_eq!(
        run(
            "proc p {} {set side 0; set code [catch {try {incr side; set x \"} on error m {set m BODY:$m}} result]; list $code $side $result}; p"
        )
        .1,
        "0 1 {BODY:missing \"}",
    );
    assert_eq!(
        run(
            "proc p {} {set side 0; set code [catch {try {error BOOM} on error m {incr side; set x \"}} result]; list $code $side $result}; p"
        )
        .1,
        "1 1 {missing \"}",
    );
}

/// A computed top-level `catch` reaches the ordinary builtin rather than the
/// procedure-only inline emitter. Its runtime compiler must preserve Tcl's
/// command-at-a-time parse boundary too.
#[test]
fn generic_top_level_catch_executes_prefix_before_fatal_tail() {
    // tclsh 9.0.4: `1 1 {missing "}`
    assert_eq!(
        run("set side 0; set c catch; set code [$c {incr side; set x \"} msg]; list $code $side $msg").1,
        "1 1 {missing \"}",
    );
}

/// The forced plain runtime compiler keeps every body command on ordinary
/// dispatch. The catch result must not depend on registry-specialised lowering.
#[test]
fn plain_dispatch_catch_executes_prefix_before_fatal_tail() {
    // tclsh 9.0.4: `1 1 {missing "}`
    assert_eq!(
        run_with_plain_runtime_compiler(
            "set side 0; set c catch; \
             set code [$c {incr side; set x \"} msg]; \
             list $code $side $msg"
        )
        .1,
        "1 1 {missing \"}",
    );
}

/// A computed top-level `try` uses the generic state machine. Its error
/// handler observes the side effect from the complete prefix and the exact Tcl
/// 9.0.4 parse message from the fatal tail.
#[test]
fn generic_top_level_try_executes_prefix_before_fatal_tail() {
    // tclsh 9.0.4: `{{missing "} 1} 1`
    assert_eq!(
        run("set side 0; set t try; \
             set result [$t {incr side; set x \"} on error m {list $m $side}]; \
             list $result $side")
        .1,
        "{{missing \"} 1} 1",
    );
}

/// Plain-dispatch runtime compilation and ordinary `try` dispatch consume the
/// same compiler-owned command-prefix plan as the optimised generic path.
#[test]
fn plain_dispatch_try_executes_prefix_before_fatal_tail() {
    // tclsh 9.0.4: `{{missing "} 1} 1`
    assert_eq!(
        run_with_plain_runtime_compiler(
            "set side 0; set t try; \
             set result [$t {incr side; set x \"} on error m {list $m $side}]; \
             list $result $side"
        )
        .1,
        "{{missing \"} 1} 1",
    );
}

/// `eval` keeps Tcl's command-at-a-time parse boundary too (#1603): a body
/// whose *later* commands do not parse still runs the commands ahead of them
/// before the error is raised, exactly as a `catch`/`try` body does.
///
/// The literal-brace form is the one that used to escape entirely — it is
/// inlined at compile time and lowered leniently, so `eval {set y "a"b}`
/// quietly meant `set y ab` and the script carried on with status 0 (#1829).
#[test]
fn eval_executes_prefix_before_fatal_tail() {
    // tclsh 8.6.18 / 9.0.4: `1 1 {missing "}`
    assert_eq!(
        run(
            "set ::side 0; set code [catch {eval {incr ::side; set x \"}} msg]; \
             list $code $::side $msg"
        )
        .1,
        "1 1 {missing \"}",
    );
    // The same body reached through a variable, which never had the inlining
    // escape but did lose the prefix.
    // tclsh 8.6.18 / 9.0.4: `1 1 {missing "}`
    assert_eq!(
        run("set ::side 0; set b {incr ::side; set x \"}; \
             set code [catch {eval $b} msg]; list $code $::side $msg")
        .1,
        "1 1 {missing \"}",
    );
    // The shape that produced a *silent wrong answer* rather than a loud one:
    // lowered leniently, `set y "a"b` quietly meant `set y ab`, so the `eval`
    // returned `ab` with status 0 where C raises.
    // tclsh 8.6.18 / 9.0.4: `1 {extra characters after close-quote}`
    assert_eq!(
        run("set code [catch {eval {set y \"a\"b}} msg]; list $code $msg").1,
        "1 {extra characters after close-quote}",
    );
    // Positive control: a literal body that parses still runs and still
    // reports success, so neither assertion above can pass merely because
    // `eval` started failing or stopped running its body.
    // tclsh 8.6.18 / 9.0.4: `0 1 ok`
    assert_eq!(
        run(
            "set ::side 0; set code [catch {eval {incr ::side; set x ok}} msg]; \
             list $code $::side $msg"
        )
        .1,
        "0 1 ok",
    );
}

/// A procedure body is compiled when the procedure is **called**, so a body
/// that does not parse neither refuses the definition nor runs with the
/// lenient lowering's invented meaning (#1829).
///
/// The single asserted value pins all three facts at once: the procedure is
/// defined (`info procs` sees it), its clean prefix runs on entry (`::side`
/// reaches 1), and the parse error is raised after that prefix rather than at
/// `proc` time.
#[test]
fn a_procedure_body_that_does_not_parse_raises_on_entry_not_at_definition() {
    // tclsh 8.6.18 / 9.0.4: `p 1 1 {missing "}`
    assert_eq!(
        run("set ::side 0; proc p {} {incr ::side; set x \"}; \
             set d [info procs p]; set code [catch {p} msg]; \
             list $d $code $::side $msg")
        .1,
        "p 1 1 {missing \"}",
    );
    // A malformed body that is never called is not an error at all: the
    // definition stands and the script runs on. This is the half that used to
    // fail at `proc` time for a body reached through a variable.
    // tclsh 8.6.18 / 9.0.4: `q survived`
    assert_eq!(
        run("proc q {} {set x \"}; list [info procs q] survived").1,
        "q survived",
    );
    // The silent-wrong-answer shape: admitted from the enclosing module's
    // lenient lowering, `set y "a"b` quietly meant `set y ab`, so calling `p`
    // returned `ab` with status 0 where C raises.
    // tclsh 8.6.18 / 9.0.4: `1 {extra characters after close-quote}`
    assert_eq!(
        run(
            "proc p {} {set y \"a\"b; return $y}; set code [catch {p} msg]; \
             list $code $msg"
        )
        .1,
        "1 {extra characters after close-quote}",
    );
    // Positive control: a body that parses still runs on call and returns its
    // value, so the two assertions above cannot pass because procedure bodies
    // stopped executing.
    // tclsh 8.6.18 / 9.0.4: `0 1 ok`
    assert_eq!(
        run("set ::side 0; proc r {} {incr ::side; set x ok}; \
             set code [catch {r} msg]; list $code $::side $msg")
        .1,
        "0 1 ok",
    );
}

/// The deferred parse error becomes an error *before* the activation's
/// completion processing, not after it.
///
/// Raising it late would let the error-context frames, the procedure
/// boundary and leave traces all run against the prefix's `ok` completion,
/// so `-errorinfo` would carry no trace and a leave trace would observe
/// code 0 while the caller received code 1.
#[test]
fn a_deferred_parse_error_is_raised_before_the_activation_is_torn_down() {
    // tclsh 8.6.18 / 9.0.4: `1` — the trace is seeded with the message and
    // carries the `eval` body frame.
    assert_eq!(
        run("catch {eval {set a 1; set x \"}} m o; \
             list [string match {missing \"*} [dict get $o -errorinfo]] \
                  [string match {*(\"eval\" body line 1)*invoked from within*} \
                               [dict get $o -errorinfo]]")
        .1,
        "1 1",
    );
    // A leave trace on a procedure whose body has a malformed tail observes
    // the error, not the prefix's success.
    // tclsh 8.6.18 / 9.0.4: `1|missing "`
    assert_eq!(
        run("proc p {} {set a 1; set x \"}; set ::seen {}; \
             trace add execution p leave \
                 {apply {{c code r op} {set ::seen \"$code|$r\"}}}; \
             catch {p} m; set ::seen")
        .1,
        "1|missing \"",
    );
    // Positive control: an ordinary runtime error in the same position
    // already behaved this way, so the assertions above cannot pass merely
    // because leave traces or `-errorinfo` stopped working.
    // tclsh 8.6.18 / 9.0.4: `1|BOOM`
    assert_eq!(
        run("proc q {} {set a 1; error BOOM}; set ::seen2 {}; \
             trace add execution q leave \
                 {apply {{c code r op} {set ::seen2 \"$code|$r\"}}}; \
             catch {q} m; set ::seen2")
        .1,
        "1|BOOM",
    );
}

/// The narrow nested `catch {try ... on error ...}` compiler specialisation
/// keeps distinct live ranges for the try body and handler. Both are complete
/// scripts: body errors reach the handler, successful handler results reach the
/// outer catch, and body success bypasses the handler.
#[test]
fn nested_catch_try_multicommand_phases_preserve_results() {
    // tclsh 9.0.4: `0 boom-ok/handled`
    assert_eq!(
        run(
            "proc p {} {set code [catch {try {set x ok; error boom-$x} on error message {set suffix handled; set message $message/$suffix}} result]; list $code $result}; p"
        )
        .1,
        "0 boom-ok/handled",
    );
    // tclsh 9.0.4: `0 ok`
    assert_eq!(
        run(
            "proc p {} {set code [catch {try {set x ok; set x} on error message {error unexpected}} result]; list $code $result}; p"
        )
        .1,
        "0 ok",
    );
}

/// The nested inline shape uses Tcl's list grammar for `variableList` and
/// binds the body's result and options separately, like Tcl 9.0.4.
#[test]
fn nested_catch_try_binds_result_and_options_variables() {
    // tclsh 9.0.4: `0 boom`
    assert_eq!(
        run(
            "proc p {} {set code [catch {try {error boom} on error {m o} {set m}} result]; list $code $result}; p"
        )
        .1,
        "0 boom",
    );
    // tclsh 9.0.4: `0 {boom 1}`
    assert_eq!(
        run(
            "proc p {} {set code [catch {try {error boom} on error {m o} {list $m [dict get $o -code]}} result]; list $code $result}; p"
        )
        .1,
        "0 {boom 1}",
    );
}

/// Substituted catch/try phase words must retain Tcl's pre-invocation word
/// substitution. The literal specialisers decline these shapes and the shared
/// explicit-stack runtime commands evaluate their resulting script values.
#[test]
fn catch_and_nested_try_decline_dynamic_phase_words() {
    // tclsh 9.0.4: `1 boom`
    assert_eq!(
        run("proc p {} {set body {error boom}; set code [catch $body result]; list $code $result}; p").1,
        "1 boom",
    );
    // tclsh 9.0.4: `0 {boom 1}` for a substituted try body.
    assert_eq!(
        run(
            "proc p {} {set body {error boom}; set code [catch {try $body on error {m o} {list $m [dict get $o -code]}} result]; list $code $result}; p"
        )
        .1,
        "0 {boom 1}",
    );
    // tclsh 9.0.4: `0 {boom 1}` for a substituted handler body.
    assert_eq!(
        run(
            "proc p {} {set handler {list $m [dict get $o -code]}; set code [catch {try {error boom} on error {m o} $handler} result]; list $code $result}; p"
        )
        .1,
        "0 {boom 1}",
    );
    // tclsh 9.0.4: `0 {boom 1}` for a substituted handler variable list.
    assert_eq!(
        run(
            "proc p {} {set vars {m o}; set code [catch {try {error boom} on error $vars {list $m [dict get $o -code]}} result]; list $code $result}; p"
        )
        .1,
        "0 {boom 1}",
    );
}

/// A braced handler body may still contain a dynamic variable-name word. The
/// handler's typed `set` lowering hook is not enough to use `STORE_SCALAR1`:
/// Tcl substitutes `$target` before selecting the variable to write.
#[test]
fn nested_try_handler_declines_dynamic_set_target() {
    // tclsh 9.0.4: `0 changed changed`
    assert_eq!(
        run(
            "proc p {} {set target m; set m outer; set code [catch {try {error boom} on error {m o} {set $target changed}} result]; list $code $result $m}; p"
        )
        .1,
        "0 changed changed",
    );
}

/// A quoted catch body has already undergone Tcl's word substitution. It must
/// stay on the generic command path even when its current text happens to be
/// static.
#[test]
fn catch_declines_unbraced_script_body() {
    // tclsh 9.0.4: "1 boom"
    assert_eq!(
        run("proc p {} {set code [catch \"error boom\" result]; list $code $result}; p").1,
        "1 boom",
    );
}

// try / throw  (cmd_try.rs)
//
// Driven through a computed command name `set t try; $t ...` so the construct
// routes through the registered `cmd_try`/`cmd_throw` builtins. (The literal
// `try { ... } on ... { ... }` form is mis-compiled — see `try_literal_form_*`.)

/// `try body` with no handlers returns the body result; an unmatched error
/// propagates.
#[test]
fn try_body_only_passes_through() {
    // tclsh: `2`
    assert_eq!(run("set t try; $t { expr {1+1} }").1, "2");
    // No matching handler: the error propagates.
    // tclsh: error "boom"
    let (ok, msg, _) = run("set t try; $t { error boom }");
    assert!(!ok);
    assert_eq!(msg, "boom");
}

/// `on code varList script`: an `on ok` handler binds the body result and runs;
/// an `on error` handler binds `[resultVar optionsVar]` and the options dict
/// carries `-code`/`-errorcode`.
#[test]
fn try_on_ok_and_on_error() {
    // tclsh: `5`
    assert_eq!(run("set t try; $t { expr {2+3} } on ok r { set r }").1, "5");
    // on error binds result + options; -code is 1 (error).
    // tclsh: `oops 1`
    assert_eq!(
        run("set t try; $t { error oops } on error {m o} { list $m [dict get $o -code] }").1,
        "oops 1",
    );
}

/// `on` matches the numeric completion code: `on 7` matches a `return -code 7`
/// body; the symbolic word `break` (code 3) matches a `break` body.
#[test]
fn try_on_numeric_and_symbolic_codes() {
    // A custom completion code 7 raised by the body matches `on 7`.
    // tclsh: `hi`
    assert_eq!(
        run("set t try; $t { return -code 7 hi } on 7 r { set r }").1,
        "hi",
    );
    // Symbolic `break` (= code 3): a `break` body is caught by `on break`.
    // tclsh: `caught`
    assert_eq!(
        run("set t try; $t { break } on break {} { set r caught }").1,
        "caught",
    );
}

/// `trap pattern varList script`: matches an error whose `-errorcode` has the
/// given leading sublist. An empty pattern matches any error.
#[test]
fn try_trap_errorcode_prefix() {
    // A `throw {MY ERR} boom` is trapped by `trap MY` (leading-sublist match).
    // tclsh: `caught boom {MY ERR}`
    assert_eq!(
        run("set t try; $t { throw {MY ERR} boom } trap MY {m o} \
             { list caught $m [dict get $o -errorcode] }")
        .1,
        "caught boom {MY ERR}",
    );
    // A `return -code error -errorcode {A B}` body is trapped by `trap {A B}`.
    // tclsh: `fail`
    assert_eq!(
        run("set t try; $t { return -code error -errorcode {A B} fail } trap {A B} m { set m }").1,
        "fail",
    );
    // Empty trap pattern matches any error.
    // tclsh: `any`
    assert_eq!(
        run("set t try; $t { error whatever } trap {} {} { set r any }").1,
        "any",
    );
}

/// A `trap` whose pattern is not a prefix of the error's `-errorcode` does NOT
/// match, so the error propagates.
#[test]
fn try_trap_no_match_propagates() {
    // errorcode is {MY ERR}; `trap OTHER` does not match → propagate.
    // tclsh: error "boom" (rc 1)
    let (ok, msg, _) = run("set t try; $t { throw {MY ERR} boom } trap OTHER {} { set r x }");
    assert!(!ok);
    assert_eq!(msg, "boom");
}

/// `finally` always runs; an ok finally leaves the prior outcome, a throwing
/// finally overrides it.
#[test]
fn try_finally_runs_and_can_override() {
    // finally runs for its side effect; the on-error result is preserved.
    // tclsh stdout: "FIN\n", and the `try` result is "got".
    assert_eq!(
        run("set t try; puts [$t { error e } on error {} { set r got } finally { puts FIN }]").2,
        "FIN\ngot\n",
    );
    // A throwing finally overrides the handler's result/outcome.
    // tclsh: `finerr`
    let (ok, msg, _) =
        run("set t try; $t { error e } on error {} { set x ok } finally { error finerr }");
    assert!(!ok);
    assert_eq!(msg, "finerr");
}

/// `finally` runs even when the body succeeds and no handler matches.
#[test]
fn try_finally_runs_on_success() {
    // tclsh stdout: "FIN\n", result "5".
    assert_eq!(
        run("set t try; puts [$t { expr {2+3} } finally { puts FIN }]").2,
        "FIN\n5\n",
    );
}

/// A handler that itself throws supersedes the body's exception and chains it
/// via `-during` (TIP 329 exception chaining): the body's options ride along.
#[test]
fn try_handler_throws_chains_during() {
    let (ok, _msg, _) = run("set t try; $t { error body } on error {} { error handler }");
    assert!(!ok);
    // The propagated error's options carry a `-during` link to the body error,
    // whose own `-code` is 1.
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set t try\n",
            "catch {$t { error body } on error {} { error handler }} m o\n",
            "dict get [dict get $o -during] -code"
        ))
        .1,
        "1",
    );
}

/// An `on error -` (dash body) falls through to the next clause's body.
#[test]
fn try_dash_fallthrough() {
    // The first clause's `-` body falls through to the next `on` clause's body.
    // tclsh: `fell`
    assert_eq!(
        run("set t try; $t { error e } on error {} - on error {} { set r fell }").1,
        "fell",
    );
    // A multi-step `-` chain across `trap` clauses resolves to the next real body.
    // tclsh: `td`
    assert_eq!(
        run("set t try; $t { throw {A} x } trap A {} - trap {} {} { set r td }").1,
        "td",
    );
}

/// `try`'s handler-type word is a `Tcl_GetIndexFromObj(…,
/// "handler type", 0)` table, so the three types abbreviate and the empty word
/// — a prefix of all three — is `ambiguous handler type ""`, not `bad`.
///
/// tclsh 8.6.16 / 9.0.4:
///   try {} o error {} {}  -> {}       ;  try {} f {}      -> {}
///   try {} t {} {} {}     -> {}
///   try {} {} error {} {} -> ambiguous handler type "": must be finally, on, or trap
///   try {} x error {} {}  -> bad handler type "x": must be finally, on, or trap
///   try {} x              -> bad handler type "x": … (the type precedes the arity)
#[test]
fn try_handler_type_resolves_like_tcl_get_index_from_obj() {
    const MUST: &str = "must be finally, on, or trap";
    // Unique prefixes resolve to their clause grammar.
    assert_eq!(run("set t try; $t {set x ok} o error {} {set x h}").1, "ok");
    assert_eq!(run("set t try; $t {set x ok} f {set y 1}").1, "ok");
    assert_eq!(run("set t try; $t {set x ok} t {} {} {set x h}").1, "ok");
    // The empty word prefixes all three ⇒ ambiguous.
    assert_eq!(
        run("set t try; catch {$t good {} error {} {x}} e; set e").1,
        format!("ambiguous handler type \"\": {MUST}"),
    );
    // The type is resolved before the clause's arity.
    assert_eq!(
        run("set t try; catch {$t good x} e; set e").1,
        format!("bad handler type \"x\": {MUST}"),
    );
}

/// `try` grammar errors are raised before the body runs (validated by
/// `parse_clauses`).
#[test]
fn try_grammar_errors() {
    // tclsh: `bad handler type "badkw": must be finally, on, or trap`
    assert_eq!(
        run("set t try; catch {$t good badkw foo} e; set e").1,
        "bad handler type \"badkw\": must be finally, on, or trap",
    );
    // tclsh: `wrong # args to on clause: must be "... on code variableList script"`
    assert_eq!(
        run("set t try; catch {$t good on} e; set e").1,
        "wrong # args to on clause: must be \"... on code variableList script\"",
    );
    // tclsh: `wrong # args to trap clause: must be "... trap pattern variableList script"`
    assert_eq!(
        run("set t try; catch {$t good trap} e; set e").1,
        "wrong # args to trap clause: must be \"... trap pattern variableList script\"",
    );
    // tclsh: `wrong # args to finally clause: must be "... finally script"`
    assert_eq!(
        run("set t try; catch {$t good finally} e; set e").1,
        "wrong # args to finally clause: must be \"... finally script\"",
    );
    // tclsh: `finally clause must be last`
    assert_eq!(
        run("set t try; catch {$t good finally a b} e; set e").1,
        "finally clause must be last",
    );
    // tclsh: `bad completion code "notacode": ...`
    assert_eq!(
        run("set t try; catch {$t good on notacode {} {x}} e; set e").1,
        "bad completion code \"notacode\": must be ok, error, return, break, \
         continue, or an integer",
    );
    // tclsh: `last non-finally clause must not have a body of "-"`
    assert_eq!(
        run("set t try; catch {$t good on error {} -} e; set e").1,
        "last non-finally clause must not have a body of \"-\"",
    );
    // tclsh: `wrong # args: should be "try body ?handler ...? ?finally script?"`
    assert_eq!(
        run("set t try; catch {$t} e; set e").1,
        "wrong # args: should be \"try body ?handler ...? ?finally script?\"",
    );
}

/// A `trap` pattern that is not a well-formed list errors (the `as_list` Err arm
/// in `parse_clauses`). The VM reports a `must be a list` prefix error.
#[test]
fn try_trap_bad_pattern_list() {
    // An unbalanced brace makes the pattern an invalid list; the parse error is
    // caught. The VM's `parse_clauses` rejects it with a "must be a list" wording.
    let (ok, m, _) = run("set t try; catch {$t good trap \"a b \\{\" {} {x}} e; set e");
    assert!(ok, "the catch should complete: {m}");
    assert!(
        m.contains("must be a list"),
        "expected a 'must be a list' prefix error, got: {m}",
    );
}

/// A completion code outside the signed 32-bit range is not a valid `on` code
/// word (error-20.2): `code_word_to_int` rejects it.
#[test]
fn try_on_code_out_of_int_range() {
    // tclsh: `bad completion code "9999999999": ...`
    assert_eq!(
        run("set t try; catch {$t good on 9999999999 {} {x}} e; set e").1,
        "bad completion code \"9999999999\": must be ok, error, return, break, \
         continue, or an integer",
    );
}

/// `throw type message` raises an error with `-errorcode type`. The type must be
/// a non-empty list; `throw` arity is exactly 2.
#[test]
fn throw_command() {
    // tclsh: `boom {MY ERR}`
    assert_eq!(
        run("set th throw; catch {$th {MY ERR} boom} m o; list $m [dict get $o -errorcode]").1,
        "boom {MY ERR}",
    );
    // tclsh: `type must be non-empty list`
    let (ok, msg, _) = run("set th throw; $th {} msg");
    assert!(!ok);
    assert_eq!(msg, "type must be non-empty list");
    // tclsh: `wrong # args: should be "throw type message"`
    let (ok, msg, _) = run("set th throw; $th");
    assert!(!ok);
    assert_eq!(msg, "wrong # args: should be \"throw type message\"");
}

/// The LITERAL `try { body } on error {vars} { handler }` form must route
/// through `cmd_try`. The analysis lowering emits the bytecode exception-range
/// opcode (`beginCatch`) for it, which the VM does not implement; the *bytecode*
/// lowering the real VM runtime uses (`lower_to_ir_for_bytecode`, mirrored by
/// this file's `run`) instead drops it to a runtime-command barrier, so the
/// handler runs. Both literal and dynamic forms must preserve the handler
/// and `finally` completion semantics.
///
/// tclsh 8.6/9.0:  `try { error oops } on error {m o} { set m }`  ->  result "oops" (rc 0)
///
#[test]
fn try_literal_form_on_error_handler() {
    // tclsh: `oops` (the handler runs and returns the body's message)
    let (ok, msg, _) = run("try { error oops } on error {m o} { set m }");
    assert!(
        ok,
        "literal try/on-error should run the handler, got error: {msg}",
    );
    assert_eq!(msg, "oops");
}

// if  (cmd_control.rs, runtime fallback via computed command name)

/// The runtime `if` fallback: then/elseif/else chains, the optional `then`/
/// `else` keywords, and the implicit (bare) else body.
#[test]
fn if_runtime_then_elseif_else() {
    // tclsh: `yes`
    assert_eq!(
        run("set c if; $c {1} {set r yes} else {set r no}; set r").1,
        "yes",
    );
    // tclsh: `2`
    assert_eq!(
        run("set c if; $c {0} then {set r 1} elseif {1} then {set r 2} else {set r 3}; set r").1,
        "2",
    );
    // Implicit else body (no `else` keyword).
    // tclsh: `imp`
    assert_eq!(run("set c if; $c 0 {set r t} {set r imp}; set r").1, "imp");
    // A false `if` with no else returns empty.
    // tclsh: `<>`
    assert_eq!(run("set c if; set r [$c 0 {set r t}]; subst <$r>").1, "<>");
}

/// Later conditions in an `if` chain are NOT evaluated once a branch matches
/// (their side effects are skipped) — `then_body` records the first true branch
/// but the chain keeps scanning without re-evaluating conditions.
#[test]
fn if_runtime_later_conditions_not_evaluated() {
    // The elseif condition has a side effect (`set hit 1`) that must not run.
    // tclsh: `0`
    assert_eq!(
        run("set c if; set hit 0; $c {1} {set r A} elseif {[set hit 1]} {set r B}; set hit").1,
        "0",
    );
}

/// The runtime `if` grammar errors: no expression, no script after a token, and
/// extra words after the else clause.
#[test]
fn if_runtime_grammar_errors() {
    // tclsh: `wrong # args: no expression after "if" argument`
    assert_eq!(
        run("set c if; catch {$c} m; set m").1,
        "wrong # args: no expression after \"if\" argument",
    );
    // tclsh: `wrong # args: no script following "1" argument`
    assert_eq!(
        run("set c if; catch {$c 1} m; set m").1,
        "wrong # args: no script following \"1\" argument",
    );
    // tclsh: `wrong # args: no script following "then" argument`
    assert_eq!(
        run("set c if; catch {$c 1 then} m; set m").1,
        "wrong # args: no script following \"then\" argument",
    );
    // tclsh: `wrong # args: no script following "else" argument`
    assert_eq!(
        run("set c if; catch {$c 1 then x else} m; set m").1,
        "wrong # args: no script following \"else\" argument",
    );
    // tclsh: `wrong # args: extra words after "else" clause in "if" command`
    assert_eq!(
        run("set c if; catch {$c 1 then x extra words here} m; set m").1,
        "wrong # args: extra words after \"else\" clause in \"if\" command",
    );
    // A no-expression error after an `elseif` reports the `elseif` clause.
    // tclsh: `wrong # args: no expression after "elseif" argument`
    assert_eq!(
        run("set c if; catch {$c 0 {x} elseif} m; set m").1,
        "wrong # args: no expression after \"elseif\" argument",
    );
}

/// A condition expression error in the runtime `if` propagates — a *syntax*
/// error from the parse, and a boolean-coercion error from a parsable condition.
#[test]
fn if_runtime_condition_error() {
    // `Tcl_IfObjCmd` runs the condition through `Tcl_ExprBooleanObj`, so it is
    // parsed as an expression first: an unquoted word is a bareword, never a
    // string to coerce (`tclCompExpr.c:766`; parseExpr-21.3).
    // tclsh: `invalid bareword "notbool"` …
    let (ok, msg, _) = run("set c if; $c {notbool} {set r 1}");
    assert!(!ok);
    assert_eq!(
        msg,
        "invalid bareword \"notbool\"\nin expression \"notbool\";\n\
         should be \"$notbool\" or \"{notbool}\" or \"notbool(...)\" or ..."
    );
    // Quoted, it *is* a string operand, and the boolean coercion is what fails
    // (expr-old-28.12: `if {"abc"} {}`).
    // tclsh: `expected boolean value but got "notbool"`
    let (ok, msg, _) = run("set c if; $c {\"notbool\"} {set r 1}");
    assert!(!ok);
    assert_eq!(msg, "expected boolean value but got \"notbool\"");
}

// while  (cmd_control.rs)

/// The runtime `while` fallback loops while the condition holds, then returns
/// empty.
#[test]
fn while_runtime_loops() {
    // tclsh: `3`
    assert_eq!(
        run("set c while; set i 0; $c {$i<3} {incr i}; set i").1,
        "3"
    );
}

/// `while` arity is exactly 2.
#[test]
fn while_runtime_arity() {
    // tclsh: `wrong # args: should be "while test command"`
    assert_eq!(
        run("set c while; catch {$c 1 2 3} m; set m").1,
        "wrong # args: should be \"while test command\"",
    );
}

/// `break`/`continue` inside the runtime `while` body control the loop.
#[test]
fn while_runtime_break_continue() {
    // continue skips the rest; break exits. Collect the even values <= 4.
    // tclsh: `0 2 4`
    assert_eq!(
        run(concat!(
            "set c while; set i -1; set r {}\n",
            "$c {[incr i]<10} { if {$i%2} continue; if {$i>4} break; lappend r $i }\n",
            "set r"
        ))
        .1,
        "0 2 4",
    );
}

/// A `return` out of the runtime `while` body propagates (the `_ => return c`
/// arm).
#[test]
fn while_runtime_return_propagates() {
    // tclsh: a proc whose while returns -> "early"
    assert_eq!(
        run("proc p {} { set c while; $c {1} { return early } }; p").1,
        "early",
    );
}

/// An error in the runtime `while` body adds the `("while" body line N)` frame
/// to `errorInfo` (the `append_body_frame` path).
#[test]
fn while_runtime_error_adds_body_frame() {
    // tclsh: errorInfo contains the `("while" body line 1)` frame.
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set c while; set i 0\n",
            "catch {$c {$i<3} {incr i; error boom}}\n",
            "string match {boom*while executing*\"error boom\"*(\"while\" body line 1)*} \
             $::errorInfo"
        ))
        .1,
        "1",
    );
}

/// A condition expression error in the runtime `while` propagates — the
/// condition is parsed as an expression, so an unquoted word is a bareword
/// (`tclCompExpr.c:766`), and only a quoted one reaches the boolean coercion.
#[test]
fn while_runtime_condition_error() {
    // tclsh: `invalid bareword "notbool"` …
    let (ok, msg, _) = run("set c while; $c {notbool} {set x 1}");
    assert!(!ok);
    assert_eq!(
        msg,
        "invalid bareword \"notbool\"\nin expression \"notbool\";\n\
         should be \"$notbool\" or \"{notbool}\" or \"notbool(...)\" or ..."
    );
    // tclsh: `expected boolean value but got "notbool"`
    let (ok, msg, _) = run("set c while; $c {\"notbool\"} {set x 1}");
    assert!(!ok);
    assert_eq!(msg, "expected boolean value but got \"notbool\"");
}

// for  (cmd_control.rs)

/// The runtime `for` fallback runs init once, then loops test/body/next.
#[test]
fn for_runtime_basic() {
    // tclsh stdout: "0\n1\n2\n"
    assert_eq!(
        run("set c for; $c {set i 0} {$i<3} {incr i} {puts $i}").2,
        "0\n1\n2\n",
    );
}

/// `for` arity is exactly 4.
#[test]
fn for_runtime_arity() {
    // tclsh: `wrong # args: should be "for start test next command"`
    assert_eq!(
        run("set c for; catch {$c 1 2 3} m; set m").1,
        "wrong # args: should be \"for start test next command\"",
    );
}

/// `continue` in the runtime `for` body still runs the `next` clause.
#[test]
fn for_runtime_continue_runs_next() {
    // tclsh: `0 1 3 4`  (i==2 is skipped from the result, but incr still runs)
    assert_eq!(
        run(concat!(
            "set c for; set r {}\n",
            "$c {set i 0} {$i<5} {incr i} {if {$i==2} {continue}; lappend r $i}\n",
            "set r"
        ))
        .1,
        "0 1 3 4",
    );
}

/// `break` in the runtime `for` body ends the loop.
#[test]
fn for_runtime_break_in_body() {
    // tclsh: `0 1 2`
    assert_eq!(
        run(concat!(
            "set c for; set r {}\n",
            "$c {set i 0} {1} {incr i} {if {$i>2} break; lappend r $i}\n",
            "set r"
        ))
        .1,
        "0 1 2",
    );
}

/// A `break` in the runtime `for` *next* clause ends the loop cleanly (C's
/// `Tcl_ForObjCmd` maps `TCL_BREAK` from the step to `TCL_OK`).
#[test]
fn for_runtime_break_in_next() {
    // The body runs for i=0,1,2; the next clause breaks when i==2.
    // tclsh: `0 1 2`
    assert_eq!(
        run(concat!(
            "set c for; set r {}\n",
            "$c {set i 0} {$i<5} {if {$i==2} break; incr i} {lappend r $i}\n",
            "set r"
        ))
        .1,
        "0 1 2",
    );
}

/// An error in the runtime `for` body adds the `("for" body line N)` frame.
#[test]
fn for_runtime_body_error_adds_frame() {
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set c for\n",
            "catch {$c {set i 0} {$i<3} {incr i} {error boom}}\n",
            "string match {boom*(\"for\" body line 1)*} $::errorInfo"
        ))
        .1,
        "1",
    );
}

/// An error in the runtime `for` init / next / condition clause propagates.
#[test]
fn for_runtime_clause_errors() {
    // init error propagates immediately.
    // tclsh: `initerr`
    let (ok, msg, _) = run("set c for; $c {error initerr} {1} {x} {y}");
    assert!(!ok);
    assert_eq!(msg, "initerr");
    // next-clause error propagates.
    // tclsh: `nexterr`
    let (ok, msg, _) = run("set c for; $c {set i 0} {$i<3} {error nexterr} {incr i}");
    assert!(!ok);
    assert_eq!(msg, "nexterr");
    // condition error propagates. The clause is an expression, so a bare `x` is
    // C's bareword syntax error (`tclCompExpr.c:766`), not a string to coerce.
    // tclsh: `invalid bareword "x"` …
    let (ok, msg, _) = run("set c for; $c {set i 0} {x} {incr i} {set z 1}");
    assert!(!ok);
    assert_eq!(
        msg,
        "invalid bareword \"x\"\nin expression \"x\";\n\
         should be \"$x\" or \"{x}\" or \"x(...)\" or ..."
    );
    // A parsable condition that is not a boolean still reports the coercion.
    // tclsh: `expected boolean value but got "x"`
    let (ok, msg, _) = run("set c for; $c {set i 0} {\"x\"} {incr i} {set z 1}");
    assert!(!ok);
    assert_eq!(msg, "expected boolean value but got \"x\"");
}

/// A `return` out of the runtime `for` body propagates.
#[test]
fn for_runtime_return_propagates() {
    // tclsh: `early`
    assert_eq!(
        run("proc p {} { set c for; $c {set i 0} {1} {incr i} { return early } }; p").1,
        "early",
    );
}

// foreach / lmap  (cmd_control.rs)

/// The runtime `foreach` fallback: single var, multiple vars per group, and
/// multiple groups (short groups pad with empty).
#[test]
fn foreach_runtime_variants() {
    // single var
    // tclsh stdout: "1\n2\n3\n"
    assert_eq!(run("set c foreach; $c x {1 2 3} {puts $x}").2, "1\n2\n3\n");
    // two vars per group consume the list two at a time
    // tclsh stdout: "1-2\n3-4\n"
    assert_eq!(
        run("set c foreach; $c {a b} {1 2 3 4} {puts \"$a-$b\"}").2,
        "1-2\n3-4\n",
    );
    // two groups, second shorter -> empty pad in the last iteration
    // tclsh stdout: "1a\n2b\n3\n"
    assert_eq!(
        run("set c foreach; $c x {1 2 3} y {a b} {puts \"$x$y\"}").2,
        "1a\n2b\n3\n",
    );
}

/// A **braced** list word is a literal in every direction.
/// `TclFindElement`'s brace semantics keep `$` and `[…]` inert both for the
/// word itself and for any braced element inside it, so the compiled
/// `foreach` header must push it verbatim. Pushing an ordinary literal
/// instead, with the VM's `subst_word` running the substitution at loop
/// entry, would raise `invalid command name "b"` for `foreach e {{a[b]c} x}`.
///
/// Every expectation below is byte-exact against real tclsh 8.6.16 and 9.0.4
/// (the answers are identical at both, the rule is unchanged across the
/// releases).
#[test]
fn braced_foreach_list_word_is_never_substituted() {
    // A braced *element* inside the braced list word.
    assert_eq!(run("foreach e {{a[b]c} x} { puts $e }").2, "a[b]c\nx\n");
    // A bare `[…]` directly in the braced list word is
    // equally inert — braces protect the whole word, not just its elements.
    assert_eq!(run("foreach e {a[b]c x} { puts $e }").2, "a[b]c\nx\n");
    // `$` and a literal backslash sequence likewise.
    assert_eq!(run("foreach e {{a$b c} x} { puts $e }").2, "a$b c\nx\n");
    // A *braced element* keeps its backslash literal…
    assert_eq!(run(r"foreach e {{a\nb} x} { puts $e }").2, "a\\nb\nx\n");
    // …while a bare element still takes `TclFindElement`'s backslash
    // substitution, which the verbatim push must not suppress.
    assert_eq!(run(r"foreach e {a\nb x} { puts $e }").2, "a\nb\nx\n");
    // Multiple variables per group, and `lmap`, take the same header path.
    assert_eq!(
        run("foreach {a b} {{p[q]r} 2 s 4} { puts \"$a=$b\" }").2,
        "p[q]r=2\ns=4\n",
    );
    assert_eq!(
        run("puts [lmap e {{a[b]c} x} { string toupper $e }]").2,
        "{A[B]C} X\n",
    );
    // Inside a proc body (the LVT path) as well as at top level.
    assert_eq!(
        run("proc f {} { foreach e {{a[b]c} x} { puts $e } }\nf").2,
        "a[b]c\nx\n",
    );
}

/// The other half of that contract: a list word that is *not* braced must
/// still substitute. Flipping the new guard on unconditionally would silence
/// the bug by breaking these, so they are asserted beside it.
#[test]
fn unbraced_foreach_list_word_still_substitutes() {
    // Quoted word: `$b` interpolates.
    assert_eq!(
        run("set b B\nforeach e \"a $b c\" { puts $e }").2,
        "a\nB\nc\n"
    );
    // Bare `$L`: the value is iterated, not the spelling.
    assert_eq!(run("set L \"p q\"\nforeach e $L { puts $e }").2, "p\nq\n");
    // A command substitution builds the list.
    assert_eq!(
        run("proc b {} { return B }\nforeach e [list x [b]] { puts $e }").2,
        "x\nB\n",
    );
    // Mixed iterators: the braced group stays literal, the quoted one does not.
    assert_eq!(
        run("set b B\nforeach i {{p[q]r}} j \"s $b\" { puts \"$i/$j\" }").2,
        "p[q]r/s\n/B\n",
    );
}

/// A whole-word array element is a dynamic list source, including when its
/// index contains substitutions.  The header must evaluate that word at loop
/// entry instead of iterating its source spelling.  These outputs match
/// Tcl 9.0.4.
#[test]
fn foreach_dynamic_array_element_list_source_matches_tcl9() {
    // The package.tcl shape that exposed #2194: the index is composed from
    // the current loop variable.
    assert_eq!(
        run("proc p {} {\n\
                 array set opts {-load {} -source foo}\n\
                 set out {}\n\
                 foreach key {load source} {\n\
                     foreach filespec $opts(-$key) {\n\
                         lappend out [list $key $filespec]\n\
                     }\n\
                 }\n\
                 return $out\n\
             }\n\
             p",)
        .1,
        "{source foo}",
    );

    // A dynamic array source also works in a nested loop.
    assert_eq!(
        run("array set a {x {one two} y {three}}\n\
             set out {}\n\
             foreach key {x y} {\n\
                 foreach item $a($key) { lappend out [list $key $item] }\n\
             }\n\
             set out",)
        .1,
        "{x one} {x two} {y three}",
    );

    // Braced list controls remain literal, even when the same spelling would
    // be a variable reference in an unbraced word.
    assert_eq!(
        run("set x {a $b [bad]}\n\
             set out {}\n\
             foreach item {$x} { lappend out $item }\n\
             set out",)
        .1,
        "{$x}",
    );

    // An index command runs once while resolving the list source.  This
    // guards the left-to-right substitution order in the canonical array
    // reference emitter.
    assert_eq!(
        run(
            "proc nextKey {name counterVar} { upvar 1 $counterVar n; incr n; return $name }\n\
             array set a {x {one two}}\n\
             set n 0\n\
             set out {}\n\
             foreach item $a([nextKey x n]) { lappend out $item }\n\
             list $n $out",
        )
        .1,
        "1 {one two}",
    );
}

/// A direct nested iterator routes the outer literal `foreach` through the
/// runtime command boundary. That gives the inner loop a fresh activation;
/// inlining both loops into one CFG would leave only the final outer item.
#[test]
fn nested_foreach_preserves_every_outer_iteration() {
    // tclsh 8.6 / 9.0: `a:HTTP TCP|b:HTTP TCP|c:HTTP TCP`
    assert_eq!(
        run("set result {}; \
             foreach outer {a b c} { \
                 foreach {key value} {profiles {HTTP TCP} steps ignored} { \
                     if {$key eq \"profiles\"} { lappend result \"$outer:$value\" } \
                 } \
             }; \
             join $result {|}",)
        .1,
        "a:HTTP TCP|b:HTTP TCP|c:HTTP TCP",
    );
}

/// `foreach`/`lmap` arity: name-stripped argv must be an odd count >= 3.
#[test]
fn foreach_lmap_runtime_arity() {
    // tclsh: `wrong # args: should be "foreach varList list ?varList list ...? command"`
    assert_eq!(
        run("set c foreach; catch {$c} m; set m").1,
        "wrong # args: should be \"foreach varList list ?varList list ...? command\"",
    );
    // even arg count
    assert_eq!(
        run("set c foreach; catch {$c a b c d} m; set m").1,
        "wrong # args: should be \"foreach varList list ?varList list ...? command\"",
    );
    // tclsh: `wrong # args: should be "lmap varList list ?varList list ...? command"`
    assert_eq!(
        run("set c lmap; catch {$c x y} m; set m").1,
        "wrong # args: should be \"lmap varList list ?varList list ...? command\"",
    );
}

/// An empty var-list for a group errors with the command name.
#[test]
fn foreach_lmap_runtime_empty_varlist() {
    // tclsh: `foreach varlist is empty`
    assert_eq!(
        run("set c foreach; catch {$c {} {1 2} {body}} m; set m").1,
        "foreach varlist is empty",
    );
    // tclsh: `lmap varlist is empty`
    assert_eq!(
        run("set c lmap; catch {$c {} {1 2} {body}} m; set m").1,
        "lmap varlist is empty",
    );
}

#[test]
fn lfilter_keeps_original_values_and_propagates_completions() {
    use tcl_dialect::TclVersion;

    let mut vm = Vm::new();
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    vm.set_runtime_version(TclVersion::V9_0);
    let unavailable = vm.eval_source("info commands lfilter").unwrap();
    assert!(unavailable.code.is_ok());
    assert_eq!(unavailable.result.to_str().as_ref(), "");

    vm.set_runtime_version(TclVersion::V9_1);
    for (script, expected) in [
        (
            "lfilter {x y} {a b c d} flag {ye no on} {set x changed; set flag}",
            "a {}",
        ),
        (
            "lfilter x {a b c d} {if {$x eq {b}} continue; if {$x eq {d}} break; set yes 2.5}",
            "a c",
        ),
        (
            "list [lfilter x {} {error unused}] [catch {lfilter x a {set x bad}} m o] $m [dict get $o -errorcode]",
            "{} 1 {expected boolean value but got \"bad\"} {TCL VALUE NUMBER}",
        ),
        (
            "proc f {} {lfilter x a {return original}; error unreachable}; f",
            "original",
        ),
        (
            "proc f {} {lfilter x {a b} {yield $x}}; list [coroutine c f] [c yes] [c no]",
            "a b a",
        ),
    ] {
        let completion = vm.eval_source(script).unwrap();
        assert!(
            completion.code.is_ok(),
            "{script}: {}",
            completion.result.to_str()
        );
        assert_eq!(completion.result.to_str().as_ref(), expected, "{script}");
    }
}

/// `lmap` collects each non-`continue` body result; `continue` skips collection;
/// `break` ends the loop.
#[test]
fn lmap_runtime_collects() {
    // tclsh: `2 4 6`
    assert_eq!(run("set c lmap; $c x {1 2 3} {expr {$x*2}}").1, "2 4 6");
    // continue skips the element.
    // tclsh: `2 6`
    assert_eq!(
        run("set c lmap; $c x {1 2 3} {if {$x==2} continue; expr {$x*2}}").1,
        "2 6",
    );
    // break ends collection early.
    // tclsh: `2 4`
    assert_eq!(
        run("set c lmap; $c x {1 2 3 4 5} {if {$x>2} break; expr {$x*2}}").1,
        "2 4",
    );
}

/// `break` in the runtime `foreach` body.
#[test]
fn foreach_runtime_break() {
    // tclsh: `1 2`
    assert_eq!(
        run("set c foreach; set r {}; $c x {1 2 3 4} {if {$x==3} break; lappend r $x}; set r").1,
        "1 2",
    );
}

/// A `return` out of the runtime `foreach` body propagates.
#[test]
fn foreach_runtime_return_propagates() {
    // tclsh: `early`
    assert_eq!(
        run("proc p {} { set c foreach; $c x {1 2} { return early } }; p").1,
        "early",
    );
}

/// An error in the runtime `foreach`/`lmap` body adds the body frame.
#[test]
fn foreach_runtime_body_error_adds_frame() {
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set c foreach\n",
            "catch {$c x {1 2 3} {error boom}}\n",
            "string match {boom*(\"foreach\" body line 1)*} $::errorInfo"
        ))
        .1,
        "1",
    );
}

/// The runtime loop must log its invoking command after the body frame even
/// when `error` supplies explicit errorInfo (Tcl 9.0.4).
#[test]
fn foreach_lmap_runtime_explicit_error_info_logs_invocation() {
    for name in ["foreach", "lmap"] {
        let script = format!("set c {name}; catch {{$c x 1 {{error direct EI}}}}; set ::errorInfo");
        let expected = format!(
            "EI\n    (\"{name}\" body line 1)\n    invoked from within\n\"$c x 1 {{error direct EI}}\""
        );
        assert_eq!(run(&script).1, expected, "{name}");
    }
}

#[test]
fn tailcalled_each_loop_retains_its_entered_error_invocation() {
    // Exact errorInfo from Tcl 9.0.4, including the tailcall's replacement
    // invocation rather than the removed procedure's source instruction.
    for name in ["foreach", "lmap"] {
        let source = format!(
            "proc p {{}} {{set c {name}; tailcall $c x 1 {{error direct EI}}}}; catch {{p}}; set ::errorInfo"
        );
        let expected = format!(
            "EI\n    (\"{name}\" body line 1)\n    invoked from within\n\"{name} x 1 {{error direct EI}}\"\n    invoked from within\n\"p\""
        );
        assert_eq!(run(&source).1, expected, "{name}");
    }
}

#[test]
fn foreach_in_package_ifneeded_logs_invocation_before_loader_frame() {
    assert_eq!(
        run(concat!(
            "package ifneeded badloop 1.0 {set c foreach; $c x 1 {error direct EI}}; ",
            "catch {package require badloop}; set ::errorInfo"
        ))
        .1,
        concat!(
            "EI\n    (\"foreach\" body line 1)\n    invoked from within\n",
            "\"$c x 1 {error direct EI}\"\n",
            "    (\"package ifneeded badloop 1.0\" script)\n",
            "    invoked from within\n\"package require badloop\""
        ),
    );
}

/// A malformed list as the value list errors (the `as_list` Err arm).
#[test]
fn foreach_runtime_bad_list_value() {
    // An unbalanced brace in the value list errors.
    // tclsh: `unmatched open brace in list`
    let (ok, msg, _) = run("set c foreach; $c x \"a b \\{\" {set z 1}");
    assert!(!ok);
    assert_eq!(msg, "unmatched open brace in list");
}

// switch  (cmd_switch.rs, runtime path via -glob/-regexp/-nocase/dynamic)

/// `-glob` matching with a `default` fall-through clause.
#[test]
fn switch_glob_with_default() {
    // tclsh: `glob-a`
    assert_eq!(
        run("switch -glob abc {a* {set r glob-a} b* {set r glob-b} default {set r none}}").1,
        "glob-a",
    );
    // no glob matches -> default runs.
    // tclsh: `none`
    assert_eq!(
        run("switch -glob zzz {a* {set r glob-a} b* {set r glob-b} default {set r none}}").1,
        "none",
    );
}

/// `-regexp` matching, including the `-` fall-through across pattern/body pairs
/// and a trailing `default`.
#[test]
fn switch_regexp_fallthrough_and_default() {
    // The first pattern's `-` body falls through to the next pattern's body.
    // tclsh: `matched`
    assert_eq!(
        run("switch -regexp -- abc123 {[a-z]+ - [0-9]+ {set r matched} default {set r none}}").1,
        "matched",
    );
}

/// `-nocase` exact matching, and combined with `-glob`.
#[test]
fn switch_nocase() {
    // tclsh: `yes`
    assert_eq!(
        run("switch -nocase ABC {abc {set r yes} default {set r no}}").1,
        "yes",
    );
    // -nocase combined with -glob.
    // tclsh: `hit`
    assert_eq!(
        run("switch -nocase -glob ABC {a*c {set r hit} default {set r no}}").1,
        "hit",
    );
}

/// `--` ends option processing so a value starting with `-` is treated as the
/// string, not an option.
#[test]
fn switch_double_dash() {
    // tclsh: `dashx`
    assert_eq!(
        run("switch -- -x {-x {set r dashx} default {set r d}}").1,
        "dashx",
    );
}

/// `-matchvar` captures the regexp match + submatches; `-indexvar` captures the
/// match index pairs (TIP #75). Both are written before the body runs.
#[test]
fn switch_matchvar_indexvar() {
    // -matchvar holds {whole sub1 sub2 ...}.
    // tclsh: `abcXYZ abc XYZ`
    assert_eq!(
        run("switch -regexp -matchvar mv -- abcXYZ {([a-z]+)([A-Z]+) {set mv}}").1,
        "abcXYZ abc XYZ",
    );
    // The matchvar is readable inside the body for indexing a submatch.
    // tclsh: `123`
    assert_eq!(
        run("switch -regexp -matchvar m -- foo123bar {([0-9]+) {lindex $m 1}}").1,
        "123",
    );
    // -indexvar holds the {start end} index pair of the whole match.
    // tclsh: `{2 3}`
    assert_eq!(
        run("switch -regexp -indexvar iv -- abcde {cd {set iv}}").1,
        "{2 3}",
    );
}

/// A multi-step `-` fall-through chain resolves to the next real body.
#[test]
fn switch_multi_dash_fallthrough() {
    // tclsh: `abc`
    assert_eq!(run("switch -glob a {a - b - c {set r abc}}").1, "abc");
}

/// The inline (non-brace-list) pattern/body form: pattern/body words given as
/// separate args rather than a single braced list.
#[test]
fn switch_inline_pairs_form() {
    // tclsh: `ia`
    assert_eq!(
        run("set s switch; $s -glob abc a* {set r ia} b* {set r ib}").1,
        "ia",
    );
}

/// No pattern matches and there is no `default`: `switch` returns empty.
#[test]
fn switch_no_match_returns_empty() {
    // tclsh: `<>`
    assert_eq!(
        run("set r [switch -glob nomatch {a* 1 b* 2}]; subst <$r>").1,
        "<>",
    );
}

/// `switch` options abbreviate like tclsh (`Tcl_GetIndexFromObj`, flags 0):
/// `-gl`/`-e`/`-noc` resolve to their options in both the direct form (the
/// compiler bails to the runtime for a non-exact option word) and the
/// runtime-dispatch form. Probed tclsh 8.6.14.
#[test]
fn switch_option_abbreviation() {
    // tclsh: `switch -gl -- abc {a* {concat ia}}` → `ia`.
    assert_eq!(run("switch -gl -- abc {a* {concat ia}}").1, "ia");
    // tclsh: `-e` → -exact, `-noc` → -nocase.
    assert_eq!(
        run("set s switch; $s -e -- b {a {concat A} b {concat B}}").1,
        "B",
    );
    assert_eq!(
        run("set s switch; $s -noc -- ABC {abc {concat nc}}").1,
        "nc"
    );
}

/// `switch` error paths: bad option, empty body list, odd pattern/body count
/// (both brace-list and inline), a trailing `-` with nothing to fall to, and the
/// misplaced-comment heuristic.
#[test]
fn switch_error_paths() {
    // bad option
    // tclsh: `bad option "-badopt": must be -exact, -glob, -indexvar, -matchvar, -nocase, -regexp, or --`
    assert_eq!(
        run("set s switch; catch {$s -badopt x {a 1}} m; set m").1,
        "bad option \"-badopt\": must be -exact, -glob, -indexvar, -matchvar, \
         -nocase, -regexp, or --",
    );
    // ambiguous option: a lone `-` prefixes every table entry.
    // tclsh: `ambiguous option "-": must be -exact, -glob, -indexvar, -matchvar, -nocase, -regexp, or --`
    assert_eq!(
        run("set s switch; catch {$s - x {a 1}} m; set m").1,
        "ambiguous option \"-\": must be -exact, -glob, -indexvar, -matchvar, \
         -nocase, -regexp, or --",
    );
    // empty body list
    // tclsh: `wrong # args: should be "switch ?-option ...? string {?pattern body ...? ?default body?}"`
    assert_eq!(
        run("set s switch; catch {$s -glob x {}} m; set m").1,
        "wrong # args: should be \"switch ?-option ...? string \
         {?pattern body ...? ?default body?}\"",
    );
    // odd pattern/body count in the brace-list form
    // tclsh: `extra switch pattern with no body`
    assert_eq!(
        run("set s switch; catch {$s -glob x {a 1 b}} m; set m").1,
        "extra switch pattern with no body",
    );
    // odd pattern/body count in the inline form
    assert_eq!(
        run("set s switch; catch {$s -glob x a 1 b} m; set m").1,
        "extra switch pattern with no body",
    );
    // trailing `-` body with nothing to fall through to
    // tclsh: `no body specified for pattern "c"`
    assert_eq!(
        run("set s switch; catch {$s -glob x {a 1 b 2 c -}} m; set m").1,
        "no body specified for pattern \"c\"",
    );
    // misplaced-comment heuristic: odd count whose first pattern begins with `#`.
    // tclsh: `extra switch pattern with no body, this may be due to a comment ...`
    assert_eq!(
        run("set s switch; catch {$s -glob x {# 1 2}} m; set m").1,
        "extra switch pattern with no body, this may be due to a comment \
         incorrectly placed outside of a switch body - see the \"switch\" \
         documentation",
    );
}

/// A `switch` body that is `return`/`break` propagates that code.
#[test]
fn switch_body_control_propagates() {
    // a return inside a switch body inside a proc returns from the proc.
    // tclsh: `fromswitch`
    assert_eq!(
        run("proc p {} { switch -glob abc {a* { return fromswitch }} }; p").1,
        "fromswitch",
    );
    // a break inside a switch body inside a loop breaks the loop.
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set c foreach; set n 0\n",
            "$c x {1 2 3} { switch -glob $x {1 {incr n} * {break}} }\n",
            "set n"
        ))
        .1,
        "1",
    );
}

// try / throw — additional error-path coverage  (cmd_try.rs)

/// A hard *parse* error in a `try` body (not just a runtime error) is mapped to
/// an error completion that a handler can catch — the `eval_body` `Err(e)` arm.
#[test]
fn try_body_parse_error_is_catchable() {
    // `set "x"yyy` is a hard parse error (text after a close-quote); the
    // `on error` handler runs.
    // tclsh: result "h" (the handler ran)
    assert_eq!(
        run("set t try; $t { set \"x\"yyy 1 } on error {} { set r h }").1,
        "h",
    );
}

/// A handler's variable bind that *fails* (here: binding into a constant, a Tcl
/// 9 feature the VM targets) becomes the handler outcome (skipping the body) and
/// chains the body's exception via `-during` (C's `handlerFailed`).
#[test]
fn try_handler_var_bind_failure_chains_during() {
    // Binding the result var into a constant `c` fails.
    // tclsh 9.0: `can't set "c": variable is a constant`
    let (ok, msg, _) = run("const c 1; set t try; $t { error body } on error {c} { set r ran }");
    assert!(!ok);
    assert_eq!(msg, "can't set \"c\": variable is a constant");
    // The bind failure chains the body's exception as `-during` (-code 1).
    // tclsh 9.0: `1`
    assert_eq!(
        run(concat!(
            "const c 1; set t try\n",
            "catch {$t { error body } on error {c} { set r ran }} m o\n",
            "dict get [dict get $o -during] -code"
        ))
        .1,
        "1",
    );
}

/// `add_during` REPLACES an existing `-during` rather than duplicating it: a
/// handler throws (chaining the body as `-during`), then a `finally` throws,
/// whose `add_during` over the same options must overwrite the link. The
/// surviving `-during` still resolves to the body's `-code` (1).
#[test]
fn try_add_during_replaces_existing() {
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set t try\n",
            "catch {$t { error body } on error {} { error handler } finally { error fin }} m o\n",
            "dict get [dict get $o -during] -code"
        ))
        .1,
        "1",
    );
}

/// `exit` inside a `try` body is not catchable (C's `Tcl_Exit`): the unwind
/// propagates *without* running any handler or the `finally` clause.
#[test]
fn try_exit_skips_handlers_and_finally() {
    // The finally must NOT run (no "FIN" on stdout) and an on-error handler must
    // not catch the exit. (tclsh actually terminates the process here with the
    // exit code; the VM models the unwind, but the observable — finally skipped —
    // matches.)
    let (ok, _msg, out) =
        run("set t try; $t { exit 3 } on error {} { set r h } finally { puts FIN }");
    assert!(!ok, "exit should propagate as a non-ok completion");
    assert_eq!(
        out, "",
        "neither the handler nor finally should run on exit"
    );
}

/// `throw` whose `type` is not a well-formed list errors (the `ty.as_list()` Err
/// arm in `cmd_throw`).
#[test]
fn throw_bad_type_list() {
    // An unbalanced brace makes the type an invalid list.
    // tclsh: `unmatched open brace in list`
    let (ok, msg, _) = run("set th throw; $th \"a \\{ b\" msg");
    assert!(!ok);
    assert_eq!(msg, "unmatched open brace in list");
}

// cmd_control.rs / cmd_switch.rs — additional error-path coverage

/// A `foreach`/`lmap` loop-variable write that fails propagates the set error
/// (the `set_var` Err arm in `each_loop`). Binding the loop var to a constant
/// (Tcl 9) fails.
#[test]
fn foreach_runtime_var_write_failure() {
    // tclsh 9.0: `can't set "c": variable is a constant`
    let (ok, msg, _) = run("const c 1; set f foreach; $f c {1 2 3} {set z 1}");
    assert!(!ok);
    assert_eq!(msg, "can't set \"c\": variable is a constant");
}

/// A malformed list as a `foreach` var-list errors (the `pair[0].as_list()` Err
/// arm in `each_loop`).
#[test]
fn foreach_runtime_bad_varlist_list() {
    // An unbalanced brace makes the var-list an invalid list.
    // tclsh: `unmatched open brace in list`
    let (ok, msg, _) = run("set f foreach; $f \"a \\{\" {1 2} {set z 1}");
    assert!(!ok);
    assert_eq!(msg, "unmatched open brace in list");
}

/// A malformed brace-list body errors (the `rest[0].as_list()` Err arm in
/// `cmd_switch`).
#[test]
fn switch_runtime_bad_body_list() {
    // An unbalanced brace in the body list.
    // tclsh: `unmatched open brace in list`
    let (ok, msg, _) = run("set s switch; $s -glob x \"a 1 \\{\"");
    assert!(!ok);
    assert_eq!(msg, "unmatched open brace in list");
}

/// A `-regexp` switch whose pattern does not compile errors (the
/// `core_switch::select` Err arm in `cmd_switch`). The VM targets the Tcl 9.0
/// wording (8.6 phrases it differently).
#[test]
fn switch_runtime_bad_regexp() {
    // tclsh 9.0: `cannot compile regular expression pattern: invalid quantifier operand`
    // (tclsh 8.6: `couldn't compile regular expression pattern: quantifier operand invalid`)
    let (ok, msg, _) = run("set s switch; $s -regexp -- abc {* {set z 1}}");
    assert!(!ok);
    assert_eq!(
        msg,
        "cannot compile regular expression pattern: invalid quantifier operand",
    );
}

/// A `-matchvar`/`-indexvar` write that fails propagates the set error (the
/// `set_var` Err arm in `cmd_switch`). Writing into a constant (Tcl 9) fails.
#[test]
fn switch_runtime_matchvar_write_failure() {
    // tclsh 9.0: `can't set "c": variable is a constant`
    let (ok, msg, _) =
        run("const c 1; set s switch; $s -regexp -matchvar c -- abc {a.. {set z 1}}");
    assert!(!ok);
    assert_eq!(msg, "can't set \"c\": variable is a constant");
}

/// A hard *parse* error in the chosen `switch` body is mapped to an error (the
/// `eval_source` Err arm in `cmd_switch`).
#[test]
fn switch_runtime_body_parse_error() {
    // tclsh: `extra characters after close-quote`
    let (ok, msg, _) = run("set s switch; $s -glob abc {a* {set \"q\"zzz 1}}");
    assert!(!ok);
    assert_eq!(msg, "extra characters after close-quote");
}

/// `add_during` REPLACES (does not duplicate) a `-during` key that is already
/// present in the options dict it is given. Three nested `try`s: the outer body
/// errors; the outer handler runs a nested `try` whose own handler throws
/// (yielding an error that already carries `-during`); chaining that as the
/// outer outcome's `-during` must overwrite the inner link in place. The
/// surviving `-during` still resolves to the body's `-code` (1).
#[test]
fn try_add_during_replaces_in_nested_chain() {
    // tclsh: `1`
    assert_eq!(
        run(concat!(
            "set t try\n",
            "catch {$t { error obody } on error {} \
                 { $t { error ibody } on error {} { error ihandler } }} m o\n",
            "dict get [dict get $o -during] -code"
        ))
        .1,
        "1",
    );
}

/// A hard *parse* error in a runtime control-flow body is mapped to an error
/// (the `eval_body` `Err(e)` arm in `cmd_control.rs`), uniformly across
/// `if`/`while`/`for`/`foreach`.
#[test]
fn control_runtime_body_parse_errors() {
    // `set "q"zzz` is a hard parse error (text after a close-quote).
    // tclsh: `extra characters after close-quote`
    let m = "extra characters after close-quote";
    assert_eq!(
        run("set c while; set i 0; $c {[incr i]<2} {set \"q\"zzz 1}").1,
        m,
    );
    assert_eq!(
        run("set c for; $c {set i 0} {$i<2} {incr i} {set \"q\"zzz 1}").1,
        m,
    );
    assert_eq!(run("set c foreach; $c x {1} {set \"q\"zzz 1}").1, m);
    assert_eq!(run("set c if; $c 1 {set \"q\"zzz 1}").1, m);
}

/// A hard *parse* error in a runtime control-flow condition is mapped to an
/// error (the `cond_bool` → `eval_expr` `Err(e)` arm in `cmd_control.rs`). The
/// VM surfaces the bare parse message (its `cond_bool` forwards `e.message`); C
/// Tcl additionally appends an `in expression "..."` context line, so we assert
/// the leading message only.
#[test]
fn control_runtime_condition_parse_error() {
    // tclsh leading line: `extra characters after close-quote`
    let (ok, msg, _) = run("set c while; $c {[set \"q\"zzz 1]} {set z 1}");
    assert!(!ok);
    assert!(
        msg.starts_with("extra characters after close-quote"),
        "got: {msg}",
    );
}

// The VM must not diverge from tclsh on the following, each asserting the
// correct tclsh behaviour.

/// `Vm::set_var`, via `cmd_try`'s `bind_handler_vars`: binding a
/// `try` handler's result/options variable into an *array element whose base is
/// a scalar* (`x(y)` while `x` is a scalar) should fail with
/// `can't set "x(y)": variable isn't array` (C's `handlerFailed` → the bind
/// error becomes the handler outcome, skipping the body). The `set` *command*
/// already enforces this (a bare `set x(y) 5` errors correctly — verified), but
/// the internal `Vm::set_var` that `bind_handler_vars` calls does not, so the
/// bind silently succeeds and the handler body runs.
///
/// tclsh 8.6/9.0:  result is the error `can't set "x(y)": variable isn't array`.
///
/// Fixed: `bind_handler_vars` now writes through `Vm::var_set`, which resolves
/// `x(y)` to the array element and fails on a scalar base (guards regression).
#[test]
fn try_handler_var_bind_array_on_scalar_should_fail() {
    let (ok, msg, _) = run("set t try; set x 1; $t { error e } on error {x(y)} { set r ran }");
    assert!(
        !ok,
        "binding handler result into x(y) while x is scalar should fail, got ok with: {msg}",
    );
    assert_eq!(msg, "can't set \"x(y)\": variable isn't array");
}

// Native-stack safety: the runtime `if`/`while`/`for` fallback
// (this file) recurses on the host stack via `Vm::eval_source` when driven
// through a computed command name (`set c if; $c ...`, defeating the
// compiled fast path — see this file's module doc comment). Confirmed
// empirically: before `NATIVE_EVAL_SOURCE_DEPTH_LIMIT`, this reliably
// overflowed the stack (SIGABRT) between depth 50 and 60 on a 2 MiB thread.

/// Deep dynamic-dispatch `if` nesting returns a catchable error instead of
/// crashing the process. 100 is comfortably past both the measured 50-60
/// crash range and `NATIVE_EVAL_SOURCE_DEPTH_LIMIT` (16).
#[test]
fn deeply_nested_dynamic_if_errors_instead_of_crashing() {
    const DEPTH: usize = 100;
    let mut src = "set c if\n".to_owned();
    for _ in 0..DEPTH {
        src.push_str("$c {1} {\n");
    }
    src.push_str("set done 1\n");
    for _ in 0..DEPTH {
        src.push_str("}\n");
    }
    let (ok, result, _) = run(&src);
    assert!(!ok, "expected a catchable error, got ok with: {result}");
    assert_eq!(result, "too many nested evaluations (infinite loop?)");
}

/// A shallow dynamic-dispatch `if` (well under the safety net) still runs
/// normally — the safety net must not fire on realistic nesting depths.
#[test]
fn shallow_dynamic_if_still_runs() {
    assert_eq!(run("set c if\n$c {1} {\n    set done 1\n}\n").1, "1");
}

/// `CONTROL_FALLBACK_DEPTH_LIMIT` is scoped to `cmd_control.rs`'s runtime
/// fallback specifically (see that constant's doc comment) — ordinary
/// nested `[…]` command substitution, unrelated to this file's fallback
/// commands, must not be affected by it. Capping `Vm::eval_source` itself
/// (the shared mechanism command substitution also uses) would break exactly
/// this: 45 real nested substitutions is far more than any realistic iRule
/// needs, comfortably past what a low, uniform cap would allow, and
/// nowhere near where pure substitution recursion actually becomes
/// dangerous (empirically safe to at least depth 1000 on a 2 MiB thread).
#[test]
fn deeply_nested_command_substitution_is_unaffected() {
    const DEPTH: usize = 45;
    let mut src = String::new();
    for _ in 0..DEPTH {
        src.push_str("[subst {");
    }
    src.push('1');
    for _ in 0..DEPTH {
        src.push_str("}]");
    }
    assert_eq!(run(&format!("set x {src}\n")).1, "1");
}

/// A deferred parse error names the command that failed to parse, the way an
/// ordinary runtime error in the same position does.
///
/// C compiles the failure through `Tcl_LogCommandInfo`, so `-errorinfo`
/// carries a `while executing` / `"<command>"` pair. `tclvm` raised the bare
/// message (#2172).
#[test]
fn a_deferred_parse_error_names_the_malformed_command() {
    // tclsh 8.6.18 / 9.0.4, identical.
    assert_eq!(
        run("set c catch; $c {set a 1; set x \"} m o; dict get $o -errorinfo").1,
        "missing \"\n    while executing\n\"set x \"\"",
    );
}

/// The quoted text stops at the character that opened the unterminated
/// construct, not at the end of the source.
///
/// C slices `source[commandStart ..= parsePtr->term]`, and for an unterminated
/// quote `ParseQuotedString` sets `term` to the opening `"` itself — so the
/// `abc\ndef` after it is not quoted. Reading the whole remainder instead (the
/// obvious implementation, and what #2172 first proposed) is wrong for every
/// row here but the first.
#[test]
fn the_named_command_stops_at_the_unterminated_delimiter() {
    // All five verified against tclsh 8.6.18 and 9.0.4, which agree.
    //
    // The body is passed braced where it is brace-balanced and quoted where it
    // is not — an unbalanced `{` cannot survive a braced wrapper, which is the
    // same reason C never sees that command as a word either.
    let cases = [
        // Construct opens last and nothing follows: whole remainder is right.
        (
            "set c catch; $c {set a 1; set x \"} m o; dict get $o -errorinfo",
            "missing \"",
            "set x \"",
        ),
        // Text after the opening quote is *not* quoted.
        (
            "set c catch; $c \"set a 1\\nset x \\\"abc\\ndef\" m o; dict get $o -errorinfo",
            "missing \"",
            "set x \"",
        ),
        // Same for a bracket, whose body would otherwise be included.
        (
            "set c catch; $c {set a 1; set x [foo bar} m o; dict get $o -errorinfo",
            "missing close-bracket",
            "set x [",
        ),
        // And a brace.
        (
            "set c catch; $c \"set a 1\\nset x {abc def\" m o; dict get $o -errorinfo",
            "missing close-brace",
            "set x {",
        ),
        // Reported in place rather than at an opener: the term is the
        // offending byte, and the frame stops there.
        (
            "set c catch; $c {set a 1; set x {a}b tail} m o; dict get $o -errorinfo",
            "extra characters after close-brace",
            "set x {a}b",
        ),
        // An earlier *complete* quoted word survives verbatim: the cut is at
        // the delimiter that failed, not the first one seen.
        (
            "set c catch; $c {set a 1; set x \"a\" y \"} m o; dict get $o -errorinfo",
            "missing \"",
            "set x \"a\" y \"",
        ),
    ];
    for (script, message, named) in cases {
        assert_eq!(
            run(script).1,
            format!("{message}\n    while executing\n\"{named}\""),
            "script: {script:?}",
        );
    }
}

/// A failure nested inside a `[…]` or an array index is named through its
/// own delimiter, as C's `parsePtr->term` is the innermost construct that
/// failed, not the bracket around it.
#[test]
fn a_nested_failure_is_named_through_its_own_delimiter() {
    // tclsh 8.6.18, 9.0.5 and 9.1.0, identical. Bodies with an unbalanced
    // `{` are quoted, as no braced word could hold them.
    for (body, message, named) in [
        (
            "{set a 1; set x [list \"oops]}",
            "missing \"",
            "set x [list \"",
        ),
        (
            "\"set a 1; set x \\[list \\[list {a\\]\\]\"",
            "missing close-brace",
            "set x [list [list {",
        ),
        (
            "{set a 1; set x $a([set q \"x)}",
            "missing \"",
            "set x $a([set q \"",
        ),
        (
            "\"set a 1; set x \\[list \\${ab\\]\"",
            "missing close-brace for variable name",
            "set x [list ${",
        ),
    ] {
        let script = format!("set c catch; $c {body} m o; dict get $o -errorinfo");
        assert_eq!(
            run(&script).1,
            format!("{message}\n    while executing\n\"{named}\""),
            "script: {script:?}",
        );
    }
}

/// A straight-line `catch` body compiles into the enclosing procedure rather
/// than being dispatched whole (#2207), so its variables are real locals.
///
/// Verified against tclsh 9.0.4: `proc f {} { catch {set x 42}; return $x }`
/// is `42` on both, and the disassembly agrees instruction for instruction —
/// `beginCatch4`, `loadScalar1`, `storeScalar1`, where before the whole body
/// was one `invokeStk1` and `x` never reached the local table.
#[test]
fn a_catch_body_write_is_visible_after_the_catch() {
    assert_eq!(run("proc f {} { catch {set x 42}; return $x }; f").1, "42");
    assert_eq!(run("proc g {} { catch {incr n 2}; return $n }; g").1, "2");
    assert_eq!(
        run("proc h {} { set n 5; catch {incr n 2}; return $n }; h").1,
        "7"
    );
}

/// The body still runs inside the exception range: a failure is caught, and
/// nothing the body did not reach is defined.
#[test]
fn an_inlined_catch_still_catches() {
    assert_eq!(run("proc f {} { catch {error boom} }; f").1, "1");
    assert_eq!(
        run("proc f {} { catch {error boom} m; return $m }; f").1,
        "boom"
    );
    assert_eq!(
        run("proc f {} { catch {expr {1/0}} m; return $m }; f").1,
        "divide by zero"
    );
    // The write never happened, so the name is not defined.
    assert_eq!(
        run("proc f {} { catch {error a}; return [info exists q] }; f").1,
        "0"
    );
}

/// `catch`'s own value is its return code, in every position.
#[test]
fn catch_returns_its_code_wherever_it_sits() {
    assert_eq!(run("proc f {} { catch {set q 1} }; f").1, "0");
    assert_eq!(run("proc f {} { catch {set q 1}; set z 2 }; f").1, "2");
    assert_eq!(
        run("proc f {} { set rc [catch {error x}]; return $rc }; f").1,
        "1"
    );
    assert_eq!(
        run("proc f {} { catch {return 42} m; return \"caught:$m\" }; f").1,
        "caught:42"
    );
}

/// A `catch` outside a procedure keeps the dispatched form, as C does: there
/// is no local variable table to hold the result variable's slot, and tclsh
/// compiles a top-level `catch {set a 1} m o` to a plain `invokeStk`.
#[test]
fn a_top_level_catch_is_not_inlined() {
    assert_eq!(run("catch {set a 1} m o; set m").1, "1");
    assert_eq!(run("catch {error boom} m; set m").1, "boom");
}

/// `info exists` in statement position compiles inline in a procedure, so the
/// name it tests becomes a compiled local (#2207).
///
/// tclsh 9.0.4 emits `existScalar %v0` for a bare `info exists pub` in a
/// procedure, against our previous `invokeStk1`.
#[test]
fn statement_position_info_exists_answers_like_tclsh() {
    assert_eq!(run("proc f {} { info exists pub }; f").1, "0");
    assert_eq!(run("proc f {} { set pub 1; info exists pub }; f").1, "1");
    // Not the last statement: the value is discarded, the next one stands.
    assert_eq!(
        run("proc f {} { set pub 1; info exists pub; return done }; f").1,
        "done"
    );
}

/// A name the inline form cannot address keeps the dispatched path: outside a
/// procedure there is no slot, and a qualified name is not a frame local.
#[test]
fn info_exists_without_a_slot_stays_dispatched() {
    assert_eq!(run("info exists nope; set x 1").1, "1");
    assert_eq!(run("set ::gv 1; proc f {} { info exists ::gv }; f").1, "1");
    // A braced name resolves once and is not substituted again.
    assert_eq!(
        run("set {{zz}} V\nputs [info exists {{zz}}]:[set {{zz}}]\n").1,
        ""
    );
}

/// Only the last statement of a `catch` body is its result; the earlier ones
/// are discarded as ordinary script execution discards them.
///
/// Without that, `catch {set x 1; set y 2}` leaves `1` beneath the result and
/// a loop around it grows the operand stack without bound. The bytecode is
/// byte-identical to tclsh 9.0.4, which pops after each non-final command.
#[test]
fn a_multi_command_catch_body_discards_all_but_its_last_result() {
    assert_eq!(
        run("proc f {} { catch {set x 1; set y 2} m; return \"$m $x $y\" }; f").1,
        "2 1 2"
    );
    assert_eq!(
        run("proc f {} { catch {set x 1; set y 2; set z 3} m; return $m }; f").1,
        "3"
    );
    // Repeated execution must not accumulate stack.
    assert_eq!(
        run("proc f {} { for {set i 0} {$i < 2000} {incr i} { catch {set x 1; set y 2} }; return ok }; f").1,
        "ok"
    );
}

/// A destination word that is not a literal scalar local keeps the dispatched
/// path, because lowering has already normalised it: `$dst` arrives as `dst`
/// and `a(key)` as `a`, so the inline store would write the wrong variable.
#[test]
fn catch_destinations_that_need_resolving_are_not_inlined() {
    assert_eq!(
        run("proc f {} { set dst m; catch {set x ok} $dst; return \"[info exists m] $dst\" }; f").1,
        "1 m"
    );
    // `catch script ?result? ?options?` and no more — C raises this before
    // running the body, so the body must not run.
    let (ok, result, _) = run("proc f {} { catch {set ran 1} r o extra }; f");
    assert!(!ok, "over-arity catch must fail, got {result}");
    assert!(
        result.contains("wrong # args"),
        "and fail the way C does: {result}"
    );
}

/// A braced `return` value is literal text: `return {[id 9]}` returns the six
/// characters `[id 9]` and runs nothing.
///
/// `Terminator::Return` carries `braced`, but both bytecode emitters read only
/// the flattened `value`, whose braces are already stripped — so a proc-body
/// return treated `{[id 9]}` as the whole-word substitution `[id 9]` and
/// inlined the call, and any other braced value went through interpolation.
/// tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1b0 all return the literal; tclvm
/// ran `id` at every `--tcl-version` (#2228).
#[test]
fn a_braced_return_value_runs_no_substitution() {
    for (why, src, want) in [
        (
            "a whole-word bracket pair",
            "proc id {v} {return RAN}; proc m {} {return {[id 9]}}; m",
            "[id 9]",
        ),
        (
            "brackets inside a longer braced word",
            "proc id {v} {return RAN}; proc m {} {return {a [id 9] b}}; m",
            "a [id 9] b",
        ),
        (
            "a return that is not the proc's only command",
            "proc id {v} {return RAN}; proc m {} {set z 1; return {[id 9]}}; m",
            "[id 9]",
        ),
        (
            "a return inside a branch",
            "proc id {v} {return RAN}; proc m {} {if {1} {return {[id 9]}}}; m",
            "[id 9]",
        ),
        (
            "a variable reference",
            "set x GLOBAL; proc m {} {return {$x}}; m",
            "$x",
        ),
    ] {
        assert_eq!(run(src).1, want, "{why}");
    }

    // Precision: an unbraced return still substitutes.
    assert_eq!(
        run("proc id {v} {return RAN}; proc m {} {return [id 9]}; m").1,
        "RAN"
    );
}

#[test]
fn timer_shares_the_after_queue_on_tcl_91() {
    use tcl_dialect::TclVersion;

    let mut vm = Vm::new();
    vm.set_compiler(Box::new(BytecodeCompileService::default()));
    vm.set_runtime_version(TclVersion::V9_0);
    assert_eq!(
        vm.eval_source("info commands timer")
            .unwrap()
            .result
            .to_str()
            .as_ref(),
        ""
    );

    vm.set_runtime_version(TclVersion::V9_1);
    let script = r"
        set ordered {}
        set wall [timer at 1 us {lappend ordered wall}]
        set mono [timer in 0 micro {lappend ordered monotonic}]
        set idle [after idle {lappend ordered idle}]
        set discard [timer idle {error cancelled}]
        after cancel $discard
        set discard [after idle {error cancelled}]
        timer cancel $discard
        set before [list [lindex [timer info $idle] 1] [lindex [after info $mono] 1] \
            [lrange [timer info $wall] 1 end] [llength [timer info]]]
        timer sleep for 1 ms
        set slept $ordered
        proc pump {} {update}
        pump
        list $before $slept $ordered [timer info]
    ";
    let result = vm.eval_source(script).unwrap();
    assert!(result.code.is_ok(), "{}", result.result.to_str());
    assert_eq!(
        result.result.to_str().as_ref(),
        "{idle timer {wallclock 1} 3} {} {monotonic wall idle} {}"
    );

    let result = vm
        .eval_source("timer sleep until 1; timer in 1 ms {set timed yes}; vwait timed; set timed")
        .unwrap();
    assert!(result.code.is_ok(), "{}", result.result.to_str());
    assert_eq!(result.result.to_str().as_ref(), "yes");
    for (script, expected) in [
        (
            "catch {timer in 1 m {}} m o; dict get $o -errorcode",
            "TCL LOOKUP INDEX unit m",
        ),
        (
            "catch {timer sleep f 0} m o; dict get $o -errorcode",
            "TCL LOOKUP INDEX option f",
        ),
        (
            "catch {timer in 9223372036854775807 us {}} m o; dict get $o -errorcode",
            "TCL TIME OVERFLOW",
        ),
        (
            "catch {timer info after#999} m o; dict get $o -errorcode",
            "TCL LOOKUP EVENT after#999",
        ),
    ] {
        let result = vm.eval_source(script).unwrap();
        assert!(result.code.is_ok(), "{}", result.result.to_str());
        assert_eq!(result.result.to_str().as_ref(), expected);
    }
}

/// Bare and quoted return words decode once, including top-level return.
#[test]
fn return_decodes_word_escapes_once() {
    let (ok, result, stdout) = run(r#"proc octal {} {return \101}
proc hex {} {return \x41}
proc prefixed {} {return a\101}
proc nested {} {if 1 {return \101}}
proc quoted {} {return "\101"}
proc newline {} {return \n}
proc braced {} {return {\101}}
proc mixed {} {set x B; return "\101$x"}
proc escaped_backslash {} {return "\\101"}
proc danger {} {error miscompiled}
proc inserted_bracket {} {return "\133danger\135"}
proc inserted_variable {} {return "\044\173value\175"}
proc live {} {return [list A B]}
puts [list [octal] [hex] [quoted] [string length [newline]] [braced] [mixed] [escaped_backslash] [inserted_bracket] [inserted_variable] [live]]
puts [list [prefixed] [nested]]
puts [list [catch {return \101} result] $result]
proc surrogate {} {return "\uD800"}
scan [surrogate] %c point
proc numeric {} {return [expr {6 * 7}]}
proc options {} {return -code ok "\101"}
puts [list [string length [surrogate]] $point [numeric] [options]]
"#);
    assert!(ok, "{result}");
    assert_eq!(
        stdout,
        r"A A A 1 {\101} AB {\101} {[danger]} {${value}} {A B}
aA A
2 A
1 55296 42 A
"
    );
}

#[test]
fn try_validates_handler_variable_lists_before_body_in_both_compiler_paths() {
    const SCRIPT: &str = r#"
set variables "message \{options"
proc run {variables} {
    set ::visited no
    set status [catch {
        try {set ::visited yes; error boom} on error $variables {return $message}
    } result]
    return [list $status $result $::visited]
}
puts [run $variables]
puts [run {message options}]
set side no
set vars "message \{options"
set rc [catch {try {set side yes; error boom} on error $vars {set ::selected yes}} result options]
puts [list malformed_on $rc $result $side [info exists selected] [dict get $options -errorcode]]
set side no
set rc [catch {try {set side yes; set side} on error $vars {set ::selected yes}} result]
puts [list malformed_unselected $rc $result $side [info exists selected]]
set side no
set fin no
set rc [catch {try {set side yes; error boom {} {MY ERR}} trap {MY ERR} $vars {set ::selected yes} finally {set ::fin yes}} result]
puts [list malformed_trap $rc $result $side [info exists selected] $fin]
set side no
set fin no
set rc [catch {try {set side yes; error boom {} {MY ERR}} trap {MY ERR} {message options extra} {list $message [info exists extra]} finally {set ::fin yes}} result]
puts [list trap_finally_control $rc $result $side [info exists extra] $fin]
set side no
set rc [catch {try {set side yes; error boom} on error {message options extra} {list $message [info exists extra]}} result]
puts [list over_two_control $rc $result $side [info exists extra]]
set side no
set rc [catch {try {set side yes; error boom} on error "message \{options" {set ::selected yes}} result]
puts [list malformed_literal $rc $result $side [info exists selected]]
"#;
    const EXPECTED: &str = "1 {unmatched open brace in list} no\n2 boom yes\nmalformed_on 1 {unmatched open brace in list} no 0 {TCL VALUE LIST BRACE}\nmalformed_unselected 1 {unmatched open brace in list} no 0\nmalformed_trap 1 {unmatched open brace in list} no 0 no\ntrap_finally_control 0 {boom 0} yes 0 yes\nover_two_control 0 {boom 0} yes 0\nmalformed_literal 1 {unmatched open brace in list} no 0\n";
    for (name, execute) in [
        (
            "bytecode compiler",
            run as fn(&str) -> (bool, String, String),
        ),
        ("plain runtime compiler", run_with_plain_runtime_compiler),
    ] {
        let (ok, result, stdout) = execute(SCRIPT);
        assert!(ok, "{name}: {result}");
        assert_eq!(stdout, EXPECTED, "{name}");
    }
}
