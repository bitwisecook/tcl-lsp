# #2490 marker model (Opus subagent report, read-only investigation, 2026-12-08)

**Summary.** Nothing pins the generic form of `puts [expr …]`. But today's code has two working-but-wrong replay behaviours that bear on the fix: an inlined expr with no marker runs the old `expr` after a mutation inside the same command, and a nested marker that carries the outer command's text runs the outer command twice. The change belongs in `try_emit_whole_cmd_subst_with_tokens_unstamped`, and its nested START_CMD should be built with `begin_consumed_inline_command` (marked `InlineReplay`, replay text = the bracket interior). That matches C and replays correctly. I edited nothing and ran no cargo. I checked with the baseline `tcl dis` / `tclvm` and tclsh8.5/8.6/9.0/9.1.

## 1. How START_CMD is placed and stripped (codegen)

- **Statement wrapper.** `emit_stmt_with_start_cmd` (statements.rs:108) emits a wrapper only when `self.cmd_index > 0` (statements.rs:129), so the first command gets none. At top level only, a wrapper around a generic invoke is tagged `SC_GENERIC_TAG` (statements.rs:163-169, `&& !self.is_proc`). `cmd_index += 1` follows (statements.rs:184).
- **Boundary kind.** `emit`/`emit_comment` mark every START_CMD that has text as `source_command_boundary = Start`, with the enclosing statement's text (mod.rs:1084, 1105).
  - `begin_consumed_inline_command` (mod.rs:832-845) instead sets `InlineReplay` with the bracket interior as text. Today only constant folds use it (values.rs:113).
  - `restamp_emitted_inline_command_boundaries` (mod.rs:779) is the only other place that sets `InlineReplay` (caller control_flow.rs:597).
- **Strip passes** run in this order at generate.rs:975-977:
  - `strip_empty_start_cmd` (peephole.rs:201) drops markers whose label is the very next instruction.
  - `strip_unused_start_cmd` (peephole.rs:231) does nothing in procs. At top level, if there is no INVOKE_STK*/EXPANDED/REPLACE/UPVAR/NSUPVAR and no non-plain `returnImm`, it drops every marker except `is_inline_replay()` ones.
  - `fixup_top_level_start_cmd` (peephole.rs:286) does nothing in procs. At top level it drops the `SC_GENERIC_TAG` markers.
- **Implicit boundaries.** After layout, generate.rs:987-1041 marks the first instruction of each new source owner as an implicit `Start`. A Start START_CMD becomes the owner; an `InlineReplay` one does not.
- **Wrapping in other paths:**
  - `emit_cmd_word` (cmd_subst.rs:1045) always wraps a `[…]` word, even when the inner command is generic.
  - `emit_cmd_subst_arg` (cmd_subst.rs:880-903) wraps only in procs, and never an `expr` body with one braced word.
- **Why `c` has a marker at pc 0.** `set y [expr …]` lowers to `Statement::AssignExpr`, whose arm (statements.rs:335-366) emits an inner `START_CMD` unconditionally: `self.emit_comment(Op::START_CMD, … inner_end …)`. The outer wrapper is skipped because `cmd_index == 0`, and no strip pass touches procs. tclsh 8.5/8.6/9.0 emit no marker for `c`, so this is a divergence of its own.
- **Why `h` has none.** The `Assign` value goes through `emit_inline_cmd_subst_with_tokens` to the `List` hook (cmd_subst.rs:1834). `list` gets no wrapper in value position, and `emit_cmd_subst_arg` skips `[expr {…}]` because `hook == Expr`. This matches C, where nothing has been emitted yet (pc 0).
- **Side divergence (confirmed with dis).** In procs we keep the statement marker in front of generic commands. For `proc k {x} {puts a; puts [expr …]}`, ours has `startCommand +19` at pc 7 and C has none. We also wrap generic inner commands, e.g. `puts [llength [mutate]]`, where C would not.

## 2. What the VM does at a START_CMD

- **Explicit markers** (exec.rs:3502-3546). If `f.command_epoch` differs from the current epoch and the marker has text, the VM checks `function_command_bindings_match` (interp.rs:5159: the `command_bindings` plus inlined procedure bindings, site claims and the manifest).
  - If they still match, it acknowledges the new epoch.
  - Otherwise it compiles `source_cmd_text` as a plain script, pushes it as a transparent child, and resumes at the marker's label.
- **Implicit boundaries** (exec.rs:3242-3304) do the same check on non-START_CMD `Start` instructions, unless an entered command is active. The continuation there is found by span nesting.
- **Entered commands.** `capture_entered_command` (exec.rs:3094) records the command token at the generic head push, and the matching invoke uses it (exec.rs:5092). So a generic command keeps the binding it had when it was entered.
- **Why markers matter.** A marker is the only check point inside a command that is already running. Without one, a mutation made earlier in the same command is not seen until the next command.

Runs (tclsh9.0 vs tclvm --tcl-version 9.0):

| Case | Program shape | tclsh9.0 | tclvm |
|---|---|---|---|
| t1 | `proc a {x} {proc expr args {return hijack}; puts [expr {1+$x}]}` | `hijack` | `hijack` |
| t3 | same, but `set y [expr]; puts $y` (control) | `hijack` | `hijack` |
| t2b / t4 | `rename expr _e` variants | error "self-referential recursion in unknown…" | error "invalid command name "expr"" |
| t8 | `set y [list [set ::q] [expr…]]`, read trace on `::q` redefines `expr` (value position, no marker) | `0 hijack` | **`0 2`** (old expr ran) |
| t12 | `set y [list [proc ::expr …] [expr…]]` | `{} hijack` | **`{} 2`** |
| t9 | `puts [list [set ::q] [expr…]]`, same trace (nested markers, Start, outer text) | `TRACE`, `0 hijack` | **`TRACE TRACE 0 hijack 0 {}`** |
| t11 | `puts [format %s%s [proc ::expr …] [expr…]]` | `hijack` | **`hijack` plus an empty line** |
| t10 | `puts [string cat [set ::q] [expr…]]`, same trace | `TRACE`, `0hijack` | **duplicated** |

- In t2b/t4 the `rename` is caught either way; the different message is the `unknown` implementation, not a marker problem.
- So when the mutation happens in an earlier *command* (t1/t3), a marker-less nested inline expr is safe: the puts statement's own marker, or its implicit boundary, replays the whole `puts` correctly.
- When the mutation happens *within the same command*, a marker-less inline expr runs the old `expr` (t8/t12).
- A nested marker with `Start` and the outer text (built by `emit_cmd_word`) detects the change but replays the whole outer command, so side effects run twice (t9/t10/t11). The mechanism is inferred from mod.rs:1084 plus exec.rs:3502; the outputs are verified.

## 3. Recommended rule

**Where:** `try_emit_whole_cmd_subst_with_tokens_unstamped` (statements.rs:897).
- When the inner command will be compiled (introspection, compiled-index, or newly allowed hooks such as `Expr`), open it with `begin_consumed_inline_command(inner_text)`. Emit the inline body, then `place_label(end)`.
- Do not add a marker on the `emit_generic_cmd_subst` path: C gives invoked commands none, and the entered token already covers them.
- Constant folds already get their marker.

**C parity:**
- In a generic word the head push always comes first, so `atCmdStart == 0` and C emits the marker. The body has an INVOKE_STK, so 8.6+ compaction never removes it. That gives exactly `push1 "puts"; startCommand +14 1; …; add; invokeStk1 2`.
- Optional extra: if the previous instruction is already a START_CMD, increase its count instead of adding another. C gives `puts [list [expr]]` a single `startCommand … 2`. This conflicts with keeping per-command replay text, so I'd leave it out at first; that shape would then differ only in layout.

**Pass safety:**
- `InlineReplay` survives `strip_unused_start_cmd`, and `fixup_top_level_start_cmd` only removes tagged statement markers.
- The generate.rs owner pass will not treat it as a new owner (inferred).

**Tests that exercise this** (none pins the generic `puts [expr]` layout; the golden fixtures in tcl-compiler/tests/fixtures/codegen/matching are all `set`-shaped):
- rust/tcl-compiler/src/codegen/peephole.rs: `strip_unused_start_cmd_preserves_inline_replay_without_generic_invoke`, plus the other `strip_unused_start_cmd_*` tests.
- rust/tcl-compiler/src/codegen/statements.rs: `emit_stmt_with_start_cmd_numbering` (a new marker bumps `cmd_index`).
- rust/tcl-compiler/src/codegen/values.rs: tests near lines 1040 and 1378.
- rust/tcl-vm/tests/command_mutation_deopt_e2e.rs:
  - `argument_substitution_mutation_keeps_entered_token_then_deopts_at_next_command` (its "outer generic command does not replace inner marker" case, `puts [llength [mutate]]`).
  - `active_constant_fold_replays_after_an_earlier_argument_mutates_its_binding`, which is the template for this rule.
  - `active_return_expr_redispatches_after_nested_command_mutation`.
- rust/tcl-vm/tests/error_info_text_e2e.rs: `error_info_names_the_command_inside_a_substitution` (`puts [string length [h]]`).

Add t1/t8/t9/t11-style cases as new tests.

**Separate bugs:**
- `emit_cmd_word` (cmd_subst.rs:1045) and the `emit_cmd_subst_arg` wrap use `Start` markers with the outer text, which causes the double replay (t9/t10/t11). They should also use `begin_consumed_inline_command`.
- The no-marker `expr` exception in value position goes stale (t8/t12).
- Not traced: why t11's `::a` has a `startCommand +52` at pc 0.
