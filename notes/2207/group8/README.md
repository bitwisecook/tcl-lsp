# #2207 triage: catch / info exists inlining vs C Tcl

Binary: /tmp/claude-0/s/288839587561/scratchpad/bin/tcl-2339 (tcl 0.1.0+g709c27f2.dirty). Code read from a clean
worktree of origin/rust (6ece234d) at /home/user/wt-triage-cg (no edits left in it; no builds run).
Reference: tclsh8.5.19/8.6.18/9.0.5/9.1.0 (`tclsh9.0` is 9.0.5, not 9.0.4), `tcl::unsupported::disassemble proc`.
Raw captures: triage/ref.tcl, ref-tclsh{8.5,8.6,9.0,9.1}.txt, ours.txt, ours90.txt.

## (a) Reproduces? Partly. Statement-position and `info exists` as argument are fixed; value and condition positions are not.
Command: `tcl-2339 dis [--dialect tcl9.0] a.tcl` with `proc pN {x} {...}` (triage/a.tcl). Local slots, ours vs C (identical in 8.5/8.6/9.0/9.1):

| body | ours | C |
|---|---|---|
| `catch {set q $x}` | x,q + beginCatch4 (match) | x,q |
| `set rc [catch {set q $x}]` | x,rc; body is `push set; push q; loadScalar x; invokeStk1 3` | x,rc,q; body `loadScalar1 %v0; storeScalar1 %v2` |
| `catch {set q $x} m` | x,m,q (match) | x,m,q |
| `if {[catch {set q $x}]} {}` | x only; `push1 "[catch {set q $x}]"; nop; jumpFalse1` (no beginCatch4) | x,q + full beginCatch4 sequence |
| `info exists pub` | pub, existScalar (match) | match |
| `list [info exists pub]` | pub, existScalar, then `nop; invokeStk list` (C emits `list 1`; static `dis` is the old non-VM path, ignore startCommand/nop noise) | pub |
| `if {[info exists pub]} {return 1}; return 0` | no `pub` slot; `push1 "[info exists pub]"; jumpFalse1` | pub, existScalar, nop, jumpFalse1 |

Also seen (same family, not in the issue table): `puts [catch {set q $x}]` gets slot q but catch is not inlined (`push catch; push {set q $x}; invokeStk`); `puts [set q $x]`, `if {[set q $x]}`, `puts "a[set q $x]"` allocate no `q` slot (C does); `while {[catch ..]}` and `expr {[catch ..]}` push the text as a literal.
So the tracker is accurate and the issue is NOT closed by the statement-position work. The "work"-branch commits mentioned in the issue comments (f40022a6, 96799b39, tcl-vm/src/interp/native_catch_info_exists_slot_tests.rs, the VM-entry `tcl dis`) are not in origin/rust or this clone, so I treated the static pipeline as current.

## (b) C behaviour
C compiles `[...]` operands of `if/while/expr` conditions and nested substitutions with the real command compilers: catch -> beginCatch4 + body compiled in place (locals allocated in order: result var, options var, then body locals: `catch {set q $x} m o` -> x,m,o,q; `set rc [catch ...]` -> x,rc,m,o,q), `info exists` -> existScalar (slot allocated). Verified on 8.5, 8.6, 9.0.5, 9.1 (9.1 spells it `beginCatch`). 8.4 not run (no existScalar in 8.4).

## (c) Root cause (three independent gaps, file:line on origin/rust 6ece234d)
1. Condition operands are never compiled. rust/tcl-compiler/src/codegen/expressions.rs:547-566 (`ExprNode::Command` arm) does `self.push_lit(text)` and relies on run-time substitution; contrast the interpolation path, expressions.rs:229, which calls `emit_inline_cmd_subst`. That is why `if {[catch..]}`/`if {[info exists ..]}`/`while`/`expr` get neither beginCatch4/existScalar nor slots. (terminator.rs:169 even special-cases `starts_with("catch ")` to add the nop C emits - a command-name special case against the registry rule, and a hint that the inline compile was intended.)
2. Slot reservation for runtime-substituted words is broken for bracketed scripts. values.rs:159-172 `push_lit` calls `intern_script_locals(&script)` for each `SubstPart::Cmd`, but `parse_subst_template` (helpers.rs:340) keeps the brackets in `Cmd`, so the script is lowered as one command whose *head* is a substitution. Evidence from the binary: `proc e {x} {[set q $x]}` -> slots x only; `proc e {x} {set q $x}` -> x,q; same for `[info exists p]` vs `info exists p`, `[catch {set q $x}]` vs `catch {set q $x}`. (`[incr z]` happens to survive via other effects.) This is why `puts [set q $x]` and condition `[set q $x]` miss `q`.
3. Value-position catch body is compiled generically. cmd_subst.rs:1891-1901 -> control_flow.rs:1194 `emit_catch_inline` -> :1295 `emit_catch_body`, which specialises only Return/Error/Break/Continue/Expr/Try/String-ish hooks (control_flow.rs:~1340-1400); `set`, `incr`, `info exists`, `lappend` fall to `emit_generic_cmd_subst` (invokeStk) and intern no locals. Only options_var interning is also missing (emit_catch_inline interns result_var, :1203-1209, but not options_var, so even slot order differs for 3-arg: C is x,rc,m,o,q). The statement-position path avoids all this by flattening to CFG blocks (cfg_builder/mod.rs:2986 `lower_catch_dispatch` -> cfg_lower.rs:2120 `lower_catch`); a `[catch ...]` inside a word never goes through it (and cannot be hoisted without changing evaluation order).
Also: cmd_subst.rs:1840 `InlineCodegenHookId::Set` arm only handles the 1-arg load form; the 2-arg store form is not compiled in any substitution.

## (d) Proposed fix (minimal; drafted in triage/2207.diff, NOT compiled or tested)
- values.rs: strip the `[`/`]` before `intern_script_locals` (fixes slot allocation in args, words, conditions: `q`, `pub`).
- control_flow.rs `emit_catch_inline`: after interning result_var also intern options_var, then `intern_script_locals(body)` when `is_proc` (fixes `set rc [catch {set q $x}]` slot table and order).
- expressions.rs `ExprNode::Command`: when `is_pure_cmd_subst(text)` call `emit_inline_cmd_subst(text)` instead of `push_lit(text)` (gives beginCatch4/existScalar in conditions; keeps the `pending_cond_end_label` placement).
Follow-up not in the diff (needed for instruction parity of `set rc [catch {set q $x}]`, body currently invokeStk): a registry-hook arm for 2-arg `set` (value, then `store_var`, plain unqualified scalar only) in `emit_catch_body` and in cmd_subst.rs's dispatcher, plus routing `Incr`/`InfoExists` hooks from emit_catch_body to the existing `emit_inline_incr` / `emit_inline_info_exists` instead of the generic arm (make those `pub(super)`). Array/qualified names must stay generic (store_var needs the key pushed first).
Tests (existing homes): rust/tcl-compiler/tests/codegen_golden.rs + fixtures/codegen/matching/*.tcl (+ .golden, bless with BLESS_GOLDEN=1; add `catch-value-slot.tcl`, `if-catch-cond-slot.tcl`, `if-info-exists-cond.tcl` using procs), compared to C by the skill python3 .claude/skills/bytecode-compare/bytecode_compare.py -v 9.0 summary (needs scripts/capture/bytecode.sh run first; tests/bytecode_reference is absent here). Fixture fixtures/codegen/divergent/if-catch-cond.tcl is the existing known-divergence marker for the conditional catch and should move to matching/ when green. Runtime guard: rust/tcl-vm/tests/opcode_catch_parity.rs. Red->green product test: `tcl dis --dialect tcl9.0 --source 'proc p {x} {set rc [catch {set q $x}]}'` must list `%v2: "q"`; `proc p {x} {if {[catch {set q $x}]} {}}` must contain beginCatch4 and `%v1: "q"`; `proc p {x} {if {[info exists pub]} {return 1}; return 0}` must contain `existScalar` and `%v1: "pub"`.

## (e) Risks / churn
- (3) conditions: every codegen golden with a `[...]` in an if/while/for/expr condition will change (startCommand ranges, `cond` labels, errorInfo naming via name_condition_command, terminator.rs:169 nop hack, tcl-vm error-info/line-number tests, differential_codegen.rs, tests/codegen.rs catch_in_if_condition/while tests are CFG-level and should be unaffected). Multi-command or escaped-bracket conditions must keep the runtime path (is_pure_cmd_subst guard; escaped `\[` is the documented reason substitutions in arguments stay literal, statements.rs:830-860).
- (2) wider LVT growth: any proc with `[set q ..]` etc. in words now gains locals; `info locals`/`info exists`-visible slot tests, is_source_local consumers, #2173 expectations may shift (towards C).
- Yield/trace semantics: inline compile of condition commands changes what is yieldable and trace-visible; run tcl-vm coroutine suites.
- Not determined: I did not build or run any of this; correctness of the diff is by reading. I could not check 8.4 (tclsh8.4 exists but I did not capture it) or the 'work' branch VM-entry path.
