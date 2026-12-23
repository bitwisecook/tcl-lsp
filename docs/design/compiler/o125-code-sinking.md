# O125 — Code sinking into decision blocks

## Summary

O125 sinks side-effect-free variable assignments into the deepest
decision block (``if``/``switch``) that uses them.  This reduces
unnecessary work on execution paths where the variable is never
read.

## Enabling and disabling O125

O125's category is `OptCategory::CodeMotion`
(`rust/tcl-core-types/src/diag_code.rs`).  The default editor profile is
`readability`, which enables only `OptCategory::Readability` — so **O125 does
not surface under the default configuration**.  It needs
`tclLsp.optimiser.profile` set to `full` or `aggressive`.

Once the profile enables it, three switches turn it back off:

| Method | Scope | How |
|--------|-------|-----|
| **VS Code setting** | Workspace / user | Set `tclLsp.optimiser.O125` to `false` in `settings.json` |
| **Inline suppression** | Single command | Put `# noqa: O125` on the line **before** the assignment |
| **LSP ``didChangeConfiguration``** | Session-wide | Send `tclLsp.optimiser.O125 = false` in the settings payload |

The master switch `tclLsp.optimiser.enabled` suppresses O125 with every other
O-code.  The two setting routes reach the per-code decision in the
diagnostic policy step (`OptimiserPolicy::disabled`,
`rust/tcl-lsp-core/src/diagnostic_policy.rs`) and the inline one its
directive step; the profile's own disabled set comes from
`profile_to_disabled`
(`rust/tcl-compiler/src/optimiser/profiles.rs`).

## What the rewrite looks like

O125 does **not** emit a comment.  `emit_sink` produces a grouped pair (or
group of `n + 1`):

- a **deletion** — an empty replacement over the original ``set`` statement
  together with the separator that follows it, so the surviving text closes up
  rather than leaving a blank line or a bare `;`;
- one **prepend** per target — the first using statement of each target
  branch is replaced by `"<original set text>; <that statement's text>"`.

So `set b foo` followed by `if {$a} { puts $b }` yields a deletion of
`set b foo` and a replacement of `puts $b` with `set b foo; puts $b`.  The
examples below show the resulting source; the `; ` join is literal.

Every span the pass replays or rewrites is first widened through
`full_rewrite_span` (`optimiser/helpers/spans.rs`).  An IR statement span
follows the lexer's inner-end convention, so a statement whose last word is
quoted, braced, or bracketed stops *on* its closer; replaying the raw span of
`set msg "error"` would emit `set msg "error`, whose unterminated quote
swallows the rest of the emitted line.  The deletion extent then comes from
`statement_delete_rewrite_range`, bounded by the decision's start offset.

When the original statement's source text cannot be recovered from
`ctx.source` — a proc body lowered with local-offset spans — the pass falls
back to a single `hint_only` diagnostic on the assignment and proposes no
edit.

## Examples

### 1. Basic sinking into ``if`` body

**Before:**

```tcl
set b foo
if {$a} {
    puts $b
}
```

**After:**

```tcl
if {$a} {
    set b foo; puts $b
}
```

The assignment ``set b foo`` is only used inside the ``if`` body, so it
is moved there.  When ``$a`` is false the assignment never executes.

### 2. Sinking into both branches

When the variable is used in every branch, the assignment is duplicated
into each:

**Before:**

```tcl
set b foo
if {$a} {
    puts $b
} else {
    puts $b
}
```

**After:**

```tcl
if {$a} {
    set b foo; puts $b
} else {
    set b foo; puts $b
}
```

### 3. Selective branch sinking

When the variable is used in only some branches, it is inserted only
where needed:

**Before:**

```tcl
set b foo
if {$a} {
    puts $b
} else {
    puts hello
}
```

**After:**

```tcl
if {$a} {
    set b foo; puts $b
} else {
    puts hello
}
```

### 4. Deep sinking into nested decision blocks

`find_deepest_targets` descends when a branch has exactly one using
statement, that statement is itself a decision, no earlier statement in the
branch redefines the variable, and the inner decision's conditions do not
read it:

**Before:**

```tcl
set b foo
if {$a} {
    if {$c} {
        puts $b
    }
}
```

**After:**

```tcl
if {$a} {
    if {$c} {
        set b foo; puts $b
    }
}
```

### 5. Sinking into ``switch`` arms

**Before:**

```tcl
set mode strict
switch -exact -- $action {
    validate {
        process $mode
    }
    skip {
        puts skipped
    }
}
```

**After:**

```tcl
switch -exact -- $action {
    validate {
        set mode strict; process $mode
    }
    skip {
        puts skipped
    }
}
```

### 6. Cases where O125 does NOT fire

**Variable used in condition** — cannot sink because the condition is
evaluated before the body:

```tcl
set b $x
if {$b} {           ;# $b is the condition — no sinking
    puts hello
}
```

**Variable used after the decision block** — sinking would remove the
definition from a path that still needs it:

```tcl
set b foo
if {$a} {
    puts $b
}
puts $b              ;# used after — no sinking
```

**Command substitution in value** — not provably side-effect-free:

```tcl
set b [clock seconds]   ;# has side effects — no sinking
if {$a} {
    puts $b
}
```

**A branch redefines something the value reads** — the relocated
computation would observe a different `$a`:

```tcl
set x [expr {$a + 1}]
if {$c} {
    set a 0             ;# clobbers an RHS read — no sinking
    puts $x
}
```

**A condition command substitution that may write an RHS read** — a
`[regexp … -> a]` in the guard can assign `a`, so the sink is refused
conservatively:

```tcl
set x [expr {$a + 1}]
if {[regexp {b} $s -> a]} {
    puts $x
}
```

**Cross-event variable in iRules** — shared across ``when`` blocks:

```tcl
when HTTP_REQUEST {
    set b foo            ;# shared with HTTP_RESPONSE — no sinking
    if {[HTTP::uri] eq "/"} {
        puts $b
    }
}
when HTTP_RESPONSE {
    puts $b
}
```

**A renamed command in a substitution** — the scans read the written name, so
they cannot tell what `[plus n]` does to `n`:

```tcl
rename incr plus
proc p {x} {
    set n 41
    if {$x} {puts $n}
    puts [plus n]        ;# reads n on both paths — no sinking
}
```

**Variable not used in any branch** — nothing to sink:

```tcl
set b foo
if {$a} {
    puts hello           ;# $b never used — no sinking (O109 may delete instead)
}
```

### 7. Inline suppression

Put ``# noqa: O125`` on the line *before* the assignment.  The suppression
scanner (`apply_preceding_noqa`,
`rust/tcl-compiler/src/analyser/utils.rs`) reads a command's
`preceding_comment`, so a trailing ``;# noqa: O125`` on the ``set`` line
attaches to the *next* command instead and does not suppress the sink:

```tcl
# noqa: O125
set b foo
if {$a} {
    puts $b
}
```

## Operational context

- **IR-level pass**: `walk_script` descends the structured IR tree
  (`cu.ir_module.top_level` plus every procedure body), not the CFG.  It is
  bounded by `MAX_OPTIMISER_WALK_DEPTH`.
- **Position in the pass order**: `PassId::all()`
  (`rust/tcl-compiler/src/optimiser/mod.rs`) runs propagation, branch
  folding, structure elimination, expr simplification, pattern recognition,
  elimination, **code sinking**, tail call, unused procs.  So O125 runs after
  structure elimination (O112) and after dead-store elimination
  (O107/O108/O109/O126), and before the tail-call and unused-proc passes.
- **Deepest sinking**: `find_deepest_targets` and `try_deeper_sink`
  recursively descend into nested decision blocks to place the assignment at
  the deepest level where the variable is first used.

## When O125 fires

`walk_script` scans each script for a statement at index `i` whose successor
at `i + 1` is a decision, and requires all of:

1. **Sinkable statement** (`sinkable_assignment`) — `Statement::AssignConst`,
   `Statement::AssignValue` whose value contains no `[`, or
   `Statement::AssignExpr` whose expression contains no command
   substitution.  These are side-effect-free and safe to reorder.
2. **Not a cross-event variable** — `ctx.cross_event_vars` (iRules
   `connection`-scope state observable after the handler returns) excludes
   the name.
3. **Not already covered** — no optimisation already in `ctx.optimisations`
   spans the statement.  Earlier passes (O109 / O126 dead stores) run first,
   and two rewrites of the same range would conflict.
4. **Successor is a decision** — `Statement::If` or `Statement::Switch`.
5. **The variable is absent from every condition** of that decision
   (`decision_condition_uses_var`, covering `elseif` conditions and the
   `switch` subject).
6. **At least one branch body uses the variable**
   (`any_decision_body_uses_var`).
7. **No later use** — no statement after the decision in the same script
   reads the variable (`statement_uses_var`).  A `Statement::Barrier` or
   `Statement::UpFrame` there counts as a use: its retained words may reach
   the variable through `eval`, `uplevel`, or an alias.  So does a read
   spelled as a bare name: `Statement::Call` carries the `reads` and `defs`
   the lowerer resolved from the registry's `ArgRole::VarRead` / `VarWrite`
   positions, which makes `info exists b` and the read-before-write of
   `append b x` uses, as is the name word of an `incr`.  An argument holding a
   nested command substitution is not decomposed into statements, so
   `bareword_occurrences` (`optimiser/helpers/var_refs.rs`) covers its words
   and makes `puts [set b]` a use as well.  Sinking past any of these leaves
   the variable undefined on the branch the decision does not take.
8. **The value's read-set survives the move**
   (`sink_rhs_clobbered_by_decision`) — no branch body at any nesting
   redefines a variable the RHS reads, and no `if` condition contains a
   command substitution (nor a `switch` subject a `[`) that could write one.
   A redefinition includes a write by a substitution anywhere in a branch
   (`set y [incr c]`, a nested `if {[set c 9] > 1}`), a write to the whole
   array an element of which the RHS reads, and a script-like word in a
   substitution that mentions the variable.
9. **No substitution in the function runs a renamed or aliased command**
   (`substitutes_a_rebound_command`).  The scans above ask the registry about
   the written spelling, so after `rename incr plus` they cannot see that
   `[plus n]` reads and writes `n`.  `sink_in_function` drops every sink of
   such a function.
10. **Nothing outside the targets reads the store**
    (`every_read_follows_a_target`).  Conditions 5 to 7 read the text of one
    script.  The def-use chains also know a by-name read inside a
    substitution, a read in another arm or earlier in the target arm, one in
    the script around the store, and one in the next iteration of a loop.
    The pass follows the store's chain through phis, and through definitions
    that left the place as it was, and drops the sink if any read lies
    outside a target.  SSA renews the whole array's version at each element
    store, so for an element the pass counts every read of any part of the
    array.
11. **No substitution outside the targets names the variable**
    (`substitution_reads_outside_targets`).  The chains record no read inside
    a nested script (`[uplevel 0 {set n}]`), and one use for a whole `switch
    -glob` or `-regexp`.  This check asks the registry about each command in
    those places, and counts a script-like word that mentions the variable.

"Uses every variable" is the right answer for condition 7, which blocks, and
the wrong one for condition 6, which enables.  A branch whose first using
statement is a barrier or an up-frame is therefore declined as a sink target
rather than anchored there: anchoring would move the definition past a
by-name read the enclosing scan cannot see.


## Grouped edits

Each sinking produces a **grouped** set of ``Optimisation`` values:

| Part | Span | Replacement |
|------|------|-------------|
| Deletion | original ``set`` statement | `""` |
| Prepend(s) | first using statement of each target body | `"set b foo; puts $b"` |

All parts share a ``group`` id allocated by `PassContext::alloc_group`.  Two
stages in the manager's whole-module tail apply a group all-or-nothing, so a
prepend can never land without its deletion:

- `select_non_overlapping` (`optimiser/helpers/select.rs`) — if any member
  loses an overlap contest, every surviving member of the group goes too.
- `drop_def_elims_resurrected_by_replacements` (`optimiser/manager.rs`) — the
  resurrected-reference guard drops a deletion whose variable still appears in
  a surviving replacement.  A group-mate is exempt from that scan, because the
  prepend deliberately carries both the sunk `set` and the `$var` consuming
  it; a deletion the guard does drop takes the rest of its group with it.

## File-path anchors

- `rust/tcl-compiler/src/optimiser/code_sinking.rs` — the pass and its unit tests
- `rust/tcl-compiler/src/optimiser/mod.rs` — `PassId::CodeSinking` dispatch, and
  `opt_priority` (O125 has priority 5)
- `rust/tcl-compiler/src/optimiser/manager.rs` — the `optimise_*` façades that
  run `PassId::all()`
- `rust/tcl-compiler/src/optimiser/helpers/select.rs` — `select_non_overlapping`
- `rust/tcl-compiler/src/optimiser/profiles.rs` — profile → disabled-code set
- `rust/tcl-core-types/src/diag_code.rs` — the `O125` row and its `CodeMotion` category
- `rust/tcl-lsp-core/src/diagnostic_policy.rs` — `PolicyBuilder` and `apply`
  (the per-code and master toggles, `# noqa`)
- `editors/vscode/package.json` — the ``tclLsp.optimiser.O125`` setting
- `editors/jetbrains/src/main/kotlin/com/tcllsp/jetbrains/settings/` — the
  JetBrains checkbox (`optimiserO125`)

## Failure modes

- Sinking changes observable behaviour because the value expression has
  hidden side effects `sinkable_assignment` does not detect.
- Orphaned prepend (the deletion dropped, the prepend surviving), which would
  duplicate the assignment.  Prevented by the group all-or-nothing rule at both
  stages listed under *Grouped edits*.
- Emitted text that no longer parses, when a span reaches a consumer without
  the inner-end widening described under *What the rewrite looks like*.

## Tests

- `rust/tcl-compiler/src/optimiser/code_sinking.rs` — pass unit tests
- `rust/tcl-compiler/tests/optimiser.rs` — the `code_sinking_o125_*` cases,
  which pin the emitted source and re-check it through the `tcl diag` surface
- `rust/tcl-compiler/src/optimiser/manager.rs` — the group all-or-nothing
  behaviour of the resurrected-reference guard
- `rust/tcl-compiler/src/optimiser/helpers/select.rs` — the group
  all-or-nothing behaviour of overlap selection

## Related docs

- [downstream-pass-contracts.md](downstream-pass-contracts.md)
- [diagnostics-integration.md](diagnostics-integration.md)
- [pass-fact-ownership-matrix.md](pass-fact-ownership-matrix.md)
- [compiler architecture overview](architecture.md)
