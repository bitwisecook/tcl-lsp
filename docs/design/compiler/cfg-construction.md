# CFG construction (Stage 4)

How structured IR control flow — `Statement::If`, `Statement::While`,
`Statement::For`, `Statement::Foreach`, `Statement::Switch`, and
`Statement::Try` — is decomposed into basic blocks with explicit
terminators. Read this when adding a lowering that introduces control
flow, or when debugging block connectivity and missing edges.

`build_cfg()` in `cfg_builder/mod.rs` transforms an `ir::Module` into a
`CfgModule` by decomposing structured IR into basic blocks with explicit
terminators (`Terminator::Goto`, `Terminator::Branch`,
`Terminator::Return`).  Each block is a straight-line sequence of IR
statements with no branches except at the end.

Source: `rust/tcl-compiler/src/cfg_builder/mod.rs` (`build_cfg`),
`rust/tcl-compiler/src/cfg_builder/cfg_lower.rs` (the per-construct
`lower_*` methods), `rust/tcl-compiler/src/cfg.rs` (`Terminator`, `Block`,
`Function`, `CfgModule`)

### Block identity

Blocks are keyed by an interned `BlockId(u32)`, not by name string.
`Function::intern_block` assigns the next dense id the first time a name
is seen, so `BlockId`'s `Ord` is block-*creation* order — a deterministic
source-top-to-bottom ordering.  `Function::block_name` resolves an id back
to its display name, `Function::block_id` goes the other way, and
`Function::block_by_name` / `block_by_name_mut` borrow a block by name.
`Function::blocks` is a `HashMap<BlockId, Block>`.

### Two builds of the same IR

| Entry point | `faithful_exceptions` | Used for |
|---|---|---|
| `build_cfg` | on | analysis (SSA, SCCP, diagnostics, optimiser) |
| `build_cfg_codegen` | off | bytecode / WASM emission |

The analysis-only transforms are all gated on `faithful_exceptions`:
`try` body→handler exception edges, the `tailcall` and all-arms-exit
opaque-switch terminator promotions, the opaque-switch loop-jump edges,
and the guaranteed-iteration loop rotation described below.  Codegen
never sees them, so the emitted bytecode shape stays identical to the
unannotated source.  `build_cfg_function` and
`build_cfg_function_with_upvars` build a single script body (`TclOO`
method bodies take the latter).

`build_cfg`'s `defer_top_level` flag turns off loop inlining for the
top-level script only; procedure bodies always inline.

### Decomposition patterns

**`if` / `elseif` / `else`** (`lower_if`) → fan-out with merge:

```
  entry_block:
    [...statements before if...]
    terminator: Branch { condition, true_target: if_then, false_target: if_next }

  if_then:     [...body...]  terminator: Goto(if_end)
  if_next:     [...or chain to next elseif...]
  if_end:      (continues with whatever follows the `if`)
```

The `if_end` block is allocated **first**, before any clause block, so it
carries the lowest counter of the group.  Each `elseif` clause reuses the
previous clause's `if_next` block as its dispatch and allocates a fresh
`if_then` / `if_next` pair.  The `else` body, if present, is lowered into
the final `if_next`; without one, that block gets a `Goto(if_end)`.  A
condition containing a command substitution first gets a synthetic
`<cond>` `Statement::Call` pushed into the dispatch block, carrying the
result variables the substitution writes as `defs`.

**`while`** (`lower_while`) → header with back-edge:

```
  entry: [...init...]  terminator: Goto(while_header)

  while_header:  terminator: Branch { cond, true_target: while_body, false_target: while_end }
  while_body:    [...body...]  terminator: Goto(while_header)  ← back-edge
  while_end:     (continues with whatever follows the loop)
```

`break` targets `while_end`; `continue` re-tests at `while_header`.

**`for`** (`lower_for`) → init + header + body + step:

```
  entry: [...init clause...]  terminator: Goto(for_header)

  for_header:  terminator: Branch { cond, true_target: for_body, false_target: for_end }
  for_body:    [...body...]  terminator: Goto(for_step)
  for_step:    [...step clause...]  terminator: Goto(for_header)  ← back-edge
  for_end:     (continues with whatever follows the loop)
```

The init clause is lowered into the *incoming* block, not a block of its
own.  An empty init or step clause gets a placeholder `<empty_clause>`
`Statement::Call` so the block is not empty.  `break` targets `for_end`;
`continue` runs the step at `for_step`.  In analysis builds a `break` in the
step clause targets `for_end` too, and a `continue` there the loop around it.

**Jumps a statement makes in its words (analysis builds only).**  A `break`
or `continue` also ends the pass from inside a statement: in a substitution
(`set r [break]`), a condition, a script the statement runs (`eval break`),
a script it runs in another frame (`uplevel 1 {break}`, `namespace eval`,
`apply`), under another name (`rename break br`), or in a procedure or method
that does `return -code break` (`UpvarInfo::loop_jumps`).  Such a statement is
given `jump_next` blocks (`CfgBuilder::fork_jumps`): a non-deterministic branch
to the loop's target from the state after it and, where it may store, one from
the state before it.  `Function::possible_jumps` records these edges: what they
carry is live, but W210 does not report a read as unset for a path that takes
one.  A
script whose own command takes the jump (a nested loop body, a `catch`) gives
none.  Code the module cannot see is taken to jump only where a loop whose
condition always holds shows no other way out, so the code after it stays
reachable.

A jump may also be computed.  A parameter a procedure runs as a script
(`UpvarInfo::script_params`), a command name held in a variable, a callback
(`ArgRole::CommandPrefix`), a trace handler and a `TclOO` forward, filter or
`unknown` take any jump the module's own code could hand them
(`cfg_builder::jumps::ModuleJumps`).

**Links a statement makes in its words (analysis builds only).**  `global`,
`variable`, `upvar` and a variable trace act on the frame wherever they run in
it.  One that a substitution, a condition or a script runs, or that has
another name, is stated ahead of the statement as the command that makes it
(`SyntheticMarker::FrameLink`), so a pass that collects a frame's links reads
them all from the statements.

**Loop rotation (analysis builds only).**  When `for_runs_at_least_once`
proves the condition holds on entry, `lower_for` rotates the loop: the
header's terminator is replaced with a synthetic always-true `Branch`
with span `None`, and the real condition moves to the step block's
terminator as the back-edge test.  The condition's `ConditionOwner`
records the proof as `true_at_entry`: the branch bearing the condition's
span is then the back-edge test alone, so a decision there holds only
after a pass.  A false one leaves the source word undecided, so the
optimiser keeps it, and W240 reads it as one pass rather than none.  SCCP
prunes the zero-iteration header→`for_end` edge, so a body-assigned
variable read after the loop is not a false read-before-set.

**`foreach` / `lmap`** (`lower_foreach_dispatch` → `lower_foreach`) →
header + body + end:

```
  entry: [...]  terminator: Goto(foreach_header)

  foreach_header:  [foreach <vars> <lists>]   ← synthetic var-def statement
                   terminator: Branch { <foreach_has_next>, foreach_body, foreach_end }
  foreach_body:    [...body...]  terminator: Goto(foreach_header)  ← back-edge
  foreach_end:
```

The header carries one synthetic `Statement::Call` whose `defs` are the
flattened iteration variables and whose `foreach_groups` records each
iterator group's size, so codegen can reconstruct the original
var-list ↔ list-arg pairing.  The branch condition is the opaque
`ExprNode::Raw { text: "<foreach_has_next>" }`.

A `foreach` is **not** inlined — it stays a single opaque
`Statement::Call` with the iteration variables as `defs` — when loop
inlining is off for this body (the top level under `defer_top_level`) or
when any iteration variable is `::`-qualified.  `dict for` / `dict map`
and `array for` inline in analysis builds and lower to a
`Statement::Barrier` re-emitting the ensemble invoke (`::tcl::dict::for`,
`array`) in codegen builds, keeping the emitted bytecode byte-identical
to C Tcl.

When `foreach_runs_at_least_once` proves the lists are non-empty
literals, analysis builds rotate the loop the same way `for` does: the
header becomes a statically-true entry guard, the var-def moves to the
top of `foreach_body`, and a fresh `foreach_latch` block carries the
`<foreach_has_next>` back-edge test.

**`switch`** (`lower_switch`) — an *exact*, non-`-nocase` switch with no
fall-through arm is flattened into a chain of arm-dispatch `Branch`es on a
foldable `STR_EQ(subject, pattern)` through `switch_next` blocks, with one
`switch_arm_body` block per arm, `switch_default` for the default arm, and
`switch_end` as the merge.  A glob/regexp switch, a `-nocase` one, or an
exact one with any fall-through arm stays **opaque**: a single
`Statement::Switch` in the block whose arm bodies are never lowered.  SSA
recovers the names such arms read via `ssa::switch_reads`.
In analysis builds `lower_opaque_switch` still models how the opaque
switch can leave its block — promoting to `Return` when every arm exits
the procedure, or wiring non-deterministic edges to the enclosing loop's
break / continue targets through `switch_jump` blocks.

**`try` / `catch`** (`lower_try_dispatch` → `lower_try`) — the body,
handlers, and `finally` clause are lowered into `try_body`,
`try_handler`, `try_ok`, `try_finally`, `try_after_finally`, and `try_end`
blocks, and in analysis builds the body into a `try_step` block per statement
(§ *Exception edges*).  A `catch` in a procedure whose script is straight-line statements
and whose result and options words are plain local names is lowered into
`catch_body`, `catch_step` and `catch_end` blocks (`lower_catch`): in analysis
builds each statement ends a block that an exception edge leaves for the end
block, and the end block's first statement defines the result and options
variables and carries no words, which the code generator skips.  The analysis
build keeps the `catch` as written beside it (`Function::catch_ends`: the
block before the body, the block that ends the region, and the call), so the
solver can evaluate it over the state before the body; the names the script's
last command stores are recorded as observed, since that command's value is
the result the `catch` stores.  Every other `catch` is emitted as an opaque
`Statement::Call` with `defs` covering the body's writes plus the result and
options variables.

**`return`** (`try_lower_return`) — `return ?value?` lowers to
`Statement::Return`, which ends its block with a `Return` terminator. A
`return` with options lowers as the registry decodes them
(`CommandRegistry::return_completion`, the one reading of `return`'s options
that the solver's route and the completion queries share): while two words
remain they are an option and its value, and a last word on its own is the
result, whatever it starts with. One that completes at its own level is a
call the builder reads through the same decoding: with `-level 0 -code ok` the
block runs on; with `-level 0 -code error`, or options the release rejects (8.4
has no `-level`), the block ends as it does at `error`, a throw point; with
`-level 0 -code break` or `continue` it jumps to the enclosing loop's targets
as `break` and `continue` do. Any other — a positive level, which leaves the
procedure (`TCL_RETURN`), a code above `continue`, or a word the decoding
cannot read — is the `return with options` `Statement::Barrier`, which in
analysis builds ends its block with a `Return` terminator, as the `return
with expansion` barrier of a `{*}`-expanded `return` does.

### Exception edges

The single-successor terminator cannot express a throw, so analysis
builds record `try` body→handler edges separately in
`Function::exception_edges` as `(from_block, handler_block)` pairs.
`Function::block_successors` folds them into a block's successor list, so
every consumer built on it — predecessors, reachability, reverse
post-order, dominators — sees them.  SSA consumes them as extra phi
predecessors (so a handler sees the body's versions) and SCCP as extra
reachability edges (so handler bodies are not falsely unreachable).  The
vector is empty in codegen builds.

A `try` with a `finally` clause records one more kind: →`try_end`, from
every block of the body **or of a handler** that leaves it by ending in a
`Return` (a `return`, `error` or `throw`).  Without them nothing reaches `try_end`
on those paths — a body or handler that always leaves supplies no normal
edge — so a `finally` reached only that way read as dead and O107 emptied
it, though Tcl runs `finally` on every completion path (#2142).  The exits
are read off the construct's own blocks, not its resting tail:
`if {$c} {return ok} else {error boom}` cannot fall through yet still ends
in a resting `if_end` block.  Two kinds of `Return` block are not exits:
a `return` a nested construct intercepts
*whole* — one with an edge into a `catch`'s end block or into the end block
of a nested `try … finally`, which catch every completion — or that one of
this `try`'s own handlers catches exactly (the block's completion code is
known for *every* path through it — it is the construct's own first block
and holds nothing else that could complete first, so neither
`set y $x; return ok` nor `if {$c} {}; return ok` (whose `$c` may raise in
an earlier block, which has no edge of its own) — and it has an edge into an
unconditional handler whose decoded selector is that code; a `trap` is
conditional on its `-errorcode` prefix; such a catch is recorded, so a
nested `try`'s handler catch is honoured by the scans of the constructs
around it too) — control reaches this `finally` only after that construct
has run.
A handler edge alone proves nothing more: `try {return $x} on error {}
{exit 0} finally {…}` hands the substitution's error to the handler, but
the `return` still runs the clause; and a process exit (`Traits::TERMINATES_PROCESS`,
e.g. `exit`), which ends the interpreter without unwinding, so no `finally`
runs — but only when nothing can stop it from running: it is the sole
statement of the construct's own first block (the body's, or a handler's
that binds no variable — `on error msg {exit 0}` first writes `msg`, which
a write trace or an `upvar` to an array rejects with an error; an earlier
block may raise too: `if {$c} {}; exit 0`), every word is literal, the command-binding owner resolves
the call site to one registry-backed target (whose alias prefix joins the
written words — `interp alias {} bye {} exit abc` makes `bye` raise, as
does the same alias named `::foo::exit` called as `exit` inside `::foo`),
and `CommandRegistry::exact_invocation_completion` classifies that
composed invocation as `ProcessExit` (which statuses are valid is that
owner's release-aware answer, not restated here).  Anything else may `return` or raise an error
first — an earlier statement, a substituted word (`exit [error boom]`), a
status the registry rejects (`exit abc`, or `exit 09` in 8.x),
an `if` condition or `switch` subject — and those do run the clause, so an
enclosing construct is never looked through.  `tailcall` *is* an exit: the
clause runs before the call.

A `break` / `continue` is not given an extra edge: its jump itself is
retargeted at `try_end`, and the clause's own last block records an edge on
to the saved loop target, because the clause runs *before* the loop sees the
jump.  Not `try_after_finally`: the statements after the `try` are appended
there, and a jump does not run them.
An edge alongside the jump left a path into the loop that skipped the
clause, and `while {$first || $x} { try {set first 0; continue} finally
{set x 0} }` reported `x` read before it is set.  An enclosing
`try … finally` reroutes the resumed edge through its own clause the same
way, so a jump out of nested clauses passes each of them in order.  A jump
is rerouted even from a block a nested construct intercepts: that only
replaces an edge that skipped this clause with one through it.

Whether the clause then falls through into `try_after_finally` — and so
into the statements after the `try` — depends on whether anything *can*
complete normally.  `try_completes_normally` asks the graph, not the
resting tails: it walks the construct's own blocks from the pre-`try`
block, through the handlers' exception edges, and looks for a normal edge
into `try_end` or into `try_ok`, the block a body that completes `ok`
passes through on its way there.  When there is none, every way into the clause is an exit,
so the clause's last block ends in a `Return` as an `error` does and is
recorded as a throw point for the constructs around it; the code after the
`try` is unreachable, as in Tcl.  A clause that itself leaves —
`finally {break}` — keeps its own terminator either way: its transfer
overrides the pending completion, so it neither falls through nor resumes
a saved jump, and in `while 1 { try {return} finally {break} }` the code
after the loop runs.  Otherwise the clause falls through, and
exit paths share that edge with normal completion — they add paths, never
remove one — save for the unwinding they resume.  When an unwinding
exit (a `return`, an error) also enters such a clause, the fall-through
`Goto` stands only for normal completion, so the clause's last block is
recorded as an *unwinding tail*: an exit of every enclosing `try … finally`
body and a throw point for enclosing handlers and `catch`.  Without it,
`try { try {if {$c} {return}} finally {}; set x 1 } finally {puts $x}` ran
`set x 1` on the `return` path, and O102 forwarded it into a read tclsh
fails.

A body that cannot fall through reaches a handler from its explicit throw
points, or failing those from its terminal block — but not a source whose
exact completion code differs from the one the handler's selector decodes
to (the registry's `HandlerChain` decodes it: a `trap` is an error, and a
numeric selector is read with the dialect's own numerals, so `on 010` is code
8 in Tcl 8.x).  A source's code is known only for the body's
first block with nothing else in it that could complete with another code
(a literal assignment before an error may only raise an error itself), for a plain `return` whose value cannot
substitute (`TCL_RETURN`), and for a sole statement the registry classifies
that is what ended the block: `break` / `continue`
behind its `Goto`, a non-`ok` code behind a `Return`.  So
`try {break} on error {} {}`, `on continue`, `on 4` and
`try {return early} on error {} {}` offer no way to complete normally.  An
undecodable selector or completion keeps the edge.

A `break` / `continue` out of the body that a handler catches never reaches
its loop: `route_caught_loop_jumps` retargets its `Goto` at the handler
`HandlerChain::first_taking` names (a `-` handler hands it to the body it
shares), so the `finally` routing never resumes it, and
`try {break} on break {} {set x 1}` binds `x` before the loop is left.  A
handler met first whose selector cannot be decoded might catch it instead,
and then the jump keeps its edge.

A `catch` takes every completion code, so `lower_catch` lowers its body with
no enclosing loop: a `break` or `continue` there has no edge to a loop's
targets, and the code after the `catch` runs next.

Which handlers run is the registry's to say, not the builder's
([value-transfers.md](value-transfers.md) § *`catch`, `try`, and completion*):
`HandlerChain::live_group` names the handlers whose matches reach a script.  A
handler an earlier one always pre-empts gets no edges at all — Tcl runs only
the first matching handler, so a second `on error` after an unconditional `on
error` is dead, and an edge into it drew W210 on a `finally` that always sees
`x` set — and a `-` handler's own block, which is empty and never runs, gets
none either: an edge into it, and on to `try_end`, let a match skip the body it
shares.  That body is reached only through the edges of the handler that owns
it, and those edges are filtered against the whole group: a completion any
member matches keeps its edge, save a member an earlier handler pre-empts.  So
`try {error boom} on error {} - on ok {} {set x 1}` reaches `set x 1`, and an
owner is dead only when every member of its group is pre-empted.

A handler of a body with a resting tail takes its exception edges from the
pre-`try` block, the tail, **and** every recorded throw point: an `error`
inside a nested `if`, or a `finally` that only resumes unwinding, raises
with its own block's definitions live.  Without them
`try { if {$c} {set x 1; error b} else {set x 2; error c} } on error {} {}`
called both stores dead.

The edges are not added without a `finally`:
there the tail really is unreachable on those paths, because the exception
resumes unwinding past it.

Any command of a `try` body may fail, at any depth, and what the body has
stored when it does is what a handler or the `finally` clause runs over.  So in
an analysis build the body is a protected region whose scripts split into a
block per statement (`try_step` blocks), as a flattened `catch` body's do: the
body's own statements and those of every script it holds — an `if` or
`switch` arm, a loop body, a handler or the `finally` of a nested `try` — save
a nested `try` or `catch` body, which is a region of its own.  The exit of a
block a split ends is a point a throw may leave from, for two reasons: a
statement of the block may leave after its own stores, with any code, and the
next statement may fail before it stores.  No edge is recorded where neither
can happen: a literal assignment raises before it stores if it raises at all,
and a `catch` or a `try` with a `finally` runs a clause of its own before a
failure inside it leaves.  Each live handler group takes the points (a literal
assignment's error only where some member may take an error), and the
`finally` clause takes them
where no handler certainly takes the failure (`HandlerChain::first_taking`) —
any command but a literal assignment may complete with any code — together with
a region entry from the block before the body, unless the body's first
statement completes from the state before it or runs a clause of its own. A
handler of a body that never rests takes that region entry too where the
body's first statement is neither of those nor a literal assignment, and
where the first block's exact completion, when the registry knows it, is one
the handler takes: a literal assignment raises only where its own place
holds an array, whose scalar value nothing reads, and leaves every other
place as the point after it does. Without it `try {lassign {x y} a b; error
boom} on error {} {}` gave the handler `b` as `lassign` wrote it where `a`
may be an array, and the store before the `try` was called dead.
Without these, `try {set x 2; foo; set x 3} finally {puts $x}` printed `3` once
optimised where tclsh prints `2` when `foo` raises.  A nested `try` with no
`finally` hands its body's points to the region around it, since a completion
none of its handlers takes leaves from where the body left.  A statement that
completes with its code from the state before it — a `return`, a `break` or
`continue` a loop takes, an `error` or `exit`, with words that substitute
nothing — stays in the block before it, and the body's first statements are
read as one run when a handler is matched against their exact completion
(`entry_run_statements`), so `set z 0; error boom` is still an error an `on
error` handler takes whole.  The codegen build splits nothing.

A handler's variables are bound by a statement at the top of its block that
defines them, and since the IR keeps no span for the variable list, the
statement carries the span of the whole `try`.  A handler that never runs — one
an earlier handler pre-empts, a `-` handler, one none of whose throw sources
completes with a code it selects, an `on ok` handler of a body that never
completes — keeps that statement in a block nothing reaches, so a consumer that
deletes what a dead block holds leaves a statement whose span holds code that
runs: O107 does ([optimisation-passes.md](optimisation-passes.md)), or
`try {error boom} on error {} {A} on 1 {m} {B}` would lose the whole `try`.

### Block naming convention

`CfgBuilder::new_block(prefix)` names each block `{prefix}_{counter}`,
where `counter` is a single monotonically increasing counter shared by
every prefix within one function, incremented before use (so the entry
block is `entry_1`).  The prefixes are:

- `entry`, `exit` — function entry and the synthetic fall-through exit
- `unreachable` — dead code after an unconditional terminator, routed
  into an orphan block with no incoming edge so SCCP marks it unreachable
  and O107 can flag it.  The script's terminal block is still the one its
  main path ends in, and a throw point inside the dead code is not
  recorded, so a `try` handler is thrown to from where the body leaves:
  `try {return r3; set v 8} on return {} {…}` reaches its handler from the
  `return`
- `if_then`, `if_next`, `if_end`
- `inline_block_body`, `inline_block_end` — an inlined `Statement::Block`
- `while_header`, `while_body`, `while_end`
- `for_header`, `for_body`, `for_step`, `for_end`
- `foreach_header`, `foreach_body`, `foreach_latch`, `foreach_end`
- `switch_next`, `switch_arm_body`, `switch_default`, `switch_end`,
  `switch_cont`, `switch_jump`, `switch_jump_dead`
- `try_body`, `try_step`, `try_handler`, `try_ok`, `try_finally`,
  `try_after_finally`, `try_end`
- `catch_body`, `catch_step`, `catch_end`

### Worked example — `set x 1; if {$x} { set y 10 }`

```
  entry_1:
    statements: [Statement::AssignConst { name: "x", value: "1", .. }]
    terminator: Branch { condition: $x, true_target: if_then_3, false_target: if_next_4 }

  if_then_3:
    statements: [Statement::AssignConst { name: "y", value: "10", .. }]
    terminator: Goto(if_end_2)

  if_next_4:
    statements: []
    terminator: Goto(if_end_2)

  if_end_2:
    terminator: Goto(exit_5)
```

`if_end_2` takes counter 2 because `lower_if` allocates the merge block
before the clause blocks.

### Worked example — `set i 0; while {$i < 5} { incr i }`

```
  entry_1: [i = "0"]  → Goto(while_header_2)

  while_header_2:
    terminator: Branch { condition: $i < 5, true_target: while_body_3, false_target: while_end_4 }

  while_body_3: [incr i]  → Goto(while_header_2)  ← back-edge

  while_end_4:  → Goto(exit_5)
```

The back-edge creates a cycle that the SSA builder handles with phi nodes.

## Decision rule

- Every basic block must have exactly one terminator, or `None` for a
  block control never leaves (an unreachable orphan, or the synthetic
  exit).
- Back-edges always go to header blocks, never into the middle of a block.
- If a new control-flow construct is added (e.g. a new loop type), add its
  decomposition pattern as a `lower_*` method in `cfg_lower.rs`,
  dispatched from `lower_script_statement`, and route its recursion
  through `lower_script` so the `MAX_LOWER_DEPTH` guard bounds it.
- Any analysis-only shape change must be gated on `faithful_exceptions`,
  or the emitted bytecode stops matching tclsh.
- `Function::loop_nodes` maps a loop's **exit** block id to a
  `LoopNode { entry_block, start, step, span, statement }`.  It retains the
  original statement so SCCP can statically summarise a bounded loop, and
  the codegen's loop context reads `step`.

## Related docs

- [Examples 5–10 in walkthroughs](example-walkthroughs.md#example-5-if-x--set-y-10-)
- [GLOSSARY.md — Basic block, CFG](../../GLOSSARY.md#basic-block)
- [cfg-ssa-fact-model.md](cfg-ssa-fact-model.md)
- [compiler-pipeline-overview.md](compiler-pipeline-overview.md)
