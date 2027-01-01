# Control flow patterns — if, while, for, foreach, proc

How each Tcl control-flow construct is compiled end to end, from IR through
CFG and SSA to bytecode. Read this when changing a construct's lowering, or
when checking that the emitted layout matches tclsh for a given pattern.

Each control-flow construct follows a specific decomposition pattern through
the pipeline.  The bytecode layout is designed to match tclsh 9.0 exactly,
including condition-at-bottom loops, fall-through branch ordering, and the
`nop` / empty-string conventions.

Source: Examples 5–11 in [walkthroughs](example-walkthroughs.md)

### `if` / `elseif` / `else`

**IR**: `Statement::If` with a `Vec<IfClause>` + optional `else_body`.
**CFG**: `cfg_lower::lower_if` — fan-out via `Terminator::Branch` per
condition, merge at `if_end`.
**SSA**: Phi nodes at merge when multiple branches define the same variable.
**Bytecode**: `jumpFalse` to skip past taken branch, `jump` to common exit.

```
  (condition)  jumpFalse → else
  (then-body)  jump → end
  (else-body)
  (end) done
```

`ordering::linearise` visits a branch's **false** target first so that,
after the post-order reversal, the then-body sits immediately after the
condition block — which is why the emitter can use a single `jumpFalse`
and fall through into the then-body.

`if` substitutes its words before it tests any condition, so an unbraced
`elseif` condition runs its `[…]` and reads its `$x` even when it is never
reached. `lower_if` keeps the clauses only where testing it late gives the
same values (`conditions_run_when_reached`): it only reads, and no earlier
condition can write or is always true. Otherwise the command is left to the
runtime `if`.

Tcl `if` returns the empty string if no branch is taken — codegen emits
`push ""` before `done` for the false path.

### `while` loop

**IR**: `Statement::While { condition, body, .. }`.
**CFG**: `cfg_lower::lower_while` — header block with `Terminator::Branch`,
body with back-edge to header.
**SSA**: Loop phi at header merging initial value + loop-carried update.
**Bytecode**: Condition-at-bottom layout, produced by
`ordering::reorder_bottom_tested` moving the body and step blocks ahead of
their header:

```
  jump → condition
  (body)         ← loop body
  (condition)    ← condition test
  jumpTrue → body
  push ""
  done
```

The initial `jump` skips to the condition. `jumpTrue` with negative offset
jumps back to the body.  This avoids an extra unconditional jump per
iteration.

A `while` whose condition is a bare command substitution (`while [cond]
{…}`) is not lowered into a loop at all: `lower_while_or_frozen` pushes a
frozen `Statement::Barrier` carrying the source words, so the runtime
`while` builtin re-evaluates condition and body itself. A frozen `for` is
the same. Ahead of the condition and the barrier,
`push_frozen_loop_script_effects` states what the body (and a `for`'s start
and step scripts) may write, as may-definitions of a marker, as an opaque
`catch` does. Every read in the condition, the body and after the loop then
sees a version that joins what the frame held with what a pass wrote, never
the version the loop was entered with. A caller's seed for a parameter the
body rewrites is no constant there (#2386).

### `for` loop

**IR**: `Statement::For { init, condition, next, body, .. }`.
**CFG**: `cfg_lower::lower_for` — the init clause is lowered into the
incoming block, then header → body → step → back to header.
**Bytecode**: Same condition-at-bottom as `while`, with step clause between
body and condition:

```
  (init)
  jump → condition
  (body)
  (step)
  (condition)
  jumpTrue → body
  push ""
  done
```

`Function::loop_nodes` records each `for`, `while` and `foreach` loop's exit
block → `LoopNode`, naming the block the loop starts in and the one whose
exit state its passes start from (the end of a `for`'s start script): SCCP
runs a bounded loop to its exit from there and states what it leaves on the
edges into the exit block, and I230 knows a loop's own test as the branch
whose false edge enters it.  A `for` node also names its step block, from
which the code generator resolves `break` and `continue`: a `break` in the
step script leaves the loop, and a `continue` there belongs to the loop
around it.

### `foreach` (opaque vs inlined)

**Inlined** (`cfg_lower::lower_foreach`): a `foreach_header` block holding
a synthetic variable-definition `Statement::Call`, a `foreach_body`, and a
`foreach_end`, with the opaque `<foreach_has_next>` branch condition.  This
is the shape procedure bodies always get.

**Opaque**: a single `Statement::Call` carrying the iteration variables as
`defs`, compiled as a generic `invokeStk`.  `lower_foreach_dispatch` takes
this path when loop inlining is off for the body — the top level under
`build_cfg`'s `defer_top_level` — or when any iteration variable is
`::`-qualified.

`dict for` / `dict map` / `array for` inline in analysis builds and lower
to a `Statement::Barrier` re-emitting the ensemble invoke in codegen
builds, so the bytecode stays byte-identical to C Tcl.

**Bytecode**: an inlined loop emits the native
`foreach_start`/`foreach_step`/`foreach_end` opcodes and keeps a **top-test**
layout — `reorder_bottom_tested` explicitly skips `foreach_header_*` blocks.

The `list_braced` bit on each iterator is source-owned substitution metadata,
retained from command tokens while lowering. Codegen pushes a braced list word
verbatim and sends every other list word through the canonical word-value
emitter; consumers must not infer this distinction by reparsing `list_arg`.

### `proc` definition

**IR**: `Procedure` extracted from the top-level script into
`Module::procedures`.
**Top-level bytecode**: `invokeStk 4` with `"proc"`, name, params, body.
**Procedure body bytecode**: Uses `LocalVarTable` (LVT) — `loadScalar1 %v0`
instead of `loadStk`.

LVT slots are allocated in parameter order, then in first-use order for
local variables.  LVT-indexed access is faster than name-based `loadStk`.

`apply` lambdas and `namespace eval` bodies are lowered into `Procedure`s
too, but into `Module::body_units` rather than `Module::procedures`, so the
analysis pipeline reaches inside them while codegen never materialises them
as callable procs.

### `switch`

**IR**: `Statement::Switch` with `Vec<SwitchArm>` and a `SwitchMode`
(`Exact` / `Glob` / `Regexp`).
**CFG**: `cfg_lower::lower_switch` — an `Exact`, non-`-nocase` switch with
no fall-through arm becomes a cascade of `Terminator::Branch` blocks, one
`switch_next` dispatch per arm testing a foldable `STR_EQ(subject,
pattern)`, merging at `switch_end`.

A clause list is lowered only when its word is its text. One the command
builds (`switch a [list a {…}]`, `"a {puts \$x}"`) is left to the runtime
`switch` (#3508).

Every other switch stays **opaque**: a single `Statement::Switch` in the
block, with its arm bodies never lowered, and codegen emits a generic
`switch` invoke.  A `Glob`/`Regexp` topology cannot be expressed as the
`STR_EQ` dispatch, and a `-nocase` exact switch would need a
case-insensitive test it cannot express either.  SSA recovers the names such arms read through
`ssa::switch_reads`.

A pattern body of `-` is a fallthrough: the arm shares the next non-`-` arm's
body. The lowerer marks it `SwitchArm.fallthrough = true` with a `None` body.

### `catch` / `try`

**IR**: `Statement::Catch` / `Statement::Try` with `Vec<TryHandler>`.
**CFG**: a `catch` in a procedure whose script is straight-line statements is
lowered into blocks by `cfg_lower::lower_catch`, ending at a statement that
defines the result and options variables (the analysis build keeps the `catch`
as written beside it, in `Function::catch_ends`); every other `catch` is
emitted opaquely by `emit_opaque_catch` — a `Statement::Call` whose `defs` are
the result and options variables, with what the body writes stated as
may-definitions of a marker ahead of the call (the body stops at its first
error).  `try` is lowered by `cfg_lower::lower_try`
into `try_body`, `try_handler`, `try_ok`, `try_finally`, `try_after_finally`,
and `try_end` blocks, except when loop inlining is off for the body (the
top level under `defer_top_level`), where `lower_try_dispatch` defers it to
an opaque `Statement::Call` with the union of the body's, handlers', and
`finally` clause's writes, and the handlers' variables, as may-definitions of
a marker ahead of it.

Because a single-successor terminator cannot express a throw, analysis
builds record body→handler edges in `Function::exception_edges` instead;
`Function::block_successors` folds them into the successor list so SSA sees
them as extra phi predecessors and SCCP as extra reachability edges.  The
on-error edge is sourced from each explicit `error`/`throw` block inside the
body, so a handler sees the versions live at the throw point.

**Bytecode**: `CodegenCtx::emit_try_inline` compiles a `try` from Tcl 8.6 on,
after C's `TclCompileTryCmd`. 8.6 and 9.0 test the completion code against each
handler in turn; 9.1 dispatches through a `jumpTableNum` where no handler is a
`trap`. `tcl_registry::release_compilation::try_compilation` owns that choice. A
`try` that C leaves uncompiled, such as one with a computed body, stays an
`invokeStk`.

An `on`/`trap` handler body of `-` is a fallthrough — the same mechanism
`switch` uses — sharing the next non-`-` handler's body. The lowerer marks it
`TryHandler.fallthrough = true` with an empty body, so the `-` is not mistaken
for a zero-argument command call. `switch` and `try` are the only
two Tcl commands with this `-` fallthrough form.

### Key bytecode conventions matching tclsh

| Convention | Purpose |
|-----------|---------|
| `nop` between a bare-variable (or `[catch …]`) condition and its conditional jump | Placeholder for tclsh's `tryCvtToNumeric` |
| `push ""` before `done` | Tcl commands return empty string when no value |
| Condition-at-bottom loops (`while` / `for`) | Avoids extra jump per iteration |
| Top-test layout for `foreach` | Matches tclsh's `foreach_start`/`step` shape |
| `pop` between statements | Discard intermediate command results |
| `storeStk` (top-level) vs `storeScalar1` (proc) | LVT optimisation |

## Decision rule

- `while` / `for` bytecode should always use condition-at-bottom layout to
  match tclsh; `foreach` stays top-tested.
- `if` bytecode should fall through to the then-body (not jump to it) with
  `jumpFalse` skipping to the else path.
- A `foreach` is inlined unless loop inlining is off for the body or an
  iteration variable is `::`-qualified.
- Any analysis-only CFG shape (exception edges, terminator promotions, loop
  rotation) must stay behind `faithful_exceptions` so codegen is unaffected.
- When adding a new control-flow construct, follow the pattern: structured
  IR → CFG decomposition → SSA with phis → codegen with tclsh-matching layout.

## Related docs

- [Examples 5–11 in walkthroughs](example-walkthroughs.md#example-5-if-x--set-y-10-)
- [cfg-construction.md](cfg-construction.md)
- [ssa-construction.md](ssa-construction.md)
- [codegen-internals.md](codegen-internals.md)
- [bytecode-boundary.md](bytecode-boundary.md)
