# Lowering dispatch — `arg_roles` and command classification

How a command is classified and routed to the IR node that fits it best, and
where to hook in lowering for a new command.

`Lowerer::lower_command` in `rust/tcl-compiler/src/lowering/mod.rs`
dispatches each command through a hierarchy: registered lowering hooks →
registry-driven structured-hook dispatch → fallthrough via `arg_roles`.  No
step matches on a command name: routing is by the typed `LoweringHookId`
the registry stamps on the `CommandSpec`.  The dispatch produces specific
`Statement` variants (`AssignConst`, `AssignExpr`, `If`, …) rather than a
generic `Statement::Call` wherever possible.

Source: `rust/tcl-compiler/src/lowering/mod.rs`,
`rust/tcl-compiler/src/lowering/structured.rs`,
`rust/tcl-compiler/src/lowering_hooks.rs`,
`rust/tcl-compiler/src/lowering/hooks/`,
`rust/tcl-registry/src/hooks.rs` (`LoweringHookId`)

### Dispatch hierarchy

```
Lowerer::lower_command(seg, namespace)
    │
    ├─ Command-table bookkeeping: CommandTableEffect on the spec feeds the
    │   alias table (interp alias / rename), then namespace directives
    │
    ├─ try_lower_hook(...)  — the value-level hooks in lowering_hooks.rs
    │   (Set, Incr, Expr, Return, AppendOrLappend, Unset, Global, Variable,
    │    Upvar)
    │
    ├─ structured_expand_barrier(...) — a {*}-expanded structured command
    │   cannot be specialised, so it becomes Statement::Barrier
    │
    ├─ try_dispatch_structured_hook(...) — registry LoweringHookId dispatch
    │   ├─ Proc          → extract params, lower body, register a Procedure
    │   ├─ When          → lower iRules event handler body (::when::EVENT#N)
    │   ├─ NamespaceEval → lower the namespace body
    │   ├─ If            → lower_if()      → Statement::If from the clause plan
    │   ├─ For           → lower_for()     → Statement::For (init, cond, step, body)
    │   ├─ While         → lower_while()   → Statement::While (cond, body)
    │   ├─ Foreach/Lmap/ForeachLine → lower_foreach() → Statement::Foreach
    │   ├─ Catch         → lower_catch()   → Statement::Catch
    │   ├─ Try           → lower_try()     → Statement::Try from the clause plan
    │   ├─ Switch        → lower_switch()  → Statement::Switch with SwitchArm
    │   └─ Dict / Eval / Uplevel / Apply / ArrayFor
    │
    └─ lower_default(seg, namespace):
        ├─ arg_indices_for_role(ArgRole::Body) non-empty → Statement::Barrier
        ├─ arg_indices_for_role(ArgRole::VarWrite / VarRead) → Statement::Call with defs/reads
        └─ else → Statement::Call (generic)
```

A command absent from the registry, or whose `lowering_hook` is `None`,
falls through to `lower_default`.  Trace-visible compilation
(`CompileTarget::BytecodeTraced`) skips every hook and goes straight to
`lower_default`, so an execution trace observes each command as a plain
runtime dispatch.

### Clause-carrying forms read the clause plan

`lower_if` and `lower_try` never compare a keyword. Each asks the call's
clause plan — `ResolvedInvocation::clause_walk`, the command's
`ClauseGrammarSpec` walked over the words' *values* (a substituted word is
computed, a backslash-escaped one decoded, so `\-` is `try`'s fall-through
marker and `{\-}` is not) — and builds the statement from the clauses by
their slots and timings:

| Clause | `if` | `try` |
|---|---|---|
| an `Expr` slot and a `Body` | an `IfClause` | — |
| the default clause (`else`, or the bare final body) | `else_body` | — |
| `Protected` | — | the body |
| `Selected`, its pattern slot carrying a `HandlerMatch` | — | a `TryHandler` whose `kind` is that `HandlerMatch`; a body word the plan reads as the marker is `fallthrough` |
| `Always` | — | `finally_body` |

A plan with a defect defers the whole construct to the runtime command, a
`Statement::Barrier` in the words the runtime error would use; the clauses
before the defect are lowered first, as the retired keyword walk lowered
them. Where a computed word stands where a keyword or the marker could
(`if $c {a} $w {b}`), the walk abstains and says where: the lowering reads
the *inert* plan — every computed word matching nothing — to take the same
steps, and still defers. A pack command stamped `lowering_hook -native Try`
with `try`'s grammar under other keywords lowers to `try`'s own CFG
(`tests/cfg.rs`'s `a_try_handler_walk_reads_timing_not_keywords`); without a
grammar it stays one opaque statement. The registry reads the same plan for
`try_control_invocation` and `control_arm_semantics`.

The dispatcher resolves the head in `structured_dispatch`, a frame of its
own: `try_dispatch_structured_hook` stays on the stack while the lowerer
recurses into a command's bodies, and a resolution held there would cost the
braced-body depth budget (`depth_guard::SOURCE_WALK_BYTES_PER_LEVEL`) its
size at every nesting level.

### Lowering hooks — the `Set` hook

`set` carries `lowering_hook: Some(LoweringHookId::Set)`
(`rust/tcl-compiler/src/lowering_hooks.rs`).  `lower_set` requires a literal
name word (a substituted name such as `set $x v` is a dynamic store and stays
a generic `Call`), then pattern-matches on the value word's representative
token kind (`LoweringCommand::arg_kinds`):

| Kind of the value word | Statement produced | Example |
|-------------------------|--------------------|---------|
| `Str` (braced string) | `Statement::AssignConst` | `set x {hello}` |
| `Esc` spelling a canonical decimal integer | `Statement::AssignConst` | `set x 42` |
| `Cmd` wrapping `expr` | `Statement::AssignExpr` | `set x [expr {$a + 1}]` |
| `Var` or interpolated | `Statement::AssignValue` | `set x $y`, `set x "hi $name"` |
| 0 args (getter) | `Statement::Call` | `set x` (read variable) |

### Fallthrough with `arg_roles`

For commands no hook claims (e.g. `regexp`), `lower_default` consults the
registry's `ArgRole` annotations:

```tcl
regexp {(\d+)} $input match submatch
```

```rust
let var_indices = registry.arg_indices_for_role(&cmd, &args, ArgRole::VarWrite);
// → [2, 3]  (match, submatch)

Statement::Call {
    command: "regexp".into(),
    args: vec![r"(\d+)".into(), "${input}".into(), "match".into(), "submatch".into()],
    defs: vec!["match".into(), "submatch".into()],  // SSA tracks these as definitions
    ..
}
```

### Barrier commands

Commands whose registry `arg_roles` mark a `ArgRole::Body` word that no hook
specialises (`eval`, `uplevel`, `upvar`) default to producing
`Statement::Barrier`, telling all downstream passes to stop reasoning about
variable state at that point.  The choice is registry-driven — `lower_default`
tests `arg_indices_for_role(…, ArgRole::Body)`, never a command name.

#### Barrier relaxation (static-body `eval` / `uplevel`)

A subset of `eval` and `uplevel` shapes is statically decidable from tokens
and lowers to richer statements instead of the generic `Statement::Barrier`:

| Source shape | Lowered to | Gate |
|---|---|---|
| `eval {...}` (single braced-literal body) | `Statement::Block` | body is `TokenType::Str` and contains no nested dynamic-shape barriers |
| `uplevel ?level? {...}` (static level, braced-literal body) | `Statement::UpFrame { frame_shift, body: Script { … } }` | level is absent, a bare integer, or `#N`; body is `TokenType::Str` and contains no nested dynamic-shape barriers |

**Gate — statically decidable from tokens:**

1. Body argument's word-token type is `TokenType::Str` (braced literal).
   Anything else (`Esc`, `Var`, `Cmd`) stays on the barrier path.
2. The body does not contain a nested script evaluator whose own script is
   still dynamic. A braced `eval {uplevel 1 $x}` stays a barrier because
   the inner `uplevel` has a dynamic body. See
   `rust/tcl-compiler/src/lowering/mod.rs::body_has_dynamic_barrier`.
   Both halves of that question are registry answers, never a name test
   (issue #1055): a command is an evaluator when
   `CommandRegistry::invocation_traits` — which composes `spec.traits |
   sub.traits`, so the compound members `namespace eval`, `namespace
   inscope`, and `interp eval` resolve too — reports
   `Traits::EVALUATES_CODE`, and *which* words make up its script comes from
   `arg_indices_for_role(…, ArgRole::Body)` plus, for a
   `Traits::SCRIPT_CONCATENATES_ARGS` evaluator, every word after the first
   script word (they concatenate into the same script, so a dynamic tail is
   dynamic). An evaluator the registry exposes no script word for — a
   malformed `uplevel 1`, or a command-prefix evaluator like `coroprobe` —
   poisons the gate rather than being guessed at.
3. For `uplevel`, the *lowering hook* still requires a static level (absent,
   a bare integer, or `#N`) — `uplevel $lvl {...}` stays a barrier. The
   gate in (2) does not re-derive the level: it asks the registry which word
   is the script, so a dynamic level in a *nested* `uplevel $lvl {literal}`
   does not by itself poison an outer relaxation.

The gate is token-level. **No SSA or escape analysis is required** at
lowering time; we look only at the lexed word structure.

Downstream optimiser passes can inspect the parsed body without re-parsing
the source text; every analysis pass (memory-SSA, var-escape,
interprocedural, SCCP, load-forwarding) still treats `Statement::Block`
(eval-shape) and `Statement::UpFrame` as barriers. Codegen avoids a
`tcl_eval` string round-trip by inlining the body directly.

**`uplevel`-passthrough inlining** (`rust/tcl-compiler/src/inline_uplevel.rs`)
splices a callee whose entire body is one `Statement::UpFrame` with a
relative `frame_shift == 1` into each call site, collapsing the `UpFrame`
into a shift-free `Statement::Block`: there is no frame boundary left to
shift across.

**`eval [list …]`** is also statically decidable when the inner `list`
command's arguments are all plain literals (`TokenType::Esc` with no `$` /
`[`, or `TokenType::Str`). The gate synthesises the body by joining the list
arguments — `Str` tokens get re-braced — and lowers the result as
`Statement::Block` (`eval_list_literal_body` in
`rust/tcl-compiler/src/lowering/mod.rs`). Shapes that stay as
`Statement::Barrier`: `eval [foo …]` (inner command isn't `list`),
`eval [list $v w]` (dynamic substitution), and `eval [list {*}$args]` (`{*}`
expansion).

**Positions of a carried script** (`rust/tcl-compiler/src/carried.rs`). A body
that lowering follows but the document does not hold where it runs takes
positions from `CARRIED_BASE` up, past the end of any document: `eval $c` with
a known `c`, `eval [list …]`, a materialised `proc` body, and every passthrough
procedure's own body spliced into a caller. (A script written in the call,
`h {puts $x}`, is in the document and keeps its place.) The text may be
computed, may serve several calls, or may be another procedure's, so an edit
made from one caller's facts would be wrong for the others (issue #3289).
Rules for a consumer:

- A statement is still identified by its span: no two carried scripts share
  positions, nor does one share them with the document. Rebasing a unit
  leaves carried positions alone.
- The source has no text at a carried position. Take the text from the IR; if
  only the source will do, answer conservatively.
- The optimiser drops a rewrite outside the source, with its group
  (`drop_rewrites_outside_the_source`).
- A diagnostic moves to the statement that runs the script and loses its
  fixes (`carried::written_span`).

Bytecode lowering keeps positions relative to the script, because its error
lines count from there.

### Fallback-to-runtime pattern

Lowering hooks and codegen helpers are **intentionally conservative**: when
a hook encounters a construct it cannot safely specialise (e.g. `{*}`
expansion inside a structured command, or a `subst` template with
multi-character backslash forms like `\xHH` or `\uXXXX`), it returns
`None` or falls through to the generic `Statement::Call` /
`Statement::Barrier`. The
runtime interpreter handles the full Tcl specification; the compiler only
inlines what it can prove is safe.

Functions that return `None` to signal "I cannot handle this" (e.g.
`parse_subst_template` in `rust/tcl-compiler/src/codegen/helpers.rs`) are not
incomplete — they are conservative by design. Missing escape forms are an
optimisation limitation, not a correctness bug.

## Decision rule

- To add lowering for a new command: if it needs a special `Statement`, set
  `lowering_hook: Some(LoweringHookId::…)` on its `CommandSpec` and add the
  matching arm.  If it just needs `defs` tracking, annotate its registry
  entry with `ArgRole::VarWrite` at the right indices.
- Commands with `ArgRole::Body` args that no hook handles produce
  `Statement::Barrier` — conservative but correct.
- Never dispatch on a command name in the lowerer — routing is by the typed
  `LoweringHookId` on the spec, which stays modular and testable.

## Related docs

- [Example 22 in walkthroughs](../../../docs/design/compiler/example-walkthroughs.md#example-22-lowering-dispatch--arg_roles-and-command-classification)
- [GLOSSARY.md — IR](../../GLOSSARY.md#ir)
- [lowering-contracts.md](lowering-contracts.md)
- [compiler-pipeline-overview.md](compiler-pipeline-overview.md)
