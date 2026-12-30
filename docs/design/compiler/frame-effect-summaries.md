# Frame-effect summaries: caller-frame and global-frame callee effects

A Tcl procedure routinely writes variables that belong to *someone else's*
frame: `upvar` aliases a caller-frame (or global) name into a local, and
`uplevel` runs a whole script in the frame its level word selects. None of
that shows up in the caller's own text, so a single-function analysis would
fold, forward, or delete values a callee really rewrites.

Two per-procedure summaries model this, both computed once per module in
`rust/tcl-compiler/src/cfg_builder/` and consulted at every call site by
`CfgBuilder::apply_upvar_invalidation`:

| Summary | Module | Owns |
|---|---|---|
| `UpvarInfo` | `cfg_builder/upvar_info.rs` | effects on the **immediate caller's** frame (`upvar 1`, `uplevel 1`) |
| `GlobalWriteInfo` | `cfg_builder/global_write_info.rs` | effects on **global/namespace** cells (`global`, `variable`, `upvar #0`, `uplevel #0`) |

`GlobalWriteInfo` counts every way a body writes a name that a `global`,
`variable` or `upvar #0` makes outer, or that is spelled qualified: an
assignment, a command's variable-name words and the value writes its
invocation states, a command kept whole as a barrier (a loop header's
iteration variables), and the bindings a structured statement makes of its
own — a loop's iteration variables, a `catch`'s result and options variables,
a `try` handler's. The same summary reads a lambda an `after` callback applies
(`own_frame_global_writes`), whose body runs in a frame of its own as a
procedure's does.

A call also writes a caller variable that the callee's `upvar 1` link names
(`bump ::g` when `bump` does `upvar 1 $name v; incr v`, or `bump x` after
`upvar #0 g x`). The callee's composed `UpvarInfo::caller_side_effects` name
that variable, so `GlobalWriteInfo` is computed a second time once the upvar
summaries exist (`CallerLinks`, #2410). A computed name argument (`bump $n`)
may be a `::` spelling of any global, so it makes the summary opaque, as
`set $n v` does; so does a computed loop, result or handler variable
(`foreach $n …`, `catch … $n`) (#3085).

Both summaries read a body without regard to order, so they read each script
the body's commands run in the same frame before they return as if it
followed the body (`cfg_builder/called_bodies.rs`, #3287):

- a body word of a command the IR keeps whole (`dict with d {…}`,
  `[if 1 {…}]`, a `[switch …]` clause);
- a script such a command builds from words that substitute
  (`eval [list upvar 1 $nm v]`, `uplevel 0 …`, `catch "upvar 1 $nm v"`), as the
  text it is built from: it runs in the frame that builds it, so `$nm` is the
  same parameter there (#3441). A script kept in a variable first
  (`set s [list upvar …]; eval $s`, `{*}$s`, `$c 1 $nm v`) is read as every value a `set` in the body
  gives that variable (#3495). What `append` or `lappend` adds is not read;
- the command a command prefix names (`lsort -command cmp`);
- a coroutine's command, as an `uplevel #0` body, since it runs directly above
  the global frame.

Every function that encloses such a body reads it, so the builders of one
module share the lowered scripts (`LoweredScripts`): nested `namespace eval`s
are lowered once, not once per level (#3571).

A computed script, prefix or option that may take a prefix is read as a call
of a computed command. A stored callback runs later and belongs to
`deferred_writes`. A lambda a body applies runs in a frame of its own, so
`GlobalWriteInfo` summarises its body as a procedure's and adds the result; a
lambda that is computed, or reaches the frame that applies it, makes the
summary opaque.

A procedure that runs a parameter as a script in its own frame
(`proc run {s} {eval $s}`) names it in `UpvarInfo::script_params`. A literal
script a call hands it is then read as the body of a lambda the caller applies
(#3495). A computed one, or one passed on through a second procedure, is not
read.

The CFG builder reads the same scripts for the caller's side: a local that a
callee they run may read is recorded in `alias_observations`, so its store is
never dead. A callee given a computed name for its `upvar`, a computed command
in such a script, or a lambda that reaches this frame may read any local
(`has_opaque_scope_alias`, #3293). None of these is a read in the CFG, so W210
does not see one; W211 and W220 stay silent about a store it keeps. A computed
command in a statement (`puts [$o m]`) is not one of them: the optimiser's
unseen-code rule keeps the stores before it, and the hints still report them.

The frame table (pinned on tclsh 9.0.4 / 8.6.14, see `upvar_info.rs`'s module
doc for transcripts):

| written in the callee | frame written | which summary |
|---|---|---|
| `upvar 1 x y` / `upvar x y` | the caller | `UpvarInfo` named binding |
| `upvar #0 g l` / `uplevel #0 {…}` | the global frame | `GlobalWriteInfo` |
| `upvar 0 ::g l`, `upvar 0 $t l`, `global g; upvar 0 g l` | the global frame, as the linked name is qualified, may be, or is itself a link (#3436) | `GlobalWriteInfo` |
| `upvar 0 x y` / `uplevel 0 {…}` | the callee's own frame | neither (no cross-frame effect) |
| `upvar 2 …` / `upvar $lvl …` / `uplevel 2 …` | further out / unknown | `UpvarInfo` opaque widening |

## The lattice, per name

Each summary answers "which names does a call to this procedure touch, in
which frame?" at one of three precision levels, and every consumer must
respect the ordering — a level may only ever be *widened*:

1. **Named** — the effect is a known literal name (`literal_targets`,
   `uplevel_literal_writes`, `GlobalWriteInfo::names`) or a name resolvable
   from the call site's own arguments (`param_targets`,
   `uplevel_param_writes`, `args_tail_upvar`). The call site widens exactly
   those names (merged into the call's `defs`, so SCCP/O102 see a fresh
   definition).
   A `GlobalWriteInfo` name is spelled the way the callee's body spelled it
   (`variable n` gives `n`), so in a procedure caller a plain name defines
   the caller's local of that spelling only when a scope alias anywhere in
   the caller's body may link it (`linked_locals`, the same flow-insensitive
   scan the summary makes of the callee); a qualified name always counts, as
   does every name at the top level or when a runtime-chosen local name is
   linked. `ns::inc` doing `variable n; incr n` therefore leaves a caller's
   own `n` foldable (#3001 C52). The scan sees only the caller's own text,
   so it holds only when every command the caller runs reaches a module
   procedure or a registry command with no command-prefix argument
   (`runs_only_known_bodies`); a computed head, an object, an ensemble or a
   forward can run `uplevel 1 {global n}`, and then every name counts
   (#3168).
2. **Opaque frame** — the effect is real but no name is enumerable
   (`has_unresolvable_caller_target`, `caller_frame_opaque_writes/reads`,
   `GlobalWriteInfo::opaque_global_frame`). The call site widens with a
   `Statement::Barrier`, which SCCP, O102 load forwarding, O109/DSE, branch
   folding, and the I230 existence fold all already treat as "anything may
   have changed".
3. **Empty** — no cross-frame effect; the call site is left alone.

The abstention direction is fixed: a shape the analysis cannot read must land
at level 2, never silently at level 3. These shapes need explicit handling:

- `upvar 1 x $dst` — a dynamic **local** side. The caller-side
  name is still exactly `x`, so it lands at level 1 in the keyless
  `uplevel_literal_writes` bucket (a `$param` source resolves through
  `uplevel_param_writes`; anything else widens to level 2).
- A list of names passed to a helper that starts with
  `foreach name $names {upvar $name cell; set cell $value}`. When the loop,
  alias and assignment have trusted dispatch and the module has no relevant
  trace, `caller_name_lists` retains the name-list formal. A call with a
  fully positioned argv and a literal Tcl list adds precisely its simple
  scalar names. An empty list adds none. Computed or indeterminate list
  values, unsupported names, and forwarded caller-frame calls widen.
  The resolved binding replay accounts for variable and execution traces
  installed in substitutions and through prefixed aliases.
- a frame selector in a `[…]` word, such as `return [uplevel 1 {set k}]`,
  exactly as the same command standing alone. Inside a script that already
  runs in another frame, the levels add up: `uplevel 1 {uplevel 1 …}`
  selects level 2.
- `uplevel #0 …` in a called procedure. A literal or
  `[list set g …]`-constructed script contributes level-1 global names; a
  dynamic script (`uplevel #0 $body`) sets `opaque_global_frame`, which is
  transitive over the direct-call closure and becomes a barrier at every
  call site — including calls embedded in command substitutions and in
  `if`/`while`/frozen-loop conditions — so `proc setter {} {uplevel #0 {set
  x 99}}; set x 5; setter; puts $x` prints 99, not a forwarded 5.
- a dynamic write target inside a readable script body (`uplevel 1 {set $n
  1}`, `uplevel #0 {set $n 1}`): `ssa::defs_of` drops such a target
  entirely, so both body scans widen explicitly
  (`script_has_dynamic_write_target`).
- a readable caller-frame script with relative command heads
  (`uplevel 1 [list set from 1]`, `uplevel 1 {incr n}`). Each head resolves
  in the caller's namespace, which only the run time selects, so the summary
  stays at level 2 for every rewrite. Where every relative head is the
  registry's command as far as the module's command table can tell
  (`ModuleCommandBindings::relative_head_is_the_registry_command`) — and
  so is every other command it runs, absolute heads and `[…]` substitutions
  included, since a procedure of the module may `upvar 1` a name the script
  never spells — and no statement writes a computed name, evaluates a
  computed script or sources a file, the script's spelled names land at
  level 1 as well and the level-2
  widening is `caller_frame_spelled_writes` rather than
  `caller_frame_opaque_writes`: only code the module cannot see could make
  the script write another name. The same holds for a `[list …]` body that
  is unreadable only because some module-wide effect nothing can bound may
  have rebound `list` (`frame_body_of_seen_code`), which must pass the same
  test whatever its heads' spelling (`[list ::source f]` and
  `[list ::helper x]` stay level 2). The Sound barrier
  (`caller_frame_barrier`) is unchanged; a diagnostic's `Policy::Lenient`
  view reads only the spelled names (`caller_frame_unspelled_writes`,
  C214).

## Method dispatch (`my` / `next`)

A callee reached through `my`/`next` is a method, never in the upvar-procs
table — the dispatch does not name its target. When the module's
method-dispatch evidence is incomplete
(`upvar_info::module_method_dispatch_evidence_is_incomplete`: any method body
that can reach its caller's frame, or any redefined method), the method-body
CFGs are built with synthetic level-2 entries for every registry command
carrying `TCLOO_SELF_DISPATCH` / `TCLOO_NEXT_CHAIN`. The same evidence rule
gates the optimiser's method-body constant propagation, so the two consumers
cannot drift. `self` (`TCLOO_INTROSPECTION`)
dispatches nothing and is excluded.

## Conservative limits (all widen, none miscompile)

- **Renames and aliases.** The summaries key on the command name as written;
  a proc reached through `rename`/`interp alias`/a computed name is not
  found, and the callee-side effect is missed. The dynamic-name barrier and
  `command_binding` mutation tracking cover parts of this independently.
- **`next` chain targeting.** A chained implementation's `upvar 1` skips the
  calling implementation's frame entirely (tclsh 9.0.4: it lands in the
  frame of whoever invoked the whole method). Widening the dispatch site is
  sound for the calling body but does not model the one-frame-out effect;
  per-chain precision needs the method resolution order, which the CFG
  builder does not compute.
- **Cross-file callees.** `detect_upvar_procs` and
  `detect_global_write_procs` are single-`Module`; a callee defined in
  another file contributes nothing.
- **Absolute non-global levels** (`uplevel #2`) widen the calling function
  through the caller-frame opaque path rather than being mapped to a
  specific frame.
- **Relative levels beyond the caller** (`upvar 2` in a callee of a callee)
  are carried one frame closer on each ordinary call, up to the procedure
  they land in, whose every local they may read or write. A helper run by a
  script in another frame (`uplevel 1 {helper}`) starts from that frame, so
  its level counts as unknown.

## Consumers

- `CfgBuilder::apply_upvar_invalidation` — per-call-site defs widening +
  barriers (direct calls, embedded `[…]` substitutions, condition
  substitutions, `return [callee …]`). An assignment's target word is read
  for substitutions as its value word is, unless it is braced: Tcl
  substitutes `set a([incr i]) 5`'s target before the store
  (`ir_helpers::evaluated_command_substitution_surfaces`). The index of a
  `$name(index)` in any of these words is read the same way: `$a([incr i])`
  writes `i`, and `${a([incr i])}` does not. An embedded
  substitution's names ride the statement's word effects, a definition
  point the builder pairs
  with the statement (`<word-effects>`), or, for a control statement's
  words, one at the end of the block it dispatches from.
- `Function::caller_frame_barrier` / `alias_observed_vars` — whole-function
  blindness and "a callee may observe this store" facts for O109/O126.
- The LSP navigation half lives in `rust/tcl-lsp-core/src/caller_frame.rs`
  (per-parameter and literal caller-frame bindings on
  `ProcDef::caller_frame_params` / `caller_frame_literals`) —
  same frame table, independent computation from source text in the
  analyser (`analyser/param_traits.rs`).
